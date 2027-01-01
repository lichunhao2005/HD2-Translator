use crate::{app::Ui,config::Config,hooks,input::*,log,ocr,win::*};
use std::{f64::consts::{FRAC_PI_2,TAU},sync::{mpsc,Arc,atomic::{AtomicBool,Ordering}},thread,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::HWND,Graphics::Gdi::*,UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

mod summon;
use summon::{Action,Icon,Refresh};

const CROSS:usize=21;const WATCH:usize=22;
const CROSS_DELAY:Duration=Duration::from_secs(10);

#[derive(Default)]
struct Crosshair {
    window: usize,
    hide_at: Option<Instant>,
}

impl Crosshair {
    fn press(&mut self, window: usize) {
        self.window = window;
        self.hide_at = None;
    }
    fn release(&mut self, now: Instant) {
        if self.window != 0 && self.hide_at.is_none() { self.hide_at = Some(now + CROSS_DELAY); }
    }
    fn visible(&self, window: usize, now: Instant) -> bool {
        window != 0 && window == self.window && self.hide_at.is_none_or(|deadline| now < deadline)
    }
}
type Point=(i32,i32);
fn game_window()->Option<usize>{
    let window=foreground();let mut pid=0;
    if window==0 || unsafe{GetWindowThreadProcessId(window as _,&mut pid)}==0{return None}
    (crate::app::game_process(pid) && foreground()==window).then_some(window)
}
fn center(w:i32,h:i32)->ocr::Area{let (sw,sh)=screen();((sw-w)/2,(sh-h)/2,w,h)}
fn radius(size:i32)->i32{(size/2-101).min((size as f64/3.8) as i32)}
fn selection((x,y):Point,n:usize,size:i32)->Option<usize>{
    if n==0 || (x as f64).hypot(y as f64)<=radius(size) as f64{return None}
    let angle=((y as f64).atan2(x as f64)+FRAC_PI_2).rem_euclid(TAU);
    Some((angle*n as f64/TAU) as usize%n)
}
fn wait(c:&Config,y:i32)->i32{let dy=-y.clamp(-75,55) as f64;let base=c.shooting_wait_time;
    (base as f64+if dy>0.{(c.shooting_top_wait_time-base) as f64*dy/75.}else{(base-c.shooting_bottom_wait_time) as f64*dy/65.}) as i32}

#[derive(Default)]
pub struct Game{
    target:usize,prev:Point,physical:Point,offset:Point,ring:Layer,cross:Layer,
    // 图标和方向绑定在同一个槽位，由 UI 线程持有，跨会话复用；退出程序即释放。
    icons:Vec<Icon>,refresh_state:Refresh,tx:Option<mpsc::Sender<Action>>,
    serial:u64,shooting:bool,elbow:bool,busy:bool,cooldown:Option<Instant>,
    worker:Option<thread::JoinHandle<()>>,cancelled:Arc<AtomicBool>,
    crosshair:Crosshair,
}
impl Game{
    pub fn shutdown(&mut self){
        self.cancel();
        if let Some(worker)=self.worker.take(){let _=worker.join();}
    }
    fn hide_crosshair(&mut self){self.crosshair=Crosshair::default();self.cross.hide();}
    fn clear_gesture(&mut self){self.tx.take();self.refresh_state=Refresh::Ready;self.ring.hide();self.hide_crosshair();self.shooting=false;self.target=0;hooks::TRACK.set(false);}
    pub fn cancel(&mut self){self.cancelled.store(true,Ordering::Release);self.clear_gesture();}
    pub fn refresh(&mut self,c:&Config){if !c.show_crosshair{self.cross.hide()}self.cancel()}
    pub fn timer(&mut self,id:usize,root:HWND){unsafe{match id{
        CROSS=>{
            if self.crosshair.visible(foreground(),Instant::now()){SetTimer(root,CROSS,100,None);}
            else{self.hide_crosshair()}
        },
        WATCH if self.target!=0=>{if foreground()!=self.target{self.cancel()}else{SetTimer(root,WATCH,100,None);}},
        _=>()
    }}}
    fn show_crosshair(&mut self,c:&Config,target:usize,root:HWND){
        self.crosshair.press(target);unsafe{SetTimer(root,CROSS,100,None);}
        let s=px(c.crosshair_size);let t=(s/10).max(1);
        self.cross.draw(center(s,s),128,false,|dc|{fill(dc,((s-t)/2,0,t,s),0xffffff);fill(dc,(0,(s-t)/2,s,t),0xffffff)})
    }
    pub fn pointer(&mut self,m:usize,p:Point,c:&Config,ui:&Ui,root:HWND){unsafe{
        let x2=m>65535;let m=m as u32&0xffff;
        if self.target!=0 && self.target!=foreground(){self.cancel();return}
        match m{
            WM_RBUTTONDOWN if self.shooting=>{self.elbow=!self.elbow;log::info("X2",if self.elbow{"右键切换模式：肘击核弹（核弹白字）"}else{"右键切换模式：肘击飞扑核弹（核弹红字）"});self.render(c)},
            WM_RBUTTONDOWN if c.show_crosshair=>{
                let Some(target)=game_window() else{return};self.show_crosshair(c,target,root);
            },
            WM_RBUTTONUP=>self.crosshair.release(Instant::now()),
            WM_XBUTTONDOWN if self.target==0 && !self.busy && (if x2{c.nuclear_bomb_shooting_state}else{c.summon_identify_state})=>{
                if self.cooldown.is_some_and(|t|t>Instant::now()){return}
                let Some(target)=game_window() else{return};
                self.cancelled=Arc::new(AtomicBool::new(false));
                self.target=target;self.physical=(0,0);self.offset=(0,0);self.prev=p;self.shooting=x2;self.serial+=1;
                hooks::TRACK.set(true);SetTimer(root,WATCH,100,None);
                if x2{log::info("X2",&format!("开始按压，模式：{}",if self.elbow{"肘击核弹（白字）"}else{"肘击飞扑核弹（红字）"}));self.render(c);return}
                let (tx,rx)=mpsc::channel();self.tx=Some(tx);self.busy=true;
                let (target,id,config,ui)=(self.target,self.serial,c.clone(),ui.clone());
                let cancelled=self.cancelled.clone();
                self.worker=Some(thread::spawn(move||{
                    let success=summon::run(&config,target,id,&ui,rx,&cancelled);
                    ui.send(move|a|{let g=&mut a.game;g.busy=false;if g.serial==id{g.cancel();if success{g.cooldown=Some(Instant::now()+Duration::from_millis(300))}}});
                }));
                // 缓存无需等待游戏打开动画；工作线程会在首个截图或方向键前等待列表就绪。
                self.render(c);
            },
            WM_MOUSEMOVE if self.target!=0=>{self.motion(p);self.render(c)},
            WM_XBUTTONUP if self.target!=0 && self.shooting==x2=>{
                self.motion(p);let target=self.target;
                if x2 && self.offset.0.div_euclid(4).abs()<=25{
                    let (c,ui,elbow,y)=(c.clone(),ui.clone(),self.elbow,self.offset.1);self.busy=true;self.cooldown=Some(Instant::now()+Duration::from_secs(1));
                    let cancelled=self.cancelled.clone();
                    self.worker=Some(thread::spawn(move||{shoot(&c,target,elbow,y,&cancelled);ui.send(|a|a.game.busy=false);}));
                }
                if let Some(tx)=self.tx.take(){
                    let choice=self.cached_choice(c.equipment_window_size);
                    let _=tx.send(Action::Finish(choice));
                }
                self.clear_gesture();
            },_=>()
        }
    }}
    fn motion(&mut self,p:Point){self.motion_scaled(p,scale())}
    fn motion_scaled(&mut self,p:Point,dpi:f64){let (x,y)=(p.0-self.prev.0,p.1-self.prev.1);self.prev=p;
        // 先累积物理位移，再做一次缩放，避免小步移动时的逐次舍入误差。
        if x.abs()<=300 && y.abs()<=300{
            self.physical.0+=x;self.physical.1+=y;
            self.offset=((self.physical.0 as f64/dpi).round() as i32,(self.physical.1 as f64/dpi).round() as i32);
        }
    }
    fn render(&mut self,c:&Config){unsafe{
        let (dx,dy)=self.offset;let pointer=color(&c.border_color);
        if self.shooting{
            let (x,y)=(25+dx.div_euclid(4),75+dy);let mode=self.elbow;
            self.ring.draw(center(px(50),px(150)),140,false,|dc|{
                fill(dc,(0,0,px(50),px(150)),0x111111);line(dc,(px(25),px(75)),(px(x),px(y)),px(3),pointer);
                fill(dc,(0,px(y.clamp(0,130))-2,px(50),px(4)),if (0..=50).contains(&x){0x00ff00}else{0xff});
                SetTextColor(dc,if mode{0xffffff}else{0xff});SetBkMode(dc,TRANSPARENT as _);
                let s=wide(&wait(c,dy).to_string());let mut r=windows_sys::Win32::Foundation::RECT{left:0,top:px(130),right:px(50),bottom:px(150)};
                DrawTextW(dc,s.as_ptr(),-1,&mut r,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
            });return
        }
        if self.refresh_state!=Refresh::Ready{
            let msg=if self.refresh_state==Refresh::Pending{"正在识别，请保持按住"}else{"刷新失败，请重新截图"};
            let (w,h)=(px(220),px(40));
            self.ring.draw(center(w,h),205,false,|dc|{
                fill(dc,(0,0,w,h),0x222222);SetTextColor(dc,0xffffff);SetBkMode(dc,TRANSPARENT as _);
                let mut r=windows_sys::Win32::Foundation::RECT{left:0,top:0,right:w,bottom:h};
                DrawTextW(dc,wide(msg).as_ptr(),-1,&mut r,DT_CENTER|DT_VCENTER|DT_SINGLELINE);
            });return
        }
        let icons=&self.icons;if icons.is_empty(){return}
        let n=icons.len();let size=c.equipment_window_size;let selected=selection(self.offset,n,size);
        let s=px(size);let mid=s/2;let inner=px(radius(size));let outer=mid-1;
        self.ring.draw(center(s,s),160,false,|dc|{
            SelectObject(dc,GetStockObject(DC_BRUSH));SelectObject(dc,GetStockObject(NULL_PEN));
            for (r,col) in [(outer,0),(inner+px(5),COLOR_KEY),(inner-px(5),0x222222)]{SetDCBrushColor(dc,col);Ellipse(dc,mid-r,mid-r,mid+r,mid+r);}
            let angle=|i:f64,r:i32|{let a=TAU*i/n as f64-FRAC_PI_2;(mid+(a.cos()*r as f64) as i32,mid+(a.sin()*r as f64) as i32)};
            SetStretchBltMode(dc,HALFTONE);
            for (i,img) in icons.iter().enumerate(){
                line(dc,(mid,mid),angle(i as f64,outer),px(6),COLOR_KEY);
                let (x,y)=angle(i as f64+0.5,(outer+inner)/2);let big=Some(i)==selected;let a=px(if big{70}else{58});
                if big{fill(dc,(x-a/2-3,y-a/2-3,a+6,a+6),if img.sequence.is_some(){pointer}else{0x707070})}
                let mut bmi:BITMAPINFO=std::mem::zeroed();let hdr=&mut bmi.bmiHeader;hdr.biSize=std::mem::size_of_val(hdr) as _;hdr.biWidth=img.width;hdr.biHeight=-img.height;hdr.biPlanes=1;hdr.biBitCount=32;
                StretchDIBits(dc,x-a/2,y-a/2,a,a,0,0,img.width,img.height,img.pixels.as_ptr().cast(),&bmi,DIB_RGB_COLORS,SRCCOPY);
                if img.sequence.is_none(){line(dc,(x-a/2,y+a/2),(x+a/2,y-a/2),px(3),0x909090)}
            }line(dc,(mid,mid),(mid+px(dx),mid+px(dy)),px(3),pointer)
        });
    }}
}

#[cfg(test)]
impl Game {
    pub fn desktop_layers(&mut self,c:&Config,root:HWND,ui:&Ui){unsafe{
        let visible=|h:HWND|IsWindowVisible(h)!=0;
        assert!(game_window().is_none());
        self.show_crosshair(c,root as _,root);
        self.crosshair.release(Instant::now());self.timer(CROSS,root);
        assert!(visible(self.cross.hwnd));
        self.crosshair.hide_at=Some(Instant::now());self.timer(CROSS,root);assert!(!visible(self.cross.hwnd));
        self.shooting=true;self.render(c);assert!(visible(self.ring.hwnd));
        self.pointer(WM_RBUTTONDOWN as _,(0,0),c,ui,root);assert!(self.elbow);
        self.shooting=false;
        self.icons=(0..4).map(|i|Icon::new(image::RgbImage::from_pixel(40,40,image::Rgb([210,190,123])),(i!=0).then(||vec![0,1,2]))).collect();
        self.offset=(190,-190);self.render(c);
        let r=rect(self.ring.hwnd);assert_eq!(r.right-r.left,px(c.equipment_window_size));
        assert_eq!(foreground(),root as usize);self.cancel();assert!(!visible(self.ring.hwnd));
        println!("crosshair, X2 modes, four-icon ring: desktop layers OK");
    }}
}
fn shoot(c:&Config,target:usize,elbow:bool,y:i32,cancelled:&AtomicBool){
    let mode=if elbow{"肘击核弹（核弹白字）"}else{"肘击飞扑核弹（核弹红字）"};
    let (Some(melee),Some(dive))=(vk(&c.melee_attack_hotkey),vk(&c.pounce_hotkey))else{log::warn("X2",&format!("{mode}未执行：按键配置无效"));return};
    let _precision=Precise::new();
    let reported=AtomicBool::new(false);
    let active=||{
        let ok=!cancelled.load(Ordering::Acquire) && foreground()==target;
        if !ok && !reported.swap(true,Ordering::AcqRel){log::info("X2",&format!("{mode}中途取消：窗口失焦或动作被取消"));}
        ok
    };
    if down(melee)||down(VK_A)||(!elbow && down(dive))||down(VK_LBUTTON)||down(VK_RBUTTON){log::info("X2",&format!("{mode}未执行：相关按键当前处于按下状态"));return}
    let started=Instant::now();
    log::info("X2",&format!("开始执行{mode}"));
    shot_sequence(c,elbow,y,screen().1,melee,dive,active,|event|match event {
        Shot::Move(x,y)=>mouse(MOUSEEVENTF_MOVE,x,y),
        Shot::Mouse(flag)=>mouse(flag,0,0),
        Shot::Key(k,up)=>key(k,up),
        Shot::Delay(ms)=>{delay(ms);true},
    });
    log::info("X2",&format!("{mode}结束，耗时 {:.2} 秒，结果：{}",started.elapsed().as_secs_f64(),if reported.load(Ordering::Acquire){"中途取消"}else{"已完成"}));
}

#[derive(Clone,Copy,PartialEq,Debug)]
enum Shot { Move(i32,i32), Mouse(u32), Key(u16,bool), Delay(i32) }

fn shot_sequence(c:&Config, elbow:bool, y:i32, height:i32, melee:u16, dive:u16,
                 active:impl Fn()->bool, mut emit:impl FnMut(Shot)->bool) {
    use Shot::*;
    if !active(){return}
    let total=wait(c,y);
    if elbow{
        // 肘击核弹：对应 shooting_height_window.py 的 model 0（画面中段及以下才横移，等待半程开火、半程右键）。
        if y<=6 && !emit(Move(-c.shooting_mouse_move_distance,0)){return}
        emit(Delay(50));
        let held=active() && emit(Key(melee,false));
        let left=held && active() && emit(Key(VK_A,false));
        let fire=left && emit(Delay(total/2)) && active() && emit(Mouse(MOUSEEVENTF_LEFTDOWN));
        let last=fire && emit(Delay(total-total/2)) && active() && emit(Mouse(MOUSEEVENTF_RIGHTDOWN));
        if last{emit(Delay(50));}
        if fire{emit(Mouse(MOUSEEVENTF_LEFTUP));}
        if last{emit(Mouse(MOUSEEVENTF_RIGHTUP));}
        if left{emit(Key(VK_A,true));}
        if held{emit(Key(melee,true));}
        return
    }
    // 肘击飞扑核弹：按原作者提供的代码（2026-12-28 用户转交）：先横移、再抬视角，停顿 0.3 秒后 F+A，
    // 完整等待后依次右键、飞扑、左键，0.05 秒后按 左键/右键/飞扑/A/F 松开，最后视角回正。
    let v=1300*height/1600;
    if !emit(Move(-c.shooting_mouse_move_distance,0)) || !emit(Move(0,-v)){return}
    emit(Delay(300));
    let held=active() && emit(Key(melee,false));
    let left=held && active() && emit(Key(VK_A,false));
    let ready=left && emit(Delay(total)) && active();
    let aim=ready && emit(Mouse(MOUSEEVENTF_RIGHTDOWN));
    let down=aim && active() && emit(Key(dive,false));
    let fire=down && active() && emit(Mouse(MOUSEEVENTF_LEFTDOWN));
    if fire{emit(Delay(50));}
    if fire{emit(Mouse(MOUSEEVENTF_LEFTUP));}
    if aim{emit(Mouse(MOUSEEVENTF_RIGHTUP));}
    if down{emit(Key(dive,true));}
    if left{emit(Key(VK_A,true));}
    if held{emit(Key(melee,true));}
    if active(){emit(Move(0,v));}
}

#[test]
fn shot_order_and_scaled_motion(){
    use Shot::*;
    let c=Config::default();
    let mut g=Game::default();
    for i in 1..=150 {g.motion_scaled((i,-i),1.5);}
    assert_eq!(g.offset,(100,-100));
    g.motion_scaled((1000,1000),1.5);
    assert_eq!(g.offset,(100,-100));
    let events=|elbow,stop|{
        let mut out=vec![];let ok=std::cell::Cell::new(true);
        shot_sequence(&c,elbow,0,1600,VK_F,VK_MENU,||ok.get(),|e|{out.push(e);if out.len()==stop{ok.set(false)}true});out
    };
    // 肘击核弹（原 Python model 0，未改）：横移 → 50ms → F+A → 半程左键 → 半程右键 → 50ms → 松开。
    let s=events(true,0);
    assert_eq!(s,[Move(-300,0),Delay(50),Key(VK_F,false),Key(VK_A,false),Delay(55),Mouse(MOUSEEVENTF_LEFTDOWN),Delay(55),Mouse(MOUSEEVENTF_RIGHTDOWN),Delay(50),Mouse(MOUSEEVENTF_LEFTUP),Mouse(MOUSEEVENTF_RIGHTUP),Key(VK_A,true),Key(VK_F,true)]);
    let aborted=events(true,6);
    assert_eq!(aborted[7..],[Mouse(MOUSEEVENTF_LEFTUP),Key(VK_A,true),Key(VK_F,true)]);
    // 肘击飞扑核弹（原作者代码）：横移 + 抬视角 → 300ms → F+A → 完整等待 → 右键 → 飞扑 → 左键 → 50ms → 左/右/飞扑/A/F 松开 → 视角回正。
    let s=events(false,0);
    assert_eq!(s,[Move(-300,0),Move(0,-1300),Delay(300),Key(VK_F,false),Key(VK_A,false),Delay(110),Mouse(MOUSEEVENTF_RIGHTDOWN),Key(VK_MENU,false),Mouse(MOUSEEVENTF_LEFTDOWN),Delay(50),Mouse(MOUSEEVENTF_LEFTUP),Mouse(MOUSEEVENTF_RIGHTUP),Key(VK_MENU,true),Key(VK_A,true),Key(VK_F,true),Move(0,1300)]);
    let aborted=events(false,8);
    assert_eq!(aborted[8..],[Mouse(MOUSEEVENTF_RIGHTUP),Key(VK_MENU,true),Key(VK_A,true),Key(VK_F,true)]);
    // 视角变化后延时按高度线性变化，视角向下最多 55 像素（底部实际 135ms 而非 140ms）。
    let c2=Config{shooting_wait_time:110,shooting_top_wait_time:100,shooting_bottom_wait_time:140,..Config::default()};
    assert_eq!((wait(&c2,0),wait(&c2,-75),wait(&c2,55)),(110,100,135));
}
#[test]
fn crosshair_release_and_repress() {
    let mut cross = Crosshair::default();
    let start = Instant::now();
    cross.release(start);
    assert!(!cross.visible(1,start));
    cross.press(1);
    cross.release(start);
    assert!(cross.visible(1,start + Duration::from_millis(9999)));
    assert!(!cross.visible(1,start + Duration::from_secs(10)));
    assert!(!cross.visible(2,start));
    cross.press(1);
    assert!(cross.visible(1,start + Duration::from_secs(12)));
    cross.release(start + Duration::from_secs(13));
    assert!(cross.visible(1,start + Duration::from_secs(22)));
    assert!(!cross.visible(1,start + Duration::from_secs(23)));
}

#[test]
fn gestures(){let c=Config::default();assert_eq!(selection((190,-190),4,600),Some(0));assert_eq!(selection((-190,190),4,600),Some(2));assert_eq!(selection((0,0),4,600),None);assert_eq!([wait(&c,-75),wait(&c,0),wait(&c,55)],[100,110,135]);}
