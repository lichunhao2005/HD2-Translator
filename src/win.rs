use std::ffi::OsStr;
use std::iter::once;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null,null_mut};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,UI::{Controls::Dialogs::*,WindowsAndMessaging::*}};
use crate::ocr::Area;

pub const ACTION:u32=WM_APP+1;
pub const WORK:u32=WM_APP+2;
pub const HOT:u32=WM_APP+3;
pub const POINTER:u32=WM_APP+4;
pub const BLUR:u32=WM_APP+5;
pub const SCROLL:u32=WM_APP+6;
pub const CLOSE:u32=WM_APP+7;
pub const RESET:u32=WM_APP+8;
pub const CAPTURE:u32=WM_APP+9;
pub const COLOR_KEY:u32=0x110f11;

pub fn post(h:HWND,m:u32,w:usize,l:isize){unsafe{PostMessageW(h,m,w,l);}}
pub fn show(h:HWND,visible:bool){unsafe{ShowWindow(h,if visible{SW_SHOWNOACTIVATE}else{SW_HIDE});}}
pub fn screen()->(i32,i32){unsafe{(GetSystemMetrics(0),GetSystemMetrics(1))}}
pub fn scale()->f64{unsafe{windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as f64/96.}}
pub fn px(v:i32)->i32{(v as f64*scale()).round() as i32}
pub fn input_area(c:&crate::config::Config)->Area{
    fit_input(screen(),(px(c.input_width),px(c.input_height)),(px(c.input_right_margin),px(c.input_bottom_margin)))
}
fn fit_input((w,h):(i32,i32),(a,b):(i32,i32),(right,bottom):(i32,i32))->Area{
    // 换到小屏或调高缩放后仍应能找到输入框和设置按钮。
    ((w-a-right).max(0),(h-b-bottom).max(0),a.min(w),b.min(h))
}
#[test]
fn input_position_after_resize(){
    assert_eq!(fit_input((1920,1080),(300,50),(40,50)),(1580,980,300,50));
    assert_eq!(fit_input((1280,720),(450,75),(1500,1500)),(0,0,450,75));
    assert_eq!(fit_input((1280,720),(1500,1500),(0,0)),(0,0,1280,720));
}
pub fn dialogue_area((x,y,w,_):Area, lift:i32, height:i32, (sw,sh):(i32,i32))->Area {
    let w=w.clamp(1,sw.max(1));
    let h=height.clamp(1,sh.max(1));
    (x.clamp(0,(sw-w).max(0)), y.saturating_sub(lift).clamp(0,(sh-h).max(0)),w,h)
}

#[test]
fn dialogue_preview_position() {
    let input=(1580,980,300,50);
    assert_eq!(dialogue_area(input,350,100,(1920,1080)),(1580,630,300,100));
    assert_eq!(dialogue_area(input,-100,100,(1920,1080)),(1580,980,300,100));
    assert_eq!(dialogue_area(input,2000,100,(1920,1080)),(1580,0,300,100));
    assert_eq!(dialogue_area(input,350,100,(200,60)),(0,0,200,60));
}
pub fn rect(hwnd:HWND)->RECT{unsafe{let mut r=std::mem::zeroed();GetWindowRect(hwnd,&mut r);r}}
pub fn color(s:&str)->u32{
    let raw=s.trim_start_matches('#');let hex=if raw.len()==3{raw.chars().flat_map(|c|[c,c]).collect()}else{raw.to_string()};
    u32::from_str_radix(&hex,16).unwrap_or(0xaaaaaa).swap_bytes()>>8
}
pub fn choose(hwnd:HWND,initial:&str,default:&str)->String{unsafe{
    let mut opts:CHOOSECOLORW=std::mem::zeroed();let mut custom=[0xffffff;16];
    opts.lStructSize=std::mem::size_of_val(&opts) as u32;opts.hwndOwner=hwnd;opts.rgbResult=color(initial);opts.lpCustColors=custom.as_mut_ptr();opts.Flags=CC_RGBINIT|CC_FULLOPEN;
    if ChooseColorW(&mut opts)==0 {default.into()}else{format!("#{:06X}",opts.rgbResult.swap_bytes()>>8)}
}}
pub fn confirm(hwnd:HWND,text:&str)->bool{unsafe{MessageBoxW(hwnd,wide(text).as_ptr(),wide("HD2 中文输入").as_ptr(),MB_OKCANCEL|MB_ICONQUESTION)==IDOK}}
pub fn font(size:i32,name:&str)->HFONT{unsafe{CreateFontW(-px(size),0,0,0,400,0,0,0,1,0,0,5,0,wide(name).as_ptr())}}
pub fn make(parent:HWND,kind:&str,title:&str,style:u32,ex:u32,(x,y,w,h):Area,id:usize)->HWND{unsafe{
    CreateWindowExW(ex,wide(kind).as_ptr(),wide(title).as_ptr(),style,x,y,w,h,parent,id as _,windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),null())
}}
pub fn register()->Result<(),String>{
    // 窗口类的生命周期属于进程，同一进程可以依次运行多个独立的消息循环。
    static CLASS:std::sync::OnceLock<Result<(),String>>=std::sync::OnceLock::new();
    CLASS.get_or_init(||unsafe{
        let class=wide("HD2Rust");let mut wc:WNDCLASSW=std::mem::zeroed();wc.hInstance=windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());wc.hCursor=LoadCursorW(null_mut(),IDC_ARROW);wc.lpszClassName=class.as_ptr();wc.lpfnWndProc=Some(proc);
        if RegisterClassW(&wc)==0{return Err("无法创建窗口类".into())}Ok(())
    }).clone()
}
// 窗口回调可能同步重入。只处理绘制并投递事件，状态始终由外层消息循环独占。
unsafe extern "system" fn proc(hwnd:HWND,m:u32,w:usize,l:isize)->isize{
    match m{
        WM_PAINT=>{let mut p=std::mem::zeroed();let dc=BeginPaint(hwnd,&mut p);let r=p.rcPaint;
            let data=GetWindowLongPtrW(hwnd,GWLP_USERDATA);
            if GetWindowLongW(hwnd,GWL_EXSTYLE) as u32 &WS_EX_LAYERED !=0 && data!=0{
                BitBlt(dc,r.left,r.top,r.right-r.left,r.bottom-r.top,data as HDC,r.left,r.top,SRCCOPY);
            }else if data!=0 {fill(dc,(r.left,r.top,r.right-r.left,r.bottom-r.top),data as u32 & 0xffffff)}
            else{FillRect(dc,&r,GetSysColorBrush(COLOR_BTNFACE));}
            EndPaint(hwnd,&p);},
        WM_ERASEBKGND=>return 1,
        WM_COMMAND=>post(hwnd,ACTION,w,l),
        WM_VSCROLL=>post(hwnd,SCROLL,w,l),
        WM_CLOSE|WM_LBUTTONUP=>post(hwnd,CLOSE,m as _,0),
        WM_ACTIVATE if w&0xffff==0=>post(hwnd,BLUR,0,l),
        WM_WTSSESSION_CHANGE if matches!(w as u32,WTS_SESSION_LOCK|WTS_SESSION_UNLOCK)=>post(hwnd,RESET,0,0),
        _=>return DefWindowProcW(hwnd,m,w,l)
    }0
}
pub fn fill(dc:HDC,(x,y,w,h):Area,c:u32){unsafe{SetDCBrushColor(dc,c);FillRect(dc,&RECT{left:x,top:y,right:x+w,bottom:y+h},GetStockObject(DC_BRUSH));}}
pub fn line(dc:HDC,start:(i32,i32),end:(i32,i32),width:i32,c:u32){unsafe{let pen=CreatePen(PS_SOLID,width,c);let old=SelectObject(dc,pen);MoveToEx(dc,start.0,start.1,null_mut());LineTo(dc,end.0,end.1);SelectObject(dc,old);DeleteObject(pen);}}

// 每个浮层保留一张同尺寸位图，鼠标移动只更新内容，不重建窗口。
#[derive(Default)]
pub struct Layer{pub hwnd:HWND,dc:HDC,bmp:HBITMAP,old:HGDIOBJ,size:(i32,i32)}
impl Layer{
    pub fn draw(&mut self,(x,y,w,h):Area,alpha:u8,click:bool,paint:impl FnOnce(HDC)){unsafe{
        if w<=0||h<=0{return}
        if self.hwnd.is_null(){
            self.hwnd=make(null_mut(),"HD2Rust","",WS_POPUP,WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE|if click{0}else{WS_EX_TRANSPARENT},(x,y,w,h),0);
        }
        // 战备圆环与射击条复用同一个窗口，切换时同步透明度。
        if self.hwnd.is_null(){return}
        if self.size!=(w,h){SetLayeredWindowAttributes(self.hwnd,COLOR_KEY,alpha,LWA_ALPHA|LWA_COLORKEY);}
        if self.size!=(w,h){
            let screen=GetDC(null_mut());if self.dc.is_null(){self.dc=CreateCompatibleDC(screen);}
            let bmp=CreateCompatibleBitmap(screen,w,h);ReleaseDC(null_mut(),screen);if bmp.is_null(){return}
            let old=SelectObject(self.dc,bmp);if self.old.is_null(){self.old=old}else{DeleteObject(old);}
            self.bmp=bmp;self.size=(w,h);SetWindowLongPtrW(self.hwnd,GWLP_USERDATA,self.dc as isize);
        }
        fill(self.dc,(0,0,w,h),COLOR_KEY);let saved=SaveDC(self.dc);paint(self.dc);RestoreDC(self.dc,saved);
        SetWindowPos(self.hwnd,HWND_TOPMOST,x,y,w,h,SWP_NOACTIVATE|SWP_SHOWWINDOW);
        InvalidateRect(self.hwnd,null(),0);UpdateWindow(self.hwnd);
    }}
    pub fn hide(&self){if !self.hwnd.is_null(){show(self.hwnd,false)}}
    pub fn borders(&mut self,area:Area,rects:&[Area],c:u32){self.draw(area,185,false,|dc|{for &(x,y,w,h) in rects{for r in [(x,y,w,2),(x,y,2,h),(x+w-2,y,2,h),(x,y+h-2,w,2)]{fill(dc,r,c)}}})}
}
impl Drop for Layer{fn drop(&mut self){unsafe{if !self.hwnd.is_null(){DestroyWindow(self.hwnd);}if !self.dc.is_null(){SelectObject(self.dc,self.old);DeleteObject(self.bmp);DeleteDC(self.dc);}}}}

pub fn wide(value: &str) -> Vec<u16> { OsStr::new(value).encode_wide().chain(once(0)).collect() }

pub fn message_box(title: &str, text: &str) {
    let title = wide(title);
    let text = wide(text);
    unsafe { MessageBoxW(0 as HWND, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR); }
}

pub fn read_window_text(hwnd: HWND) -> String {
    unsafe {
        let len = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; len as usize + 1];
        let count = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..count as usize])
    }
}

pub fn set_window_text(hwnd: HWND, value: &str) {
    let value = wide(value);
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW(hwnd, value.as_ptr()); }
}
