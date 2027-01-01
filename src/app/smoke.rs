use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::Ime::*;

thread_local!{
    pub(super) static TARGET:Cell<usize>=const{Cell::new(0)};
    static STEP:Cell<usize>=const{Cell::new(0)};
    static T:Cell<Instant>=Cell::new(Instant::now());
    static HEART:Cell<Instant>=Cell::new(Instant::now());
    static GAP:Cell<Duration>=const{Cell::new(Duration::ZERO)};
    static LABEL:Cell<HWND>=const{Cell::new(null_mut())};
    static FONT:Cell<HFONT>=const{Cell::new(null_mut())};
}
fn paid()->bool{std::env::var("HD2_PAID_TEST").as_deref()==Ok("yes")}

// 测试构建沿用真实的翻译客户端，只让固定的合成正文进入本机回环。
fn offline_api(c:&mut Config) {
    use std::io::{BufRead,BufReader,Read,Write};
    let socket=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    c.secret_id=format!("http://{}/v1",socket.local_addr().unwrap());
    c.secret_key="offline-fixture".into();
    thread::spawn(move||{
        for (request,response) in [
            ("第1句：虫族增援","Bug Breach"),
            ("第1句：加农炮塔","Cannon Turret"),
            ("第1句：Hunter\n第2句：Bile Titan","跳虫\n泰坦"),
        ] {
            let (mut stream,_)=socket.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut read=BufReader::new(&mut stream);
            let mut len=0;
            for line in read.by_ref().lines().map_while(Result::ok).take_while(|l|!l.is_empty()) {
                if let Some(s)=line.to_ascii_lowercase().strip_prefix("content-length:"){len=s.trim().parse().unwrap()}
            }
            assert!((1..16384).contains(&len));
            let mut body=vec![0;len];read.read_exact(&mut body).unwrap();
            let json:serde_json::Value=serde_json::from_slice(&body).unwrap();
            assert!(json["model"]=="deepseek-chat" && json["messages"][1]["content"]==request);
            let data=serde_json::json!({"choices":[{"message":{"content":response}}]}).to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).unwrap();
        }
    });
}

unsafe extern "system" fn candidate(hwnd:HWND,_:isize)->i32{
    if IsWindowVisible(hwnd)!=0{
        let mut name=[0u16;128];let n=GetClassNameW(hwnd,name.as_mut_ptr(),128);
        let class=String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase();
        if class.contains("candidate") || class.contains("ime.") || class.contains("ime ui"){
            let r=rect(hwnd);println!("IME window {class}: {},{} {}x{}",r.left,r.top,r.right-r.left,r.bottom-r.top);
        }
    }1
}

#[test]
#[ignore="交互桌面：需中文拼音输入法，限测试窗口。HD2_PAID_TEST=yes 时最多真正调用三次"]
fn desktop(){run().unwrap();assert_eq!(STEP.get(),5)}

#[test]
#[ignore="交互桌面：缺少密钥时的自动恢复、失焦、取消和会话消息，限合成窗口"]
fn desktop_recovery(){STEP.set(10);run().unwrap();assert_eq!(STEP.get(),14)}

fn recovery_start(a:&mut App){unsafe{
    a.hide();
    let target=make(null_mut(),"EDIT","",WS_POPUP|(ES_MULTILINE|ES_WANTRETURN) as u32,WS_EX_TOPMOST,(100,100,440,120),0);
    assert!(!target.is_null());show(target,true);assert!(input::activate(target as _));SetFocus(target);
    // 不登记为白名单窗口时，前台测试编辑框不能触发对话、截图或游戏操作。
    a.dialogue();assert!(!a.dialog_busy && a.last_capture.is_none());
    assert!(!crate::app::game_process(std::process::id()));
    TARGET.set(target as _);
    a.c.window_type_limit="window_type_full_screen".into();a.open();assert!(a.shown.is_none());
    a.c.window_type_limit="window_type_customize".into();a.c.customize_program_title="测试标题".into();
    a.open();assert!(a.shown.is_none());
    set_window_text(target,"窗口测试标题");a.open();assert!(a.shown.is_some());
    set_window_text(target,"");a.c.window_type_limit="window_type_unlimited".into();
    assert_eq!(a.target,TARGET.get());assert!(a.c.secret_key.is_empty());
    for i in 0..101{a.remember(&i.to_string());}a.remember("99");
    assert_eq!(a.history.len(),99);assert_eq!(a.history.front().unwrap(),"2");assert_eq!(a.history.back().unwrap(),"99");
    SetTimer(a.root,80,150,None);SetTimer(a.root,79,10000,None);
}}

pub fn start(a:&mut App){unsafe{
    if STEP.get()==10{return recovery_start(a)}
    let mut c=Config::default();
    if paid(){c.secret_key=config::api_key_from_env().unwrap();}else{offline_api(&mut c);}
    a.base.clear();a.border(String::new());a.layout();
    let target=make(null_mut(),"EDIT","",WS_POPUP|(ES_MULTILINE|ES_WANTRETURN) as u32,WS_EX_TOPMOST,(100,100,440,120),0);
    assert!(!target.is_null());show(target,true);TARGET.set(target as _);a.target=target as _;
    let im=ImmGetContext(a.edit);println!("IME context={} layout={:04x} open={} focus={}",!im.is_null(),GetKeyboardLayout(0) as usize & 65535,ImmGetOpenStatus(im),GetFocus()==a.edit);ImmReleaseContext(a.edit,im);
    let t=Instant::now();a.settings();println!("settings={:?}",t.elapsed());
    a.form.as_mut().unwrap().desktop_checks(target);a.finish_settings();
    assert!(a.form.is_none() && !hooks::PAUSED.get());
    assert_eq!(a.c.text_recognize_module,"windows_ocr");assert_eq!(a.texts[8].1,"桌面测试 100%");
    let size=rect(a.root);assert_eq!(size.right-size.left,px(345));
    a.c=c;a.texts=config::default_texts();a.layout();
    assert!(input::activate(target as _));SetFocus(target);a.open();assert_eq!(a.target,TARGET.get());
    for i in 1..=9 {a.preset(i);assert_eq!(read_window_text(a.edit),a.texts[i-1].1);assert_eq!(a.temp,a.texts[i-1].0);}
    let orig=std::mem::replace(&mut a.texts[0],("#FF6600".into(),String::new()));
    a.preset(1);assert_eq!(a.temp,"#FF6600");assert_eq!(read_window_text(a.edit),a.texts[8].1);a.texts[0]=orig;
    a.preset(0);assert!(read_window_text(a.edit).is_empty() && a.temp.is_empty());
    assert!(a.handle_key(VK_ESCAPE,false));assert_eq!(IsWindowVisible(a.root),0);
    assert!(input::activate(target as _));SetFocus(target);a.open();
    let (api,c,engine)=(a.api.clone(),a.c.clone(),a.engine.clone());
    thread::spawn(move||{let t=Instant::now();if paid(){println!("warmup={} {:?}",api.warmup(&c),t.elapsed())}});
    thread::spawn(move||{let t=Instant::now();engine.warmup().unwrap();println!("init={:?}",t.elapsed());let t=Instant::now();ocr::dictionary();println!("dictionary={:?}",t.elapsed())});
    SetTimer(a.root,73,200,None);SetTimer(a.root,79,30000,None);
}}
pub fn tick(a:&mut App,id:usize){unsafe{
    match id{
        70=>{
            assert_eq!(GetFocus(),a.edit);assert_eq!(a.target,TARGET.get());assert_eq!(input::foreground(),a.root as usize);
            let s=["终端，中文🙂","虫族增援","加农炮塔","颜色"][STEP.get()];a.put(s);assert_eq!(read_window_text(a.edit),s);
            if STEP.get()==2{a.c.input_method="pynput".into();}
            if STEP.get()==3{a.c.input_before_enter=false;a.c.input_after_enter=false;a.border("#FF6600".into());}
            T.set(Instant::now());HEART.set(T.get());SetTimer(a.root,71,15,None);
            // 组合键只在本测试线程的消息状态中构造，绝不向系统注入组合键。
            let mut saved=[0u8;256];assert_ne!(GetKeyboardState(saved.as_mut_ptr()),0);
            let mut keys=[0u8;256];
            if let Some(k)=[None,Some(VK_SHIFT),Some(VK_CONTROL),None][STEP.get()]{keys[k as usize]=0x80;}
            assert_ne!(SetKeyboardState(keys.as_ptr()),0);
            let ok=a.handle_key(VK_RETURN,false) && a.handle_key(VK_RETURN,true);
            assert_ne!(SetKeyboardState(saved.as_ptr()),0);assert!(ok && a.pending.is_some());
        },
        71=>{GAP.set(GAP.get().max(HEART.replace(Instant::now()).elapsed()));SetTimer(a.root,71,15,None);},
        72=>{
            assert_eq!(input::foreground(),TARGET.get());T.set(Instant::now());a.dialogue();
        },
        73=>{
            assert_eq!(GetFocus(),a.edit);assert_eq!(input::foreground(),a.root as usize);
            for &k in b"ZHONGWEN"{assert_eq!(input::foreground(),a.root as usize);assert_eq!(input::modifiers(),0);assert!(input::tap(k as _,0))}
            SetTimer(a.root,74,400,None);
        },
        74=>{
            assert_eq!(GetFocus(),a.edit);assert_eq!(input::foreground(),a.root as usize);
            let im=ImmGetContext(a.edit);let candidate=ImmGetCandidateListW(im,0,null_mut(),0);ImmReleaseContext(a.edit,im);
            let r=rect(a.edit);println!("IME composing={} candidate_bytes={candidate} edit={},{}",input::composing(a.edit),r.left,r.top);
            assert!(input::composing(a.edit),"需启用中文拼音输入法");
            EnumWindows(Some(self::candidate),0);assert_eq!(input::foreground(),a.root as usize);assert_eq!(input::modifiers(),0);assert!(input::tap(VK_SPACE,0));SetTimer(a.root,75,150,None);
        },
        75=>{
            let s=read_window_text(a.edit);println!("IME committed_zhongwen={} chars={}",s.trim()=="中文",s.chars().count());
            assert!(s.trim()=="中文");
            // 数字预设只用 preset() 在本窗口验证，避免触发桌面已有的全局快捷键。
            a.put("");SetTimer(a.root,70,30,None);
        },
        79=>panic!("timeout at step {}",STEP.get()),
        80=>{
            println!("after scope checks: shown={} foreground_target={} focus={} visible={}",a.shown.is_some(),input::foreground()==TARGET.get(),GetFocus()==a.edit,IsWindowVisible(a.root));
            assert_eq!(input::foreground(),a.root as usize);
            a.put("失败后恢复");a.submit(MOD_SHIFT);SetTimer(a.root,81,250,None);
        },
        81=>{
            assert!(read_window_text(a.edit).contains("未发送"));
            assert!(read_window_text(TARGET.get() as _).is_empty());
            STEP.set(11);SetTimer(a.root,82,2550,None);
        },
        82=>{
            assert_eq!(read_window_text(a.edit),"失败后恢复");assert!(a.pending.is_none());
            a.submit(MOD_CONTROL);let cancelled=a.cancelled.clone();
            a.handle_key(VK_ESCAPE,false);
            assert!(cancelled.load(Ordering::Acquire) && a.pending.is_none());
            let target=TARGET.get();assert!(input::activate(target));SetFocus(target as _);
            // 工作线程执行前取消，验证真实窗口关联、计时器与工作线程失效。
            a.open();a.dialogue();assert!(a.dialog_busy);a.dialog_hide();
            STEP.set(12);SetTimer(a.root,83,350,None);
        },
        83=>{
            assert!(!a.dialog_open && !a.dialog_busy && a.dialog_target.is_none());
            assert!(read_window_text(TARGET.get() as _).is_empty());
            a.open();assert_eq!(read_window_text(a.edit),"失败后恢复");
            a.dialog_text("会话通知验证",true);
            assert_ne!(IsWindowVisible(a.dialogue.hwnd),0);
            SendMessageW(a.root,WM_WTSSESSION_CHANGE,WTS_SESSION_LOCK as _,0);
            STEP.set(13);SetTimer(a.root,84,100,None);
        },
        84=>{
            assert_eq!(IsWindowVisible(a.root),0);assert_eq!(IsWindowVisible(a.dialogue.hwnd),0);
            SendMessageW(a.root,WM_WTSSESSION_CHANGE,WTS_SESSION_UNLOCK as _,0);
            SetTimer(a.root,85,100,None);
        },
        85=>{
            assert!(input::activate(TARGET.get()));a.open();assert_eq!(GetFocus(),a.edit);
            a.game.desktop_layers(&a.c,a.root,&a.ui);
            let r=rect(a.root);let mut msg:MSG=std::mem::zeroed();msg.hwnd=a.edit;
            msg.message=WM_MBUTTONDOWN;assert!(a.event(&msg));assert_eq!(GetCapture(),a.edit);
            let (x,y)=hooks::cursor();msg.pt=POINT{x:x-50,y:y-35};msg.message=WM_MOUSEMOVE;assert!(a.event(&msg));
            let moved=rect(a.root);assert_eq!((moved.left,moved.top),(r.left-50,r.top-35));
            msg.message=WM_MBUTTONUP;assert!(a.event(&msg));assert!(GetCapture().is_null());
            assert!(input::activate(TARGET.get()));SetTimer(a.root,86,450,None);
        },
        86=>{
            assert!(a.shown.is_none());assert_eq!(IsWindowVisible(a.root),0);
            assert!(input::send_text(TARGET.get(),"取消",&a.c,||false).is_err());
            assert!(read_window_text(TARGET.get() as _).is_empty());DestroyWindow(TARGET.get() as _);
            STEP.set(14);PostQuitMessage(0);
        },
        _=>unreachable!()
    }
}}
pub fn sent(a:&mut App,text:&str,result:&Result<(),String>){unsafe{
    assert!(result.is_ok());let target=TARGET.get() as HWND;let got=read_window_text(target);assert_eq!(got.trim(),text);
    if STEP.get()==3{assert_eq!(got,"<c=ffFF6600>颜色");}else{assert!(got.starts_with('\r')&&got.ends_with('\n'));}
    println!("send {} elapsed={:?} chars={}",STEP.get(),T.get().elapsed(),text.chars().count());
    match STEP.get(){0=>assert_eq!(text,"终端，中文🙂"),1=>assert!(text.is_ascii()),2=>assert!(text.starts_with("加农炮塔 | ")),3=>assert_eq!(a.temp,a.base),_=>unreachable!()}
    STEP.set(STEP.get()+1);set_window_text(target,"");
    if STEP.get()<4 {a.open();a.put("草稿");a.browse(true);assert_eq!(read_window_text(a.edit),["终端，中文🙂","虫族增援","加农炮塔"][STEP.get()-1]);a.browse(false);assert_eq!(read_window_text(a.edit),"草稿");SetTimer(a.root,70,140,None);return}
    let (x,y,w,h)=ocr::region(&a.c,false);
    let label=make(null_mut(),"STATIC","Alpha: Hunter\r\nBravo: Bile Titan",WS_POPUP,WS_EX_TOPMOST|WS_EX_NOACTIVATE,(x,y,w,h),0);
    LABEL.set(label);FONT.set(font(32,"Arial"));
    SendMessageW(label,WM_SETFONT,FONT.get() as _,1);show(label,true);UpdateWindow(label);assert!(input::activate(target as _));SetFocus(target);
    SetTimer(a.root,72,200,None);
}}
pub fn dialog_done(a:&mut App,text:&str){unsafe{
    println!("dialog elapsed={:?} max_ui_heartbeat_gap={:?} paid={} visible={}",T.get().elapsed(),GAP.get(),paid(),IsWindowVisible(a.dialogue.hwnd));
    assert!(text.contains("Alpha: 跳虫")&&text.contains("Bravo: 泰坦")&&!text.contains("已改用"),"OCR or display error");
    for w in [a.dialogue.hwnd,a.background.hwnd,a.boxes.hwnd]{assert_ne!(IsWindowVisible(w),0);}
    assert!(GAP.get()<Duration::from_secs(1));
    a.dialog_hide();for w in [a.dialogue.hwnd,a.background.hwnd,a.boxes.hwnd]{assert_eq!(IsWindowVisible(w),0);}
    if !paid() && a.c.text_recognize_module=="rapid_ocr"{
        a.c.text_recognize_module="windows_ocr".into();SetTimer(a.root,72,1050,None);return
    }
    DestroyWindow(LABEL.get());DeleteObject(FONT.get());DestroyWindow(TARGET.get() as _);
    STEP.set(5);PostQuitMessage(0);
}}
