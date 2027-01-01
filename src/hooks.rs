use crate::{config::Config,input::*,win::*};
use std::{cell::Cell,ptr::null_mut,time::Instant};
use windows_sys::Win32::{Foundation::*,UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

pub const BENCH_KEY:usize=0x4844424d;
const RING_SLOT:usize=2;
// 方案一新增：第 4 个键盘热键槽位，手动截图键（默认 Shift + -，即 _）。
const CAPTURE_SLOT:usize=3;
#[derive(Default,Clone,Copy)]
// 方案一修复：held_mod 是“按住模式下程序自己会按住的战备键”对应的修饰位（默认 Ctrl）。
// 等待手动截图期间该键一直处于按下状态，匹配手动截图键时要把这一位扣掉。
struct Bindings{hwnd:usize,open:(u32,u16),translate:(u32,u16),ring:(u32,u16),capture:(u32,u16),held_mod:u32,pressed:[u16;4],bench:bool}
thread_local!{
    static KEYS:Cell<Bindings>=Cell::new(Bindings::default());
    pub static PAUSED:Cell<bool>=const{Cell::new(false)};
    pub static TRACK:Cell<bool>=const{Cell::new(false)};
    pub static START:Cell<Option<Instant>>=const{Cell::new(None)};
}
pub fn setup(hwnd:HWND,c:&Config,bench:bool){
    let defaults=Config::default();
    // 录制/INI 里若出现无效值，回退到默认热键。
    let parse=|value:&str,fallback:&str|hotkey(value).or_else(||hotkey(fallback)).unwrap_or((0,VK_F24));
    // 方案一修复：按住模式下战备圆环流程会由程序自己按住战备键（equipment_hotkey，默认 ctrl）打开并保持列表，
    // 等待手动截图期间该键在系统里是按下状态，modifiers() 会把它算进去，因此预先记下它对应的修饰位。
    // 切换模式（不是 hold_down_key）只在开头点按一下，等待期间不会按住，记为 0 不扣。
    let held_mod=if c.equipment_key_type=="hold_down_key"{match vk(&c.equipment_hotkey){
        Some(VK_CONTROL)=>MOD_CONTROL,Some(VK_SHIFT)=>MOD_SHIFT,Some(VK_MENU)=>MOD_ALT,Some(VK_LWIN)|Some(VK_RWIN)=>MOD_WIN,_=>0
    }}else{0};
    KEYS.set(Bindings{hwnd:hwnd as usize,open:if bench{(0,VK_F24)}else{parse(&c.input_hotkey,&defaults.input_hotkey)},translate:parse(&c.dialogue_translate_hotkey,&defaults.dialogue_translate_hotkey),ring:parse(&c.summon_hotkey,&defaults.summon_hotkey),capture:parse(&c.summon_capture_hotkey,&defaults.summon_capture_hotkey),held_mod,pressed:[0;4],bench});
}
pub fn cursor()->(i32,i32){unsafe{let mut p=std::mem::zeroed();GetCursorPos(&mut p);(p.x,p.y)}}
fn point(x:i32,y:i32)->isize{((x as u32 as u64)<<32|y as u32 as u64) as isize}
pub fn coords(l:isize)->(i32,i32){((l>>32) as i32,l as i32)}
// 键盘热键分派：0 输入框，1 对话翻译，RING_SLOT 战备圆环，CAPTURE_SLOT 手动截图（方案一）。
// 战备圆环与手动截图只由键盘热键（可在设置里录制）触发；本程序窗口在前台时不触发。
fn hotkey_id(combo:(u32,u16),b:&Bindings,local:bool)->Option<usize>{
    let k=combo.1;
    if combo==b.open && !(local && k==VK_RETURN){Some(0)}
    else if combo==b.translate && !(local && combo.0==0){Some(1)}
    else if combo==b.ring && !local{Some(RING_SLOT)}
    // 方案一修复：程序在按住模式下自己按住的战备键（held_mod，默认 Ctrl）不算玩家按的修饰键。
    // 例：战备键为按住 Ctrl 时，等待期间按 Del 得到的是 Ctrl+Del，按 - 得到的是 Ctrl+-，默认 _（Shift+-）得到的是 Ctrl+Shift+-；
    // 扣掉 held_mod 后都能与录制的组合键匹配。就算玩家把截图键录制为 Ctrl+Del 这类包含战备键的组合，原始 combo 的直接匹配仍然生效。
    // 只有手动截图键做这个扣除（圆环键、输入框、对话翻译保持原样），且 !local 仍要求本程序不在前台。
    else if !local && (combo==b.capture || (b.held_mod!=0 && (combo.0&!b.held_mod,k)==b.capture)){Some(CAPTURE_SLOT)}
    else{None}
}
unsafe extern "system" fn keyboard_hook(code:i32,w:usize,l:isize)->isize{
    if code==0 && !PAUSED.get(){
        let e=&*(l as *const KBDLLHOOKSTRUCT);let mut b=KEYS.get();let k=e.vkCode as u16;
        if e.dwExtraInfo!=TAG && (!b.bench || e.dwExtraInfo==BENCH_KEY){
            let pressed=e.flags&LLKHF_UP==0;
            if let Some(i)=b.pressed.iter().position(|v|*v==k && k!=0){
                if !pressed{b.pressed[i]=0;KEYS.set(b);if i==RING_SLOT{let (x,y)=cursor();post(b.hwnd as _,POINTER,WM_XBUTTONUP as _,point(x,y));}}
                if b.bench{return 1}
            }else if pressed && [b.open.1,b.translate.1,b.ring.1,b.capture.1].contains(&k){
                let combo=(modifiers(),k);let hwnd=b.hwnd as HWND;
                let foreground=GetForegroundWindow();let local=foreground==hwnd;
                if let Some(i)=hotkey_id(combo,&b,local){
                    b.pressed[i]=k;KEYS.set(b);
                    if i==RING_SLOT{let (x,y)=cursor();post(hwnd,POINTER,WM_XBUTTONDOWN as _,point(x,y))}
                    else if i==CAPTURE_SLOT{post(hwnd,CAPTURE,0,foreground as isize)}
                    else{if i==0{START.set(Some(Instant::now()))}post(hwnd,HOT,i,foreground as isize)}
                    if b.bench{return 1}
                }
            }
        }
    }
    CallNextHookEx(null_mut(),code,w,l)
}
// 鼠标钩子转发：右键（准星 / X2 模式切换）、X2 侧键（核弹射击）以及跟踪期间的移动。
// 鼠标 X1（mouseData>>16==1）不再转发：战备圆环已取消侧键触发，改为键盘热键。
// 返回要随 POINTER 消息投递的 wParam，None 表示忽略。
fn mouse_forward(m:usize,mouse_data:u32,track:bool)->Option<usize>{
    let button=matches!(m as u32,WM_XBUTTONDOWN|WM_XBUTTONUP);
    if !(matches!(m as u32,WM_XBUTTONDOWN|WM_XBUTTONUP|WM_RBUTTONDOWN|WM_RBUTTONUP) || (m as u32==WM_MOUSEMOVE && track)){return None}
    if button{if mouse_data>>16!=2{return None}Some(m|0x10000)}else{Some(m)}
}
unsafe extern "system" fn mouse_hook(code:i32,w:usize,l:isize)->isize{
    if code==0 && !PAUSED.get(){
        let m=w as u32;
        if matches!(m,WM_XBUTTONDOWN|WM_XBUTTONUP|WM_RBUTTONDOWN|WM_RBUTTONUP)|| (m==WM_MOUSEMOVE && TRACK.get()){
            let e=&*(l as *const MSLLHOOKSTRUCT);
            if e.dwExtraInfo!=TAG{
                if let Some(wp)=mouse_forward(w,e.mouseData,TRACK.get()){post(KEYS.get().hwnd as _,POINTER,wp,point(e.pt.x,e.pt.y))}
            }
        }
    }CallNextHookEx(null_mut(),code,w,l)
}
pub struct Hooks(HHOOK,HHOOK);
impl Hooks{pub fn install()->Result<Self,String>{unsafe{
    let module=windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
    let h=Self(SetWindowsHookExW(WH_KEYBOARD_LL,Some(keyboard_hook),module,0),SetWindowsHookExW(WH_MOUSE_LL,Some(mouse_hook),module,0));
    if h.0.is_null() || h.1.is_null(){return Err("无法注册键盘或鼠标快捷键".into())}Ok(h)
}}}
impl Drop for Hooks {fn drop(&mut self){unsafe{UnhookWindowsHookEx(self.0);UnhookWindowsHookEx(self.1);}}}

#[test]
fn ring_hotkey_is_keyboard_only(){
    // 只验证分派逻辑，不注册真实钩子、不注入按键。
    let base=Bindings{open:(MOD_CONTROL,VK_OEM_2),translate:(MOD_CONTROL,VK_OEM_5),ring:(0,VK_OEM_5),..Default::default()};
    assert_eq!(hotkey_id((0,VK_OEM_5),&base,false),Some(RING_SLOT));           // 默认反斜杠单键
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_5),&base,false),Some(1));          // ctrl + \ 仍是对话翻译
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_2),&base,false),Some(0));          // ctrl + / 仍是输入框
    assert_eq!(hotkey_id((0,VK_OEM_5),&base,true),None);                        // 本程序前台时不触发
    assert_eq!(hotkey_id((MOD_SHIFT,VK_OEM_5),&base,false),None);               // 多按修饰键不触发
    let combo=Bindings{ring:(MOD_ALT,VK_F9),..base};
    assert_eq!(hotkey_id((MOD_ALT,VK_F9),&combo,false),Some(RING_SLOT));        // 录制为组合键后生效
    assert_eq!(hotkey_id((0,VK_F9),&combo,false),None);
}

#[test]
fn capture_hotkey_is_keyboard_only(){
    // 方案一新增：只验证分派逻辑，不注册真实钩子、不注入按键。
    let defaults=Config::default();
    let base=Bindings{open:hotkey(&defaults.input_hotkey).unwrap(),translate:hotkey(&defaults.dialogue_translate_hotkey).unwrap(),
        ring:hotkey(&defaults.summon_hotkey).unwrap(),capture:hotkey(&defaults.summon_capture_hotkey).unwrap(),..Default::default()};
    assert_eq!(base.capture,(MOD_SHIFT,VK_OEM_MINUS));                           // 默认 _ = Shift + -
    assert_eq!(hotkey_id((MOD_SHIFT,VK_OEM_MINUS),&base,false),Some(CAPTURE_SLOT));
    assert_eq!(hotkey_id((MOD_SHIFT,VK_OEM_MINUS),&base,true),None);             // 本程序前台时不触发
    assert_eq!(hotkey_id((0,VK_OEM_MINUS),&base,false),None);                    // 单按 - 不触发
    assert_eq!(hotkey_id((MOD_SHIFT|MOD_CONTROL,VK_OEM_MINUS),&base,false),None);// 多按修饰键不触发
    assert_eq!(hotkey_id((0,VK_OEM_5),&base,false),Some(RING_SLOT));             // 圆环键仍是圆环
    let combo=Bindings{capture:(MOD_ALT,VK_F8),..base};
    assert_eq!(hotkey_id((MOD_ALT,VK_F8),&combo,false),Some(CAPTURE_SLOT));      // 录制为组合键后生效
    assert_eq!(hotkey_id((MOD_SHIFT,VK_OEM_MINUS),&combo,false),None);
    assert_eq!(hotkey_id((MOD_ALT,VK_F8),&combo,true),None);
}

#[test]
fn capture_hotkey_ignores_program_held_equipment_modifier(){
    // 方案一修复：按住模式下程序自己按住 Ctrl（equipment_hotkey=ctrl）打开并保持列表，
    // 等待手动截图期间系统里 Ctrl 是按下状态，按 Del / - / _ 都应照常触发手动截图。
    let base=Bindings{open:(MOD_CONTROL,VK_OEM_2),translate:(MOD_CONTROL,VK_OEM_5),ring:(0,VK_OEM_3),capture:(0,VK_DELETE),held_mod:MOD_CONTROL,..Default::default()};
    assert_eq!(hotkey_id((MOD_CONTROL,VK_DELETE),&base,false),Some(CAPTURE_SLOT));               // Ctrl 由程序按住时按 Del
    assert_eq!(hotkey_id((0,VK_DELETE),&base,false),Some(CAPTURE_SLOT));                         // 没有按住 Ctrl 时按 Del 同样有效
    assert_eq!(hotkey_id((MOD_CONTROL|MOD_SHIFT,VK_DELETE),&base,false),None);                   // 多按了玩家自己的 Shift 不算
    assert_eq!(hotkey_id((MOD_CONTROL,VK_DELETE),&base,true),None);                              // 本程序前台仍不触发
    let minus=Bindings{capture:(0,VK_OEM_MINUS),..base};
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_MINUS),&minus,false),Some(CAPTURE_SLOT));           // 录制为 - 时 Ctrl+- 命中
    assert_eq!(hotkey_id((MOD_CONTROL|MOD_SHIFT,VK_OEM_MINUS),&minus,false),None);
    let under=Bindings{capture:(MOD_SHIFT,VK_OEM_MINUS),..base};
    assert_eq!(hotkey_id((MOD_CONTROL|MOD_SHIFT,VK_OEM_MINUS),&under,false),Some(CAPTURE_SLOT)); // 默认 _ = Shift+-，Ctrl+Shift+- 命中
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_MINUS),&under,false),None);                         // 只按 Ctrl+- 不是 _
    let with_ctrl=Bindings{capture:(MOD_CONTROL,VK_DELETE),..base};
    assert_eq!(hotkey_id((MOD_CONTROL,VK_DELETE),&with_ctrl,false),Some(CAPTURE_SLOT));          // 录制为 Ctrl+Del 时直接匹配仍有效
    let toggle=Bindings{held_mod:0,..base};
    assert_eq!(hotkey_id((MOD_CONTROL,VK_DELETE),&toggle,false),None);                           // 切换模式不扣修饰位：Ctrl+Del 不命中单键 Del
    assert_eq!(hotkey_id((0,VK_DELETE),&toggle,false),Some(CAPTURE_SLOT));
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_2),&base,false),Some(0));                           // 不误伤：Ctrl+/ 仍是输入框
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_5),&base,false),Some(1));                           // 不误伤：Ctrl+\ 仍是对话翻译
    assert_eq!(hotkey_id((0,VK_OEM_3),&base,false),Some(RING_SLOT));                             // 不误伤：圆环键不变
    assert_eq!(hotkey_id((MOD_CONTROL,VK_OEM_3),&base,false),None);                              // 圆环键不做扣除
}#[test]
fn x1_side_button_is_no_longer_forwarded(){
    assert_eq!(mouse_forward(WM_XBUTTONDOWN as usize,1<<16,false),None);        // X1 按下不再转发
    assert_eq!(mouse_forward(WM_XBUTTONUP as usize,1<<16,false),None);          // X1 松开不再转发
    assert_eq!(mouse_forward(WM_XBUTTONDOWN as usize,2<<16,false),Some(WM_XBUTTONDOWN as usize|0x10000)); // X2 保留
    assert_eq!(mouse_forward(WM_XBUTTONUP as usize,2<<16,false),Some(WM_XBUTTONUP as usize|0x10000));
    assert_eq!(mouse_forward(WM_XBUTTONDOWN as usize,3<<16,false),None);        // 其它 X 键不转发
    assert_eq!(mouse_forward(WM_RBUTTONDOWN as usize,0,false),Some(WM_RBUTTONDOWN as usize));
    assert_eq!(mouse_forward(WM_MOUSEMOVE as usize,0,false),None);
    assert_eq!(mouse_forward(WM_MOUSEMOVE as usize,0,true),Some(WM_MOUSEMOVE as usize));
}