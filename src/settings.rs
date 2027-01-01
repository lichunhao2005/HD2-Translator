use crate::{config::{self,Config},input,ocr,win::*};
use std::{collections::HashMap,ptr::null_mut,time::{Instant,Duration}};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,UI::{Controls::{SetScrollInfo,EM_SETCUEBANNER},Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

mod tips;

const SAVE:usize=100;const RESET_MAIN:usize=101;const CANCEL:usize=102;const QUIT:usize=103;const PICK:usize=104;const PRESETS:usize=105;const RESET_TEXT:usize=106;
const PREVIEW:usize=31;const TITLE:usize=32;
const GROUPS:[(&str,[&str;4]);4]=[
    ("输入框　宽 / 高 / 右 / 下",["input_width","input_height","input_right_margin","input_bottom_margin"]),
    ("对话截图 %　左 / 上 / 宽 / 高",["screenshot_left","screenshot_top","screenshot_width","screenshot_height"]),
    ("战备截图 %　左 / 上 / 宽 / 高",["equipment_left","equipment_top","equipment_width","equipment_height"]),
    ("核弹　底 / 初 / 顶 ms / 左移 px",["shooting_bottom_wait_time","shooting_wait_time","shooting_top_wait_time","shooting_mouse_move_distance"]),
];
// 前四个是可录组合键的热键（输入框 / 对话翻译 / 战备圆环 / 手动截图），后三个是单键（飞扑 / 近战 / 战备列表）。
const KEYS:[&str;7]=["input_hotkey","dialogue_translate_hotkey","summon_hotkey","summon_capture_hotkey","pounce_hotkey","melee_attack_hotkey","equipment_hotkey"];
const SINGLE_KEYS:[&str;3]=["pounce_hotkey","melee_attack_hotkey","equipment_hotkey"];
const CHOICES:[(&str,&str,&[(&str,&str)]);5]=[
    ("首选本地识别引擎","text_recognize_module",&[("RapidOCR（失败时用 Windows OCR）","rapid_ocr"),("Windows OCR（失败时用 RapidOCR）","windows_ocr")]),
    ("输入框适用范围","window_type_limit",&[("无限制","window_type_unlimited"),("仅全屏","window_type_full_screen"),("自定义标题","window_type_customize")]),
    ("字符输入方式","input_method",&[("逐字输入（keyboard）","keyboard"),("兼容模式（pynput）","pynput")]),
    ("打开战备列表","equipment_key_type",&[("按住","hold_down_key"),("按下切换","press_down_key")]),
    ("召唤方向键","summon_equipment_key_type",&[("方向键（游戏内需改键）","direction_keys"),("WASD","wasd_keys")]),
];
const CHECKS:[(&str,&str);6]=[("输入前回车","input_before_enter"),("输入后回车","input_after_enter"),("管理员启动（下次生效）","admin_start"),("右键显示准星","show_crosshair"),("热键战备识别","summon_identify_state"),("X2 核弹射击","nuclear_bomb_shooting_state")];
const ROW:i32=36;const X:i32=222;const WIDTH:i32=548;

#[derive(Default)]
struct Recorder {
    pressed:Vec<u16>,
    best:usize,
}

impl Recorder {
    fn press(&mut self,key:u16,combo:bool)->Option<String>{
        if self.pressed.contains(&key){return None;}
        self.pressed.push(key);
        let mut names=Vec::new();
        let mut main=None;
        for &vk in &self.pressed {
            let name=input::key_name(vk)?;
            if combo && matches!(name.as_str(),"ctrl"|"shift"|"alt"|"win") {
                if !names.contains(&name){names.push(name);}
            }else if main.replace(name).is_some(){return None;}
        }
        names.push(main?);
        let count=names.len();
        if count<=self.best{return None;}
        self.best=count;
        // 方案一新增：Shift + -（物理键）显示并保存为下划线 `_`，与 input::hotkey("_") 对应。
        if names.len()==2 && names[0]=="shift" && names[1]=="-" {names.clear();names.push("_".into());}
        Some(names.join(" + "))
    }

    fn release(&mut self,key:u16)->bool {
        self.pressed.retain(|&k|k!=key);
        self.pressed.is_empty()
    }
}
// 输入框、对话翻译、战备圆环和手动截图（方案一）四个热键必须是有效且互不相同的组合。
// 战备圆环、手动截图若是无修饰键的单键，不能与打开战备列表的按键相同：按住列表键时既会触发它们，
// 圆环线程又要求列表键未按下，两者必然冲突。
fn validate_hotkeys(c:&Config)->Result<(),String>{
    let (Some(a),Some(b),Some(r),Some(g))=(input::hotkey(&c.input_hotkey),input::hotkey(&c.dialogue_translate_hotkey),input::hotkey(&c.summon_hotkey),input::hotkey(&c.summon_capture_hotkey)) else{return Err("请录制有效的快捷键".into())};
    if a==b||a==r||a==g||b==r||b==g||r==g{return Err("输入框、对话翻译、战备圆环和手动截图请录制不同的快捷键".into())}
    if r.0==0 && Some(r.1)==input::vk(&c.equipment_hotkey){return Err("战备圆环快捷键不能与打开战备列表的按键相同".into())}
    if g.0==0 && Some(g.1)==input::vk(&c.equipment_hotkey){return Err("手动截图快捷键不能与打开战备列表的按键相同".into())}
    Ok(())
}
pub struct Form{
    root:HWND,panel:HWND,font:HFONT,fields:HashMap<String,HWND>,positions:Vec<(HWND,i32)>,row:i32,offset:i32,view:i32,preset_y:i32,
    preview:Layer,hover:HWND,pick:Option<Instant>,record:Option<(HWND,Recorder)>,tips:tips::Tips,
    pub closed:bool,pub saved:bool,pub c:Config,pub texts:Vec<(String,String)>,
}
impl Form{
    pub fn new(c:&Config,texts:&[(String,String)])->Self{unsafe{
        let (sw,sh)=screen();let view=px(615).min(sh-px(150)).max(px(140));let mut r=RECT{left:0,top:0,right:px(WIDTH)+GetSystemMetrics(SM_CXVSCROLL),bottom:view+px(56)};
        let style=WS_CAPTION|WS_SYSMENU|WS_CLIPCHILDREN;AdjustWindowRectEx(&mut r,style,0,WS_EX_TOPMOST);
        let (w,h)=(r.right-r.left,r.bottom-r.top);
        let root=make(null_mut(),"HD2Rust","HD2 中文输入  ·  设置",style,WS_EX_TOPMOST,((sw-w)/2,(sh-h)/2,w,h),0);
        let panel=make(root,"HD2Rust","",WS_CHILD|WS_VISIBLE|WS_VSCROLL|WS_CLIPCHILDREN,WS_EX_CONTROLPARENT,(0,0,px(WIDTH)+GetSystemMetrics(SM_CXVSCROLL),view),1);
        let mut f=Self{root,panel,font:font(15,"Microsoft YaHei UI"),fields:HashMap::new(),positions:vec![],row:12,offset:0,view,preset_y:0,preview:Layer::default(),hover:null_mut(),pick:None,record:None,closed:false,saved:false,c:c.clone(),texts:texts.to_vec(),tips:tips::Tips::default()};
        for (id,label,x) in [(QUIT,"退出程序",14),(RESET_MAIN,"重置设置",225),(CANCEL,"取消",334),(SAVE,"保存",443)]{
            let h=make(root,"BUTTON",label,WS_CHILD|WS_VISIBLE|WS_TABSTOP|u32::from(id==SAVE),0,(px(x),view+px(10),px(95),px(34)),id);SendMessageW(h,WM_SETFONT,f.font as _,0);
        }
        f.build();f.tips=tips::Tips::install(root,panel,&f.fields);f.populate();f.populate_texts();f.scroll(0);show(root,true);SetForegroundWindow(root);SetFocus(f.fields["secret_id"]);f
    }}
    fn control(&mut self,kind:&str,title:&str,key:&str,x:i32,w:i32,style:i32,id:usize)->HWND{
        let label=kind=="STATIC";let y=px(self.row+if label{3}else{0});let height=if kind=="COMBOBOX"{200}else{28};
        let h=make(self.panel,kind,title,WS_CHILD|WS_VISIBLE|style as u32|if label{0}else{WS_TABSTOP},if kind=="EDIT"{WS_EX_CLIENTEDGE}else{0},(px(x),y,px(w),px(height)),id);
        unsafe{SendMessageW(h,WM_SETFONT,self.font as _,0);}self.positions.push((h,y));if !key.is_empty(){self.fields.insert(key.into(),h);}h
    }
    fn label(&mut self,s:&str){self.control("STATIC",s,"",14,X-17,0,0);}
    fn next(&mut self){self.row+=ROW;}
    fn field(&mut self,label:&str,name:&str){self.label(label);
        let h=self.control("EDIT","",name,X,310,ES_AUTOHSCROLL|if name=="secret_key"||KEYS.contains(&name){ES_READONLY}else{0},0);
        let tip=match name{"secret_id"=>"https://api.deepseek.com",_=>""};
        if !tip.is_empty(){unsafe{SendMessageW(h,EM_SETCUEBANNER,1,wide(tip).as_ptr() as _);}}self.next();
    }
    fn build(&mut self){
        self.control("STATIC","翻译　·　DeepSeek 官方 HTTPS 接口","",14,405,0,0);
        self.control("BUTTON","预设短语 ↓","",424,108,0,PRESETS);self.next();
        for (label,key) in [("翻译接口地址","secret_id"),("API 密钥（环境变量）","secret_key"),("输入框快捷键　点击录制",KEYS[0]),("对话翻译快捷键",KEYS[1]),("战备圆环快捷键　点击录制",KEYS[2]),("手动截图快捷键　点击录制",KEYS[3]),("逐字输入间隔（ms）","input_interval_time"),("输入前等待（ms）","wait_time_before_input"),("联动 Steam ID（负数关闭）","steam_game_id"),("准星大小（px）","crosshair_size"),("战备圆环大小（px）","equipment_window_size"),("翻译窗口上移（px）","dialogue_lift_height")]{self.field(label,key)}
        for (label,keys) in GROUPS{self.label(label);for (i,key) in keys.iter().enumerate(){self.control("EDIT","",key,X+79*i as i32,73,ES_AUTOHSCROLL,0);}self.next()}
        self.label("按键　飞扑 / 近战 / 战备");for i in 0..3{self.control("EDIT","",SINGLE_KEYS[i],X+106*i as i32,98,ES_READONLY,0);}self.next();
        for row in CHECKS.chunks(3){for (i,(label,k)) in row.iter().enumerate(){self.control("BUTTON",label,k,14+i as i32*170,178,BS_AUTOCHECKBOX,0);}self.next()}
        for (label,key,options) in CHOICES{self.label(label);let h=self.control("COMBOBOX","",key,X,310,CBS_DROPDOWNLIST,0);for (s,_) in options{unsafe{SendMessageW(h,CB_ADDSTRING,0,wide(s).as_ptr() as _);}}self.next();
            if key=="window_type_limit"{self.control("BUTTON","抓取窗口标题（5 秒）","",14,194,0,PICK);self.control("EDIT","","customize_program_title",X,310,ES_AUTOHSCROLL,0);self.next()}
        }
        self.label("文字颜色 / 边框颜色");self.control("BUTTON","","text_color",X,150,0,110);self.control("BUTTON","","border_color",X+160,150,0,111);self.next();
        self.preset_y=px(self.row);self.label("预设短语　·　Ctrl + 数字");self.control("BUTTON","重置预设","",410,122,0,RESET_TEXT);self.next();
        for i in 1..=9{self.control("STATIC",&format!("Ctrl + {i}"),"",14,82,0,0);self.control("BUTTON","",&format!("color-{i}"),96,112,0,120+i);self.control("EDIT","",&format!("text-{i}"),X,310,ES_AUTOHSCROLL,0);self.next();}
    }
    fn populate(&self){unsafe{
        for (key,val) in self.c.values(){let Some(&h)=self.fields.get(key) else{continue};
            // 密钥不显示在设置窗口: 只显示环境变量是否已配置
            if key=="secret_key"{set_window_text(h,if config::api_key_from_env().is_some(){"已设置：DEEPSEEK_API_KEY"}else{"未设置：DEEPSEEK_API_KEY"});continue}
            if CHECKS.iter().any(|(_,k)|*k==key){SendMessageW(h,BM_SETCHECK,usize::from(val=="True"),0);}
            else if let Some((_,_,opts))=CHOICES.iter().find(|(_,k,_)|*k==key){SendMessageW(h,CB_SETCURSEL,opts.iter().position(|(_,v)|val==*v).unwrap_or(0),0);}
            else{set_window_text(h,if key=="text_color" && val.is_empty(){"无"}else{&val})}
        }
    }}
    fn populate_texts(&self){for (i,(c,t)) in self.texts.iter().enumerate(){set_window_text(self.fields[&format!("color-{}",i+1)],if c.is_empty(){"无"}else{c});set_window_text(self.fields[&format!("text-{}",i+1)],t)}}
    fn values(&self)->HashMap<String,String>{unsafe{
        self.fields.iter().map(|(k,&h)|{let v=if CHECKS.iter().any(|(_,key)|k==key){(SendMessageW(h,BM_GETCHECK,0,0)==1).to_string()}
            else if let Some((_,_,opts))=CHOICES.iter().find(|(_,key,_)|k==key){opts[SendMessageW(h,CB_GETCURSEL,0,0).max(0) as usize].1.to_string()}
            else{let s=read_window_text(h);if s=="无" && (k=="text_color"||k.starts_with("color-")){String::new()}else{s.trim().into()}};(k.clone(),v)}).collect()
    }}
    fn save_to(&mut self,path:&std::path::Path)->Result<(),String>{let m=self.values();let mut c=self.c.clone();config::apply_values(&mut c,&m)?;
        // 密钥栏只是提示文字: 忽略界面值, 始终使用环境变量 DEEPSEEK_API_KEY
        c.secret_key=config::api_key_from_env().unwrap_or_default();c.validate()?;c.validate_regions()?;
        for equipment in [false,true]{let (_,_,w,h)=ocr::region(&c,equipment);if w<1||h<1{return Err("截图尺寸不足一个像素，请扩大截图范围".into())}}
        if let Err(e)=crate::translation::validate_endpoint(&c){crate::log::error("翻译",&format!("接口地址校验失败，错误类别：{}",crate::log::error_category(&e)));return Err(e)}
        validate_hotkeys(&c)?;
        if SINGLE_KEYS.iter().any(|k|input::vk(&m[*k]).is_none()){return Err("飞扑、近战和战备请各录制一个按键".into())}
        if c.window_type_limit=="window_type_customize" && c.customize_program_title.is_empty(){return Err("请填写目标窗口标题中的关键词".into())}
        let texts:Vec<_>=(1..=9).map(|i|(m[&format!("color-{i}")].clone(),m[&format!("text-{i}")].clone())).collect();
        if config::save_if_changed(path,&c,&texts)? {
            (self.c,self.texts)=config::load(path)?;
            self.saved=true;
        }else if self.c!=c || self.texts!=texts {
            self.c=c;self.texts=texts;self.saved=true;
        }
        self.closed=true;Ok(())
    }
    fn scroll(&mut self,to:i32){unsafe{
        let total=px(self.row+8);self.offset=to.clamp(0,(total-self.view).max(0));let mut info:SCROLLINFO=std::mem::zeroed();info.cbSize=std::mem::size_of_val(&info) as _;info.fMask=SIF_RANGE|SIF_PAGE|SIF_POS;info.nMax=total-1;info.nPage=self.view as _;info.nPos=self.offset;SetScrollInfo(self.panel,SB_VERT,&info,1);
        let mut batch=BeginDeferWindowPos(self.positions.len() as _);let origin=rect(self.panel).left;
        for &(h,y) in &self.positions{batch=DeferWindowPos(batch,h,null_mut(),rect(h).left-origin,y-self.offset,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE)}EndDeferWindowPos(batch);
    }}
    fn preview(&mut self,h:HWND){unsafe{
        let lift="dialogue_lift_height";
        let dialogue=h==self.fields[lift];
        let group=if dialogue{0}else if let Some(i)=GROUPS[..3].iter().position(|(_,keys)|keys.iter().any(|k|self.fields[*k]==h)){i}else{return};
        let mut c=self.c.clone();
        let mut values:HashMap<_,_>=GROUPS[group].1.map(|k|(k.to_owned(),read_window_text(self.fields[k]))).into_iter().collect();
        if dialogue { values.insert(lift.into(),read_window_text(h)); }
        c.border_color=read_window_text(self.fields["border_color"]);
        if config::apply_values(&mut c,&values).is_err()||c.validate().is_err()||(group!=0 && c.validate_regions().is_err()){self.preview.hide();return}
        let area=if dialogue{
            let (x,y,w,h)=input_area(&c);
            dialogue_area((x,y,w.max(px(50)),h),px(c.dialogue_lift_height),px(100),screen())
        }else if group==0{input_area(&c)}else{ocr::region(&c,group==2)};
        self.preview.borders(area,&[(0,0,area.2,area.3)],color(&c.border_color));SetTimer(self.root,PREVIEW,1200,None);
    }}
    fn reset_fields(&mut self,id:usize){
        if id==RESET_MAIN{self.c=Config::default();self.populate()}
        else{self.texts=config::default_texts();self.populate_texts()}
    }
    fn action(&mut self,id:usize)->Result<(),String>{unsafe{match id{
        SAVE=>self.save_to(&config::config_path())?,CANCEL=>self.closed=true,QUIT=>{crate::log::info("设置","用户从设置页退出程序");PostQuitMessage(0)},
        PRESETS=>self.scroll(self.preset_y),
        RESET_MAIN|RESET_TEXT=>{
            let scope=if id==RESET_MAIN{"主设置（保留预设短语）"}else{"预设短语和颜色（保留主设置）"};
            if confirm(self.root,&format!("确认重置{scope}？会先备份当前配置，点击保存后生效。")){
                config::backup(&config::config_path())?;
                self.reset_fields(id);
            }
        },
        PICK=>{self.pick=Some(Instant::now());SetTimer(self.root,TITLE,500,None);set_window_text(self.root,"请在 5 秒内切换到目标窗口…");},
        110|111|121..=129=>{let k=match id{110=>"text_color".into(),111=>"border_color".into(),_=>format!("color-{}",id-120)};
            let h=self.fields[&k];let result=choose(self.root,&read_window_text(h),if id==111{"#f80"}else{"无"});set_window_text(h,&result);},_=>()
    }Ok(())}}
    pub fn event(&mut self,msg:&MSG)->bool{unsafe{
        let (h,m,w,l)=(msg.hwnd,msg.message,msg.wParam,msg.lParam);
        if h!=self.root && IsChild(self.root,h)==0{return false}
        match m{
            CLOSE if h==self.root && w==WM_CLOSE as usize=>self.closed=true,
            ACTION if w>>16==EN_CHANGE as usize && GetFocus()==l as HWND=>self.preview(l as _),
            ACTION if w>>16==0=>if let Err(e)=self.action(w&65535){message_box("设置",&e)},
            WM_MOUSEWHEEL=>self.scroll(self.offset-((w>>16) as i16 as i32).signum()*px(ROW*2)),
            SCROLL=>self.scroll(match (w&65535) as i32{SB_LINEUP=>self.offset-px(ROW),SB_LINEDOWN=>self.offset+px(ROW),SB_PAGEUP=>self.offset-self.view,SB_PAGEDOWN=>self.offset+self.view,SB_THUMBTRACK|SB_THUMBPOSITION=>(w>>16) as i32,_=>self.offset}),
            WM_MOUSEMOVE if h!=self.hover=>{self.hover=h;self.preview(h);return false},
            WM_LBUTTONDOWN=>{self.record=KEYS.iter().any(|k|self.fields[*k]==h).then_some((h,Recorder::default()));if self.record.is_some(){SetFocus(h);SendMessageW(h,windows_sys::Win32::UI::Controls::EM_SETSEL,0,-1);return true}return false},
            WM_KEYDOWN|WM_SYSKEYDOWN|WM_KEYUP|WM_SYSKEYUP if self.record.is_some()=>{
                let (field,recorder)=self.record.as_mut().unwrap();
                if *field!=h || GetFocus()!=h{self.record=None;return false}
                if matches!(m,WM_KEYUP|WM_SYSKEYUP){
                    if recorder.release(w as u16){self.record=None;}
                }else{
                    let combo=[KEYS[0],KEYS[1],KEYS[2],KEYS[3]].iter().any(|k|h==self.fields[*k]);
                    if let Some(label)=recorder.press(w as u16,combo){set_window_text(h,&label);}
                }
            },
            WM_KEYDOWN if w==VK_ESCAPE as usize=>self.closed=true,
            WM_KEYDOWN if w==VK_TAB as usize=>{let next=GetNextDlgTabItem(self.root,h,input::down(VK_SHIFT) as _);SetFocus(next);if let Some((_,y))=self.positions.iter().find(|(h,_)|*h==next){if *y<self.offset||*y+px(ROW)>self.offset+self.view{self.scroll(*y-px(ROW))}}},
            WM_TIMER if h==self.root && w==PREVIEW=>{KillTimer(h,w);self.preview.hide()},
            WM_TIMER if h==self.root && w==TITLE=>{let fg=GetForegroundWindow();let title=read_window_text(fg);let ok=fg!=self.root && !title.is_empty() && !["文件资源管理器","Program Manager","HD2 中文输入"].iter().any(|t|title.contains(t));
                if ok || self.pick.is_none_or(|t|t.elapsed()>=Duration::from_secs(5)){
                    KillTimer(h,w);set_window_text(h,"HD2 中文输入  ·  设置");if ok{let field=self.fields["customize_program_title"];set_window_text(field,&title);SendMessageW(self.fields["window_type_limit"],CB_SETCURSEL,2,0);SetForegroundWindow(h);SetFocus(field);}
                }},
            _=>return false,
        }true
    }}
}
impl Drop for Form{fn drop(&mut self){unsafe{DestroyWindow(self.root);DeleteObject(self.font);}}}

#[cfg(test)]
impl Form {
    pub fn desktop_checks(&mut self,target:HWND) { unsafe {
        use windows_sys::Win32::UI::Controls::TTM_GETTOOLCOUNT;
        assert_ne!(IsWindowVisible(self.root),0);
        assert_eq!(self.fields.len(),63);
        assert!(!self.tips.hwnd.is_null(),"未创建工具提示窗口");
        assert_eq!(SendMessageW(self.tips.hwnd,TTM_GETTOOLCOUNT,0,0),63);
        set_window_text(target,"测试标题 123");self.action(PICK).unwrap();assert!(input::activate(target as _));
        let mut msg:MSG=std::mem::zeroed();msg.hwnd=self.root;msg.message=WM_TIMER;msg.wParam=TITLE;
        assert!(self.event(&msg));assert_eq!(read_window_text(self.fields["customize_program_title"]),"测试标题 123");
        assert_eq!(self.values()["window_type_limit"],"window_type_customize");set_window_text(target,"");
        let field=self.fields["input_hotkey"];
        for (message,w) in [(WM_LBUTTONDOWN,0),(WM_KEYDOWN,VK_CONTROL),(WM_KEYDOWN,VK_F9),
                            (WM_KEYUP,VK_F9),(WM_KEYUP,VK_CONTROL),(WM_KEYDOWN,VK_TAB)] {
            let mut msg:MSG=std::mem::zeroed();msg.hwnd=field;msg.message=message;msg.wParam=w as _;
            assert!(self.event(&msg));
        }
        assert_eq!(read_window_text(field),"ctrl + f9");assert!(self.record.is_none());
        // 战备圆环快捷键：模拟录制 shift + f10，应允许组合键。
        let ring=self.fields["summon_hotkey"];
        for (message,w) in [(WM_LBUTTONDOWN,0),(WM_KEYDOWN,VK_SHIFT),(WM_KEYDOWN,VK_F10),
                            (WM_KEYUP,VK_F10),(WM_KEYUP,VK_SHIFT)] {
            let mut msg:MSG=std::mem::zeroed();msg.hwnd=ring;msg.message=message;msg.wParam=w as _;
            assert!(self.event(&msg));
        }
        assert_eq!(read_window_text(ring),"shift + f10");assert!(self.record.is_none());
        // 方案一：手动截图快捷键录制 Shift + - 应显示为 "_"。
        let cap=self.fields["summon_capture_hotkey"];set_window_text(cap,"");
        for (message,w) in [(WM_LBUTTONDOWN,0),(WM_KEYDOWN,VK_SHIFT),(WM_KEYDOWN,VK_OEM_MINUS),
                            (WM_KEYUP,VK_OEM_MINUS),(WM_KEYUP,VK_SHIFT)] {
            let mut msg:MSG=std::mem::zeroed();msg.hwnd=cap;msg.message=message;msg.wParam=w as _;
            assert!(self.event(&msg));
        }
        assert_eq!(read_window_text(cap),"_");assert!(self.record.is_none());
        let text=self.fields["text-9"];set_window_text(text,"保留这条短语");
        self.reset_fields(RESET_MAIN);
        assert_eq!(read_window_text(text),"保留这条短语");
        assert_eq!(read_window_text(self.fields["summon_hotkey"]),"\\");
        assert_eq!(read_window_text(self.fields["summon_capture_hotkey"]),"_");
        let width=self.fields["input_width"];set_window_text(width,"345");
        self.reset_fields(RESET_TEXT);
        assert_eq!(read_window_text(width),"345");
        assert_eq!(read_window_text(text),config::default_texts()[8].1);
        self.action(PRESETS).unwrap();assert!(rect(text).bottom<=rect(self.panel).bottom);
        self.scroll(0);
        for key in ["input_width","dialogue_lift_height","screenshot_width","equipment_height"]{
            self.preview(self.fields[key]);assert_ne!(IsWindowVisible(self.preview.hwnd),0);
            let area=rect(self.preview.hwnd);assert!(area.right>area.left && area.bottom>area.top);
            if key=="dialogue_lift_height"{assert_eq!(area.right-area.left,px(345));assert_eq!(area.bottom-area.top,px(100));}
            self.preview.hide();
        }
        let dir=std::env::temp_dir().join(format!("hd2-form-{}",std::process::id()));
        std::fs::create_dir(&dir).unwrap();let path=dir.join("form.ini");
        std::fs::write(&path,"[bad").unwrap();
        assert!(self.save_to(&path).unwrap_err().contains("未保存"));
        assert!(!self.closed && read_window_text(width)=="345");
        std::fs::remove_file(&path).unwrap();
        SendMessageW(self.fields["text_recognize_module"],CB_SETCURSEL,1,0);
        set_window_text(text,"桌面测试 100%");
        self.save_to(&path).unwrap();assert!(self.saved && self.closed);
        let (c,p)=config::load(&path).unwrap();assert_eq!(c.input_width,345);assert_eq!(c.summon_hotkey,"\\");assert_eq!(c.summon_capture_hotkey,"_");
        assert_eq!(c.text_recognize_module,"windows_ocr");assert_eq!(p[8].1,"桌面测试 100%");
        std::fs::remove_dir_all(dir).unwrap();
        println!("settings: 63 tips, key recording, two resets, scroll, four previews, save error/retry OK");
    }}
}

#[test]
fn recording_stops_after_release() {
    let mut record=Recorder::default();
    assert!(record.press(VK_CONTROL,true).is_none());
    assert_eq!(record.press(VK_OEM_2,true).as_deref(),Some("ctrl + /"));
    assert!(record.press(VK_OEM_2,true).is_none());
    assert!(!record.release(VK_OEM_2));
    assert!(record.press(VK_B,true).is_none());
    assert!(!record.release(VK_CONTROL));
    assert!(record.release(VK_B));
    let mut single=Recorder::default();
    assert_eq!(single.press(VK_MENU,false).as_deref(),Some("alt"));
    assert!(single.release(VK_MENU));
}
#[test]
fn hotkeys_must_be_valid_and_distinct(){
    let mut c=Config::default();
    assert!(validate_hotkeys(&c).is_ok());
    c.summon_hotkey="ctrl + \\\\".into();                      // 与对话翻译相同
    assert!(validate_hotkeys(&c).is_err());
    c.summon_hotkey="ctrl".into();                           // 纯修饰键不是有效热键
    assert!(validate_hotkeys(&c).is_err());
    c.summon_hotkey="a+b".into();                            // 两个主键无效
    assert!(validate_hotkeys(&c).is_err());
    c.summon_hotkey="f".into();                              // 任意单键可录（与近战键相同属用户选择）
    assert!(validate_hotkeys(&c).is_ok());
    c.equipment_hotkey="f".into();                           // 与打开战备列表的键相同
    assert!(validate_hotkeys(&c).is_err());
    c.equipment_hotkey="ctrl".into();
    c.summon_hotkey="ctrl + g".into();                       // 组合键只要整体不同即可
    assert!(validate_hotkeys(&c).is_ok());
    c.dialogue_translate_hotkey="ctrl + g".into();
    assert!(validate_hotkeys(&c).is_err());
    assert!(validate_hotkeys(&Config{summon_hotkey:String::new(),..Config::default()}).is_err());
}
#[test]
fn capture_hotkey_is_valid_and_distinct(){
    // 方案一新增：手动截图快捷键（默认 _）必须有效，且与输入框、对话翻译、战备圆环、单键战备列表键都不冲突。
    let mut c=Config::default();
    assert_eq!(input::hotkey(&c.summon_capture_hotkey),Some((MOD_SHIFT,VK_OEM_MINUS)));
    assert!(validate_hotkeys(&c).is_ok());
    c.summon_capture_hotkey="shift + f10".into();
    assert!(validate_hotkeys(&c).is_ok());
    c.summon_hotkey="shift + f10".into();                    // 与战备圆环相同
    assert!(validate_hotkeys(&c).is_err());
    c.summon_hotkey="\\".into();
    c.summon_capture_hotkey="ctrl + /".into();               // 与输入框相同
    assert!(validate_hotkeys(&c).is_err());
    c.summon_capture_hotkey="ctrl + \\".into();              // 与对话翻译相同
    assert!(validate_hotkeys(&c).is_err());
    c.summon_capture_hotkey="ctrl".into();                   // 纯修饰键无效
    assert!(validate_hotkeys(&c).is_err());
    c.summon_capture_hotkey="a+b".into();                    // 两个主键无效
    assert!(validate_hotkeys(&c).is_err());
    c.summon_capture_hotkey="ctrl + -".into();               // 合法组合键
    assert!(validate_hotkeys(&c).is_ok());
    c.equipment_hotkey="f".into();
    c.summon_capture_hotkey="f".into();                      // 单键与打开战备列表键相同
    assert!(validate_hotkeys(&c).is_err());
    c.summon_capture_hotkey="g".into();                      // 单键、与列表键不同
    assert!(validate_hotkeys(&c).is_ok());
    assert!(validate_hotkeys(&Config{summon_capture_hotkey:String::new(),..Config::default()}).is_err());
    assert!(validate_hotkeys(&Config{summon_capture_hotkey:"   ".into(),..Config::default()}).is_err());
}
#[test]
fn recorder_maps_shift_minus_to_underscore(){
    // 方案一新增：录制 Shift + - 显示为 "_"，保存后 input::hotkey 能解析回 (Shift, VK_OEM_MINUS)。
    let mut rec=Recorder::default();
    assert!(rec.press(VK_SHIFT,true).is_none());
    assert_eq!(rec.press(VK_OEM_MINUS,true).as_deref(),Some("_"));
    assert!(rec.press(VK_OEM_MINUS,true).is_none());
    assert!(!rec.release(VK_OEM_MINUS));assert!(rec.release(VK_SHIFT));
    assert_eq!(input::hotkey("_"),Some((MOD_SHIFT,VK_OEM_MINUS)));
    // 不按 Shift 单独按 - 仍显示为 "-"。
    let mut minus=Recorder::default();
    assert_eq!(minus.press(VK_OEM_MINUS,true).as_deref(),Some("-"));
    assert_eq!(input::hotkey("-"),Some((0,VK_OEM_MINUS)));
}
