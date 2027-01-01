use crate::{config::{self,Config},hooks,input,ocr::{self,Area,RapidOcr},translation::Translator,win::*,game::Game,settings::Form,perf::Bench};
use std::{collections::VecDeque,ptr::{null,null_mut},sync::{mpsc,Arc},thread,time::{Duration,Instant}};
use std::sync::atomic::{AtomicBool,Ordering};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::{LibraryLoader::LoadLibraryW,RemoteDesktop::*},UI::{Controls::{EM_SETREADONLY,EM_SETSEL},Input::KeyboardAndMouse::*,Shell::{IsUserAnAdmin,ShellExecuteW},HiDpi::*,WindowsAndMessaging::*}};

#[cfg(test)] mod smoke;
mod dialog_target;
use dialog_target::DialogTarget;
pub(crate) use dialog_target::game_process;
const CHECK_TARGET:usize=6;

const WARM:usize=1;const RESTORE:usize=2;const BORDERS:usize=3;const DIALOG:usize=4;const BLURRED:usize=5;
const SETTINGS:usize=11;
type Callback=Box<dyn FnOnce(&mut App)+Send>;
#[derive(Clone)]
pub struct Ui(usize,mpsc::Sender<Callback>);
impl Ui{pub fn send(&self,f:impl FnOnce(&mut App)+Send+'static){if self.1.send(Box::new(f)).is_ok(){post(self.0 as _,WORK,0,0)}}}

pub struct App{
    pub root:HWND,pub edit:HWND,button:HWND,small:HFONT,pub c:Config,texts:Vec<(String,String)>,
    target:usize,shown:Option<Instant>,last_tab:Option<Instant>,history:VecDeque<String>,index:usize,
    base:String,temp:String,drag:Option<(i32,i32)>,pending:Option<String>,generation:u64,sending:bool,
    cancelled:Arc<AtomicBool>,
    pub ui:Ui,pub api:Arc<Translator>,pub engine:Arc<RapidOcr>,
    dialogue:Layer,background:Layer,boxes:Layer,dialog_id:u64,dialog_open:bool,dialog_busy:bool,last_capture:Option<Instant>,
    dialog_target:Option<Arc<DialogTarget>>,
    pub game:Game,form:Option<Form>,pub bench:Option<Bench>,
}
pub fn run()->Result<(),String>{
    let logging=!cfg!(test) && !std::env::args().any(|s|matches!(s.as_str(),"--bench-ui"|"--bench-load"));
    let logger=if logging{Some(crate::log::init())}else{None};
    let result=run_app();
    if logger.is_some(){
        match &result{
            Ok(())=>crate::log::info("程序","主循环结束，准备退出"),
            Err(e)=>crate::log::error("程序",&format!("运行失败，错误类别：{}",crate::log::error_category(e))),
        }
        drop(logger);
    }
    result
}
fn run_app()->Result<(),String>{unsafe{
    let t=Instant::now();SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let bench=Bench::from_args();
    let isolated=cfg!(test)||bench.is_some();
    let (c,texts)=if isolated{(Config::default(),config::default_texts())}else{
        let path=config::config_path();
        match config::load(&path){Ok(v)=>v,Err(e)=>{
        crate::log::warn("配置",&format!("配置文件读取异常，错误类别：{}",crate::log::error_category(&e)));
        if !confirm(null_mut(),&format!("配置文件读取异常：{e}\n是否备份后重置？")){crate::log::info("配置","用户取消重置配置文件，程序退出");return Ok(())}
        config::backup(&path)?;std::fs::remove_file(&path).map_err(|e|e.to_string())?;config::load(&path)?
    }}};
    if !isolated && c.admin_start && IsUserAnAdmin()==0{
        crate::log::info("程序","检测到需要管理员权限，正在重新启动");
        let exe=std::env::current_exe().map_err(|e|e.to_string())?;
        if ShellExecuteW(null_mut(),wide("runas").as_ptr(),wide(&exe.to_string_lossy()).as_ptr(),null(),null(),SW_SHOW) as usize<=32{
            crate::log::error("程序","申请管理员权限失败（UAC 启动失败）");
            return Err("没有取得管理员权限".into())
        }
        return Ok(())
    }
    let config_time=t.elapsed();register()?;
    if LoadLibraryW(wide("Msftedit.dll").as_ptr()).is_null(){return Err("无法加载 Windows RichEdit".into())}
    let root=make(null_mut(),"HD2Rust","hd2-中文输入",WS_POPUP|WS_CLIPCHILDREN,WS_EX_TOOLWINDOW|WS_EX_TOPMOST,input_area(&c),0);
    let edit=make(root,"RICHEDIT50W","",WS_CHILD|WS_VISIBLE|(ES_MULTILINE|ES_AUTOVSCROLL|ES_NOHIDESEL) as u32,0,(0,0,1,1),10);
    let button=make(root,"BUTTON","*",WS_CHILD|WS_VISIBLE,0,(0,0,1,1),SETTINGS);
    if root.is_null()||edit.is_null()||button.is_null(){return Err("无法创建输入框".into())}
    SendMessageW(edit,WM_USER+89,1,0); // EM_SETTEXTMODE / TM_PLAINTEXT
    let face=font(19,"SimHei");for h in [edit,button]{SendMessageW(h,WM_SETFONT,face as _,0);}
    let (tx,rx)=mpsc::channel();let ui=Ui(root as _,tx);
    let mut a=App{root,edit,button,small:font(16,"SimHei"),base:c.text_color.clone(),temp:c.text_color.clone(),c,texts,
        target:0,dialog_target:None,shown:None,last_tab:None,history:VecDeque::new(),index:0,drag:None,pending:None,generation:0,sending:false,cancelled:Arc::default(),ui,
        api:Arc::new(Translator::new()),engine:Arc::new(RapidOcr::default()),dialogue:Layer::default(),background:Layer::default(),boxes:Layer::default(),dialog_id:0,dialog_open:false,dialog_busy:false,last_capture:None,game:Game::default(),form:None,bench};
    a.layout();let window_time=t.elapsed()-config_time;
    if !isolated{
        crate::log::info("程序",&format!("启动：版本 {}（方案A·纯手动缓存），管理员={}，翻译={}，识别={}，战备圆环={}，手动截图={}",config::VERSION,IsUserAnAdmin()!=0,if a.c.secret_key.is_empty(){"未配置"}else{"已配置"},a.c.text_recognize_module,a.c.summon_hotkey,a.c.summon_capture_hotkey));
    }
    hooks::setup(root,&a.c,isolated);let _hooks=hooks::Hooks::install()?;
    let hook_time=t.elapsed()-config_time-window_time;
    a.open();
    if cfg!(test){
        #[cfg(test)] smoke::start(&mut a);
    }else if let Some(b)=&mut a.bench{b.start(root,edit,t,[config_time,window_time,hook_time]);}
    else{
        if WTSRegisterSessionNotification(root,0)==0{return Err("无法注册 Windows 锁屏通知，请在登录完成后重新启动".into())}SetTimer(root,WARM,3000,None);
        let id=a.c.steam_game_id.clone();thread::spawn(move||{
            if let Ok(id)=id.parse::<u64>(){if id>=10{
                let launched=ShellExecuteW(null_mut(),wide("open").as_ptr(),wide(&format!("steam://rungameid/{id}")).as_ptr(),null(),null(),SW_SHOW) as usize;
                if launched<=32{crate::log::error("程序","Steam 启动失败，错误类别：启动");}
            }}
        });
        eprintln!("HD2 中文输入 {}（方案A·纯手动缓存） · {} 输入，{} 翻译，{} 战备圆环，{} 手动截图（按住圆环键期间按一次连拍两帧，缓存图标和方向，松开只发送已确认的缓存方向），双击 Tab 设置。Enter 发送，Shift/Ctrl + Enter 英文/双语。",config::VERSION,a.c.input_hotkey,a.c.dialogue_translate_hotkey,a.c.summon_hotkey,a.c.summon_capture_hotkey);
    }
    let mut msg:MSG=std::mem::zeroed();
    let result=loop{
        match GetMessageW(&mut msg,null_mut(),0,0){
            -1=>break Err("读取 Windows 消息失败".into()),
            0 if msg.wParam!=0=>break Err(format!("验证失败，退出码 {}",msg.wParam)),
            0=>break Ok(()),_=>(),
        }
        if msg.message==WORK{while let Ok(callback)=rx.try_recv(){callback(&mut a)}continue}
        if a.event(&msg){continue}
        TranslateMessage(&msg);DispatchMessageW(&msg);
    };
    a.hide();a.dialog_hide();a.game.shutdown();a.engine.shutdown();
    if !isolated{WTSUnRegisterSessionNotification(root);}DestroyWindow(root);DeleteObject(face);DeleteObject(a.small);
    crate::log::info("程序","窗口、辅助线程与 OCR 引擎已关闭");
    result
}}
impl App{
    fn warm(&self,translation:bool,recognition:bool){
        if cfg!(test) || self.bench.is_some(){return}
        if translation && !self.c.secret_key.is_empty(){
            let (api,c)=(self.api.clone(),self.c.clone());
            thread::spawn(move||{
                let started=Instant::now();
                let ok=api.warmup(&c);
                if ok{crate::log::info("翻译",&format!("服务预热完成，耗时 {:.2} 秒",started.elapsed().as_secs_f64()));}
                else{crate::log::warn("翻译","服务预热失败");}
            });
        }
        if recognition{
            let engine=self.engine.clone();let rapid=self.c.text_recognize_module=="rapid_ocr";
            thread::spawn(move||{if rapid{let _=engine.warmup();}ocr::dictionary();});
        }
    }
    fn layout(&self){unsafe{
        let (x,y,w,h)=input_area(&self.c);let edge=px(3);let b=px(25).min(w/3);
        MoveWindow(self.root,x,y,w,h,1);MoveWindow(self.edit,edge,edge,w-2*edge-b,h-2*edge,1);MoveWindow(self.button,w-edge-b,edge,b,h-2*edge,1);
    }}
    fn border(&mut self,hex:String){unsafe{self.temp=hex;SetWindowLongPtrW(self.root,GWLP_USERDATA,(color(&self.temp)|0x1000000) as _);InvalidateRect(self.root,null(),0);}}
    fn open(&mut self){unsafe{
        let target=input::foreground();if self.shown.is_some()||self.form.is_some()||self.sending{return}
        if self.bench.is_none() && self.c.window_type_limit!="window_type_unlimited"{
            let title=read_window_text(target as _);
            if self.c.window_type_limit=="window_type_customize"{
                if !["文件资源管理器","Program Manager",self.c.customize_program_title.as_str()].iter().any(|s|!s.is_empty()&&title.contains(s)){return}
            }else{let r=rect(target as _);let (w,h)=screen();if !title.to_lowercase().contains("hd2") && !title.contains("HELLDIVERS") && (r.right-r.left) as f64*((r.bottom-r.top) as f64)<0.9*(w*h) as f64{return}}
        }
        self.game.cancel();self.target=target;self.index=self.history.len();self.shown=Some(Instant::now());self.border(self.base.clone());
        ShowWindow(self.root,SW_SHOW);
        if GetForegroundWindow()!=self.root{SetForegroundWindow(self.root);}
        SetFocus(self.edit);SendMessageW(self.edit,EM_SETSEL,usize::MAX,-1);
        // 后台启动时系统可能不允许激活。给异步切换留出时间；仍未获得前台就收起，
        // 让下一次用户热键可以直接打开，不能把窗口误记成正在输入。
        if GetForegroundWindow()!=self.root{SetTimer(self.root,BLURRED,300,None);}
        RedrawWindow(self.root,null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN|RDW_UPDATENOW);
    }}
    pub fn hide(&mut self){unsafe{
        self.cancelled.store(true,Ordering::Release);
        if self.drag.take().is_some(){ReleaseCapture();}
        self.shown=None;self.last_tab=None;self.generation+=1;self.restore();show(self.root,false);KillTimer(self.root,BLURRED);
    }}
    fn put(&self,s:&str){set_window_text(self.edit,s);unsafe{SendMessageW(self.edit,EM_SETSEL,usize::MAX,-1);}}
    fn restore(&mut self){if let Some(s)=self.pending.take(){unsafe{KillTimer(self.root,RESTORE);SendMessageW(self.edit,EM_SETREADONLY,0,0);}self.put(&s)}}
    fn remember(&mut self,s:&str){self.history.retain(|t|t!=s);if self.history.len()==99{self.history.pop_front();}self.history.push_back(s.into());self.index=self.history.len()}
    fn browse(&mut self,up:bool){
        if self.history.is_empty(){return}
        if up{if self.index==self.history.len(){let draft=read_window_text(self.edit);if !draft.is_empty()&&self.history.back()!=Some(&draft){self.remember(&draft);self.index-=1}}
            self.index=self.index.saturating_sub(1)
        }else{self.index=(self.index+1).min(self.history.len())}
        self.put(self.history.get(self.index).map_or("",String::as_str));
    }
    fn submit(&mut self,mode:u32){
        if self.sending || self.pending.is_some() || !self.shown.is_some_and(|t|t.elapsed().as_millis()>=100){return}
        let text=read_window_text(self.edit).trim().replace(['\r','\n'],"");
        if text.is_empty() || self.target==0{self.hide();return}
        self.remember(&text);self.pending=Some(text.clone());unsafe{SendMessageW(self.edit,EM_SETREADONLY,1,0);}
        let (id,ui,api,c)=(self.generation,self.ui.clone(),self.api.clone(),self.c.clone());
        self.cancelled=Arc::default();let cancelled=self.cancelled.clone();let root=self.root as usize;
        if mode!=0{self.put("翻译中。。。")}
        thread::spawn(move||{
            let active=||!cancelled.load(Ordering::Acquire)&&input::foreground()==root;
            let result=if !input::wait_release(active){Err("按键尚未松开或窗口已切换".into())}else if mode==0{Ok(text)}else{
                let length=text.chars().count();
                crate::log::info("翻译",&format!("请求开始，原文长度：{length}"));
                let started=Instant::now();
                let (v,error)=api.translate_while(&c,std::slice::from_ref(&text),"zh","en",active);
                match &error{
                    Some(e)=>crate::log::warn("翻译",&format!("请求失败，耗时 {:.2} 秒，原文长度：{length}，错误类别：{}",started.elapsed().as_secs_f64(),crate::log::error_category(e))),
                    None=>crate::log::info("翻译",&format!("请求完成，耗时 {:.2} 秒，原文长度：{length}",started.elapsed().as_secs_f64())),
                }
                if let Some(e)=error{Err(e)}else if mode==MOD_CONTROL{Ok(format!("{text} | {}",v[0]))}else{Ok(v[0].clone())}
            };
            ui.send(move|a|{if id!=a.generation{return}match result{Ok(s)=>a.send(s),Err(e)=>{a.put(&format!("{e}, 未发送, 请重试"));unsafe{SetTimer(a.root,RESTORE,2500,None);}}}});
        });
    }
    fn send(&mut self,mut text:String){
        if input::foreground()!=self.root as usize{self.hide();return}
        if !self.temp.is_empty(){text=format!("<c=ff{}>{text}",self.temp.trim_start_matches('#'))}
        let (target,c,ui)=(self.target,self.c.clone(),self.ui.clone());self.hide();self.put("");self.border(self.base.clone());
        input::activate(target);self.sending=true;self.cancelled=Arc::default();let cancelled=self.cancelled.clone();
        thread::spawn(move||{let result=input::send_text(target,&text,&c,||!cancelled.load(Ordering::Acquire));ui.send(move|a|{a.sending=false;
            #[cfg(test)] smoke::sent(a,&text,&result);
            #[cfg(not(test))] if let Err(e)=result{if !cancelled.load(Ordering::Acquire){message_box("发送中断",&format!("{e}。可按 ↑ 找回原文。"))}}})});
    }
    fn dialog_hide(&mut self){unsafe{
        if let Some(target)=self.dialog_target.take(){target.cancel();}
        KillTimer(self.root,CHECK_TARGET);
        self.dialog_id+=1;self.dialog_open=false;self.background.hide();self.dialogue.hide();self.boxes.hide();KillTimer(self.root,DIALOG);KillTimer(self.root,BORDERS);
    }}
    pub fn dialog_text(&mut self,text:&str,done:bool){unsafe{
        let r=rect(self.root);let size=screen();let w=(r.right-r.left).max(px(50)).min(size.0);let pad=px(5);let font=self.small;
        let s=wide(if text.is_empty(){"无翻译结果"}else{text});let flags=DT_WORDBREAK|DT_NOPREFIX|DT_EDITCONTROL;
        let mut area=RECT{left:pad,top:pad,right:w-pad,bottom:0};let dc=GetDC(self.root);let old=SelectObject(dc,font);
        DrawTextW(dc,s.as_ptr(),-1,&mut area,flags|DT_CALCRECT);SelectObject(dc,old);ReleaseDC(self.root,dc);
        let xy=dialogue_area((r.left,r.top,w,0),px(self.c.dialogue_lift_height),(area.bottom+pad).max(px(26)),size);
        let h=xy.3;
        self.background.draw(xy,128,true,|dc|fill(dc,(0,0,w,h),0));
        self.dialogue.draw(xy,255,true,|dc|{SelectObject(dc,font);SetTextColor(dc,0xffffff);SetBkMode(dc,TRANSPARENT as _);area.right=w-pad;area.bottom=h;DrawTextW(dc,s.as_ptr(),-1,&mut area,flags);});
        if done{SetTimer(self.root,DIALOG,90000,None);}
    }}
    fn dialogue(&mut self){
        if self.dialog_open{self.dialog_hide();return}
        if self.dialog_busy || self.sending || self.last_capture.is_some_and(|t|t.elapsed()<Duration::from_secs(1)){return}
        let from_edit=self.shown.is_some();let target=if from_edit{self.target}else{input::foreground()};if target==0{return}
        if from_edit && input::foreground()!=self.root as usize{return}
        let Some(guard)=DialogTarget::new(target,&self.c).map(Arc::new) else{return};
        if from_edit{self.hide();if !input::activate(target){return}}
        if !guard.active(){return}
        self.dialog_target=Some(guard.clone());
        unsafe{SetTimer(self.root,CHECK_TARGET,100,None);}
        self.last_capture=Some(Instant::now());self.dialog_open=true;self.dialog_busy=true;self.dialog_id+=1;
        let (id,c,ui,api,ocr)=(self.dialog_id,self.c.clone(),self.ui.clone(),self.api.clone(),self.engine.clone());
        thread::spawn(move||{
            let area=ocr::region(&c,false);
            let flow_started=Instant::now();
            let engine_name=if c.text_recognize_module=="windows_ocr"{"Windows OCR"}else if c.text_recognize_module=="rapid_ocr"{"RapidOCR"}else{"未知"};
            crate::log::info("对话",&format!("开始识别，首选 OCR：{engine_name}"));
            let work=||->Result<(String,Vec<Area>),String>{
                let _precision=input::Precise::new();if from_edit{input::delay(50)}
                let check=||guard.active().then_some(()).ok_or("对话已取消");
                if !input::wait_release(||guard.active()) || !input::tap(VK_RETURN,50){return Err("目标窗口或按键状态变化".into())}
                input::delay(100);
                check()?;
                let grab=Instant::now();let img=ocr::capture(area);let captured=grab.elapsed();check()?;if !input::tap(VK_RETURN,50){return Err("关闭游戏聊天框失败".into())}drop(_precision);
                check()?;
                let img=img?;
                crate::log::info("对话",&format!("截图完成，耗时 {:.2} 秒",captured.as_secs_f64()));
                ui.send(move|a|if a.dialog_id==id && a.dialog_target.as_ref().is_some_and(|t|t.active()){a.dialog_text("识别中...",false);a.boxes.borders(area,&[(0,0,area.2,area.3)],color(&a.c.border_color));unsafe{SetTimer(a.root,BORDERS,1000,None);}});
                let t=Instant::now();
                let (lines,notice)=ocr::recognize(&ocr,&img,&c.text_recognize_module,||guard.active())?;
                let inference=t.elapsed();
                crate::log::info("对话",&format!("OCR 完成，耗时 {:.2} 秒，行数：{}",inference.as_secs_f64(),lines.len()));
                let t=Instant::now();let (names,texts)=ocr::clean(&lines);let clean=t.elapsed();
                #[cfg(test)] if texts!=["Hunter","Bile Titan"]{return Err("测试文本识别不符，已停止联网".into())}
                let t=Instant::now();
                check()?;
                let (v,error)=api.translate_while(&c,&texts,"en","zh",||guard.active());
                let translate=t.elapsed();
                match &error{
                    Some(e)=>crate::log::warn("翻译",&format!("对话请求失败，耗时 {:.2} 秒，条数：{}，错误类别：{}",translate.as_secs_f64(),texts.len(),crate::log::error_category(e))),
                    None=>crate::log::info("翻译",&format!("对话请求完成，耗时 {:.2} 秒，条数：{}",translate.as_secs_f64(),texts.len())),
                }
                eprintln!("capture={captured:?} OCR={inference:?} clean={clean:?} translate={:?}",translate);
                let mut rows:Vec<_>=notice.into_iter().collect();if let Some(e)=error{rows.push(format!("{e}, 以下为识别原文:"))}
                if texts.is_empty(){rows.push("无翻译结果".into())}
                rows.extend(names.iter().zip(v).map(|(n,s)|if n.is_empty(){s}else{format!("{n}: {s}")}));
                crate::log::info("对话",&format!("识别流程结束，捕获 {:.2} 秒，OCR {:.2} 秒，清理 {:.2} 秒，翻译 {:.2} 秒，总计 {:.2} 秒，消息数：{}",captured.as_secs_f64(),inference.as_secs_f64(),clean.as_secs_f64(),translate.as_secs_f64(),flow_started.elapsed().as_secs_f64(),texts.len()));
                Ok((rows.join("\n"),lines.iter().map(|l|l.rect).collect()))
            };
            let res=work();
            if let Err(e)=&res{crate::log::warn("对话",&format!("识别或翻译流程失败，总耗时 {:.2} 秒，错误类别：{}",flow_started.elapsed().as_secs_f64(),crate::log::error_category(e)));}
            ui.send(move|a|{a.dialog_busy=false;if a.dialog_id!=id{return}
                if !guard.active(){a.dialog_hide();return}
                let (text,boxes)=res.unwrap_or_else(|e|(format!("识别/翻译出错: {e}"),vec![]));a.dialog_text(&text,true);
                if !boxes.is_empty(){a.boxes.borders(area,&boxes,color(&a.c.border_color));unsafe{SetTimer(a.root,BORDERS,3000,None);}}
                #[cfg(test)] smoke::dialog_done(a,&text);
            });
        });
    }
    fn settings(&mut self){self.hide();self.dialog_hide();self.game.cancel();hooks::PAUSED.set(true);self.form=Some(Form::new(&self.c,&self.texts));}
    fn finish_settings(&mut self){
        let Some(f)=self.form.take() else{return};
        if f.saved{
            let translation=f.c.secret_id!=self.c.secret_id || f.c.secret_key!=self.c.secret_key;
            let recognition=f.c.text_recognize_module!=self.c.text_recognize_module;
            self.c=f.c.clone();self.texts=f.texts.clone();self.base=self.c.text_color.clone();
            self.layout();self.game.refresh(&self.c);
            // 修改短语、位置或热键无需重新连接翻译服务。
            self.warm(translation,recognition);
        }
        drop(f);hooks::setup(self.root,&self.c,cfg!(test)||self.bench.is_some());hooks::PAUSED.set(false);
    }
    fn preset(&mut self,n:usize){
        if n==0{self.put("");self.border(String::new());return}
        let (col,text)=self.texts[n-1].clone();
        if !text.is_empty(){self.put(&text)}
        self.border(if col.is_empty(){self.base.clone()}else{col});
    }
    fn handle_key(&mut self,k:u16,repeat:bool)->bool{
        if input::composing(self.edit){return false}
        let mods=input::message_modifiers();if k==VK_ESCAPE{self.hide();return true}
        if k==VK_TAB{if !repeat{if self.last_tab.is_some_and(|t|t.elapsed().as_millis()<500){self.settings()}else{self.last_tab=Some(Instant::now())}}return true}
        if k==VK_RETURN{if !repeat{self.submit(mods&(MOD_CONTROL|MOD_SHIFT))}return true}
        if self.pending.is_some(){return false}
        match k{VK_UP|VK_DOWN=>self.browse(k==VK_UP),VK_0..=VK_9 if mods==MOD_CONTROL=>self.preset((k-VK_0) as usize),_=>return false}true
    }
    fn event(&mut self,msg:&MSG)->bool{unsafe{
        let (h,m,w,l)=(msg.hwnd,msg.message,msg.wParam,msg.lParam);
        #[cfg(test)] if m==WM_TIMER && h==self.root && w>=70{KillTimer(h,w);smoke::tick(self,w);return true}
        if let Some(f)=&mut self.form{
            if f.event(msg){if f.closed{self.finish_settings()}return true}
        }
        match m{
            HOT if self.form.is_none()=>match w{
                0=>{if self.shown.is_none() && (l as usize!=input::foreground() && self.bench.is_none()){return true}
                    if let Some(t)=self.shown{if t.elapsed().as_millis()>=500{self.hide()}}else{self.open();if self.bench.is_some(){Bench::painted(self);}}},
                1 if l!=0 && l as usize==input::foreground()=>self.dialogue(),_=>()},
            CAPTURE if self.form.is_none() && self.bench.is_none() && l as usize==input::foreground()=>self.game.request_capture(l as usize,&self.c),
            POINTER if self.form.is_none() && self.bench.is_none() && !cfg!(test)=>self.game.pointer(w,hooks::coords(l),&self.c,&self.ui,self.root),
            RESET=>{self.game.cancel();hooks::setup(self.root,&self.c,cfg!(test)||self.bench.is_some());self.hide();self.dialog_hide()},
            WM_TIMER if h==self.root && w==CHECK_TARGET=>{if !self.dialog_target.as_ref().is_some_and(|t|t.active()){self.dialog_hide()}},
            WM_TIMER if h==self.root=>{KillTimer(h,w);match w{
                WARM=>self.warm(true,true),RESTORE=>self.restore(),DIALOG=>self.dialog_hide(),BORDERS=>self.boxes.hide(),BLURRED=>{if input::foreground()!=h as usize{self.hide()}},
                _ if self.bench.is_some()=>Bench::tick(self,w),_=>self.game.timer(w,h)
            }},
            BLUR if h==self.root && self.bench.is_none()=>{if let Some(t)=self.shown{if input::foreground()!=h as usize{if t.elapsed().as_millis()<300{SetTimer(h,BLURRED,300-t.elapsed().as_millis().min(299) as u32,None);}else{self.hide()}}}},
            CLOSE if h==self.dialogue.hwnd || h==self.background.hwnd=>self.dialog_hide(),
            CLOSE if h==self.root && w==WM_CLOSE as usize=>{crate::log::info("程序","主窗口收到关闭消息");PostQuitMessage(0)},
            ACTION if h==self.root && w==SETTINGS=>self.settings(),
            WM_KEYDOWN if h==self.edit && self.shown.is_some()=>return self.handle_key(w as _,l&(1<<30)!=0),
            WM_RBUTTONDOWN if h==self.edit=>{hooks::PAUSED.set(true);self.base=choose(self.root,&self.base,"");hooks::PAUSED.set(false);self.border(self.base.clone());SetForegroundWindow(self.root);SetFocus(self.edit);},
            WM_MBUTTONDOWN if h==self.edit||h==self.root=>{let p=hooks::cursor();let r=rect(self.root);self.drag=Some((p.0-r.left,p.1-r.top));SetCapture(h);},
            WM_MBUTTONUP if self.drag.is_some()=>{self.drag=None;ReleaseCapture();},
            WM_MOUSEMOVE if self.drag.is_some()=>{let (dx,dy)=self.drag.unwrap();SetWindowPos(self.root,null_mut(),msg.pt.x-dx,msg.pt.y-dy,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);},
            _=>return false,
        }true
    }}
}
