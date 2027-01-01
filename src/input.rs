use crate::config::Config;
use std::{ptr::null_mut,thread::sleep,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::HWND,Media::{timeBeginPeriod,timeEndPeriod},UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

pub const TAG:usize=0x48443243;
pub struct Precise(bool);
impl Precise {pub fn new()->Self{Self(unsafe{timeBeginPeriod(1)==0})}}
impl Drop for Precise {fn drop(&mut self){if self.0{unsafe{timeEndPeriod(1);}}}}
pub fn delay(ms:i32){if ms>0{sleep(Duration::from_millis(ms as u64))}}
pub fn down(key:u16)->bool{unsafe{GetAsyncKeyState(key as i32)<0}}
pub fn modifiers()->u32{
    modifier_mask(down)
}
// 消息队列中的按键状态与当前 WM_KEYDOWN 同步。快速松开的 Ctrl/Shift
// 在处理回车时可能已不在全局物理键状态中，不能据此改变发送模式。
pub fn message_modifiers()->u32{
    modifier_mask(|key|unsafe{GetKeyState(key as i32)<0})
}
fn modifier_mask(pressed:impl Fn(u16)->bool)->u32{
    [(VK_SHIFT,MOD_SHIFT),(VK_CONTROL,MOD_CONTROL),(VK_MENU,MOD_ALT),(VK_LWIN,MOD_WIN),(VK_RWIN,MOD_WIN)].into_iter().filter(|(k,_)|pressed(*k)).fold(0,|m,(_,f)|m|f)
}
pub fn wait_release(active:impl Fn()->bool)->bool{
    let start=Instant::now();while (8..=254).any(|k| k!=VK_PROCESSKEY && k!=VK_PACKET && down(k)){
        if !active() || start.elapsed()>=Duration::from_secs(3){return false}delay(10)
    }active()
}
pub fn foreground()->usize{unsafe{GetForegroundWindow() as usize}}
pub fn activate(target:usize)->bool{unsafe{
    let hwnd=target as HWND;if hwnd.is_null()||IsWindow(hwnd)==0{return false}
    if IsIconic(hwnd)!=0{ShowWindowAsync(hwnd,SW_RESTORE);}
    SetForegroundWindow(hwnd);foreground()==target
}}
fn keyboard(vk:u16,scan:u16,flags:u32)->INPUT{INPUT{r#type:INPUT_KEYBOARD,Anonymous:INPUT_0{ki:KEYBDINPUT{wVk:vk,wScan:scan,dwFlags:flags,time:0,dwExtraInfo:TAG}}}}
fn inject(events:&[INPUT])->bool{unsafe{SendInput(events.len() as _,events.as_ptr(),std::mem::size_of::<INPUT>() as _)==events.len() as u32}}
pub fn key(k:u16,up:bool)->bool{
    let extended=if (VK_PRIOR..=VK_DOWN).contains(&k) || matches!(k,VK_INSERT|VK_DELETE){KEYEVENTF_EXTENDEDKEY}else{0};
    let scan=unsafe{MapVirtualKeyW(k as _,MAPVK_VK_TO_VSC)} as u16;
    inject(&[keyboard(k,scan,extended|if up{KEYEVENTF_KEYUP}else{0})])
}
pub fn tap(k:u16,ms:i32)->bool{if !key(k,false){return false}delay(ms);key(k,true)}
pub fn mouse(flags:u32,dx:i32,dy:i32)->bool{inject(&[INPUT{r#type:INPUT_MOUSE,Anonymous:INPUT_0{mi:MOUSEINPUT{dx,dy,mouseData:0,dwFlags:flags,time:0,dwExtraInfo:TAG}}}])}
pub fn send_text(target:usize,text:&str,c:&Config,active:impl Fn()->bool)->Result<(),String>{
    let _precision=Precise::new();
    let focused=||active() && target!=0 && foreground()==target;
    if !wait_release(&active){return Err("按键尚未松开或已取消".into())}
    delay(c.wait_time_before_input);
    let mut letter=false;
    let failed="输入被中断，请检查目标窗口及管理员权限";
    if !focused() || (c.input_before_enter && !tap(VK_RETURN,50)){return Err(failed.into())}
    for ch in text.chars().filter(|c|!matches!(c,'\n'|'\r'|'\0')){
        if !focused(){return Err(failed.into())}
        if c.input_method=="pynput" && letter && !ch.is_ascii_alphabetic() && !tap(VK_SHIFT,10){return Err(failed.into())}
        letter=ch.is_ascii_alphabetic();
        let mut units=[0;2];let units=ch.encode_utf16(&mut units);
        let mut events=[keyboard(0,0,0);4];
        for (pair,unit) in events.chunks_mut(2).zip(units.iter()){
            pair[0]=keyboard(0,*unit,KEYEVENTF_UNICODE);
            pair[1]=keyboard(0,*unit,KEYEVENTF_UNICODE|KEYEVENTF_KEYUP);
        }
        if !focused() || !inject(&events[..units.len()*2]){return Err(failed.into())}
        delay(c.input_interval_time);
    }
    if c.input_after_enter && (!focused() || !tap(VK_RETURN,50)){return Err(failed.into())}Ok(())
}
const NAMES:&[(&str,u16)]=&[("enter",VK_RETURN),("esc",VK_ESCAPE),("ctrl",VK_CONTROL),("shift",VK_SHIFT),("alt",VK_MENU),("win",VK_LWIN),("tab",VK_TAB),("space",VK_SPACE),("backspace",VK_BACK),("up",VK_UP),("down",VK_DOWN),("left",VK_LEFT),("right",VK_RIGHT),("home",VK_HOME),("end",VK_END),("insert",VK_INSERT),("delete",VK_DELETE),("page up",VK_PRIOR),("page down",VK_NEXT),("caps lock",VK_CAPITAL),("pause",VK_PAUSE),("scroll lock",VK_SCROLL),("/",VK_OEM_2),("\\",VK_OEM_5),("=",VK_OEM_PLUS),("-",VK_OEM_MINUS),("`",VK_OEM_3),("[",VK_OEM_4),("]",VK_OEM_6),(";",VK_OEM_1),("'",VK_OEM_7),(",",VK_OEM_COMMA),(".",VK_OEM_PERIOD),("plus",VK_ADD),("decimal",VK_DECIMAL),("multiply",VK_MULTIPLY),("divide",VK_DIVIDE),("subtract",VK_SUBTRACT)];
pub fn key_name(vk:u16)->Option<String>{match vk{
    VK_LCONTROL|VK_RCONTROL=>Some("ctrl".into()),VK_LSHIFT|VK_RSHIFT=>Some("shift".into()),VK_LMENU|VK_RMENU=>Some("alt".into()),VK_RWIN=>Some("win".into()),
    VK_F1..=VK_F24=>Some(format!("f{}",vk-VK_F1+1)),VK_NUMPAD0..=VK_NUMPAD9=>Some(format!("num {}",vk-VK_NUMPAD0)),
    48..=57|65..=90=>Some((vk as u8 as char).to_ascii_lowercase().to_string()),
    _=>NAMES.iter().find(|(_,k)|vk==*k).map(|(n,_)|n.to_string())
}}
pub fn vk(name:&str)->Option<u16>{let n=name.trim().to_ascii_lowercase();match n.as_str(){"return"=>Some(VK_RETURN),"escape"=>Some(VK_ESCAPE),"control"=>Some(VK_CONTROL),"windows"=>Some(VK_LWIN),_=> (8..=254).find(|k|key_name(*k).as_deref()==Some(n.as_str()))}}
pub fn hotkey(name:&str)->Option<(u32,u16)>{
    // 方案一新增：下划线 _ 在物理键盘上是 Shift + -（VK_OEM_MINUS）。不把 "_" 直接放进 NAMES，避免与 "-" 的 key_name 冲突。
    if name.trim()=="_" {return Some((MOD_SHIFT,VK_OEM_MINUS));}
    let mut mods=0;let mut key=None;
    for token in name.split('+'){match vk(token)?{VK_CONTROL=>mods|=MOD_CONTROL,VK_SHIFT=>mods|=MOD_SHIFT,VK_MENU=>mods|=MOD_ALT,VK_LWIN=>mods|=MOD_WIN,k if key.is_none()=>key=Some(k),_=>return None}}
    Some((mods,key?))
}
pub fn composing(edit:HWND)->bool{use windows_sys::Win32::UI::Input::Ime::*;unsafe{let im=ImmGetContext(edit);if im.is_null(){return false}let n=ImmGetCompositionStringW(im,GCS_COMPSTR,null_mut(),0);ImmReleaseContext(edit,im);n>0}}

#[test]
fn mappings(){assert_eq!(hotkey("="),Some((0,VK_OEM_PLUS)));assert_eq!(hotkey("\\"),Some((0,VK_OEM_5)));assert_eq!(hotkey("ctrl + \\"),Some((MOD_CONTROL,VK_OEM_5)));assert!(hotkey("ctrl").is_none());assert_eq!(hotkey("ctrl + /"),Some((MOD_CONTROL,VK_OEM_2)));assert!(hotkey("a+b").is_none());
    // 方案一新增：手动截图默认键 _ 解析为 Shift + -。
    assert_eq!(hotkey("_"),Some((MOD_SHIFT,VK_OEM_MINUS)));assert_eq!(hotkey("-"),Some((0,VK_OEM_MINUS)));assert_eq!(hotkey("ctrl + -"),Some((MOD_CONTROL,VK_OEM_MINUS)));assert_eq!(hotkey("ctrl + _"),None);}
