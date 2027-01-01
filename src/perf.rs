use crate::{app::App, hooks, win::*,ocr};
use std::{time::{Duration,Instant},thread};
use windows_sys::Win32::{Foundation::*,Graphics::Dwm::DwmFlush,System::{SystemInformation::GetSystemTimePreciseAsFileTime,Threading::*},UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};

// Bench 模式独有的同步合成栅栏。正式路径不等待 DWM，不改配置、不触发 Steam 或游戏输入。
pub struct Bench{
    left:usize,load:bool,start:Option<Instant>,active:bool,waiting:bool,
    frames:Vec<f64>,failures:usize,recognized:usize,initial_focus:bool,
}
fn ms(t:Duration)->f64{t.as_secs_f64()*1000.}
fn age()->f64{unsafe{
    let (mut start,mut end,mut kernel,mut user)=std::mem::zeroed();GetProcessTimes(GetCurrentProcess(),&mut start,&mut end,&mut kernel,&mut user);
    GetSystemTimePreciseAsFileTime(&mut end);let value=|t:FILETIME|(t.dwHighDateTime as u64)<<32|t.dwLowDateTime as u64;
    value(end).saturating_sub(value(start)) as f64/10000.
}}
fn visible(root:HWND,edit:HWND)->(bool,bool,bool){unsafe{
    let flush=DwmFlush()==0;
    use windows_sys::Win32::Graphics::Gdi::{GetSysColor,COLOR_WINDOW};
    let r=rect(edit);let bg=GetSysColor(COLOR_WINDOW).to_le_bytes();
    let pixel=ocr::capture((r.right-6,r.bottom-6,1,1)).is_ok_and(|img|img[(0,0)].0==bg[..3]);
    (flush,IsWindowVisible(edit)!=0 && pixel,GetFocus()==edit && GetForegroundWindow()==root)
}}
impl Bench{
    pub fn from_args()->Option<Self>{if cfg!(test){return None}let mut args=std::env::args().skip(1);let mode=args.next()?;
        if !matches!(mode.as_str(),"--bench-ui"|"--bench-load"){return None}
        Some(Self{left:args.next().and_then(|x|x.parse::<usize>().ok()).unwrap_or(20).clamp(1,250),load:mode=="--bench-load",start:None,active:false,waiting:false,frames:vec![],failures:0,recognized:0,initial_focus:false})
    }
    pub fn start(&mut self,root:HWND,edit:HWND,t:Instant,stages:[Duration;3]){unsafe{
        let paint=age();let main=ms(t.elapsed());let ready=visible(root,edit);let frame=age();
        self.initial_focus=ready.2;
        self.failures+=usize::from(!ready.0 || !ready.1);
        println!("START loader={:.3} config={:.3} window={:.3} hooks={:.3} show={:.3} paint={paint:.3} frame={frame:.3} ready={ready:?} screen={:?} scale={}",paint-main,ms(stages[0]),ms(stages[1]),ms(stages[2]),main-ms(stages.into_iter().sum()),screen(),scale());
        // 在消息循环开始后复核初次激活，避免将切换中的窗口计为合格或失败。
        SetTimer(root,54,25,None);
    }}
    pub fn tick(a:&mut App,w:usize){unsafe{
        let b=a.bench.as_mut().unwrap();
        match w{
            54=>{
                if !b.initial_focus{
                    b.initial_focus=GetFocus()==a.edit && GetForegroundWindow()==a.root;
                    b.failures+=usize::from(!b.initial_focus);
                    println!("START focus_after_dispatch={}",b.initial_focus);
                }
                SetTimer(a.root,50,1,None);
            },
            50=>{
                if b.load && !b.active{
                    b.active=true;b.waiting=true;SetTimer(a.root,53,30000,None);
                    let (api,engine,ui)=(a.api.clone(),a.engine.clone(),a.ui.clone());
                    thread::spawn(move||{
                        let mut recognized=0;
                        let mut run=||->Result<(),String>{
                            let image=ocr::synthetic_image();
                            let t=Instant::now();engine.warmup()?;println!("OCR_INIT {:?}",t.elapsed());
                            for _ in 0..6{
                                let t=Instant::now();let lines=engine.recognize_image(&image,||true)?;
                                let (_,texts)=ocr::clean(&lines);
                                if !texts.iter().any(|s|s.eq_ignore_ascii_case("Hunter")){return Err("合成图正文不符".into())}
                                // 只验证没有密钥时的原文回退。基准不读取用户设置或访问外网。
                                let (out,error)=api.translate(&Default::default(),&texts,"en","zh");
                                if error.is_none() || out!=texts{return Err("离线回退失败".into())}
                                recognized+=1;println!("OCR {recognized} {:?}",t.elapsed());
                            }
                            Ok(())
                        };
                        let result=run();
                        ui.send(move|a|{
                            let b=a.bench.as_mut().unwrap();b.waiting=false;b.recognized=recognized;
                            if let Err(e)=result{println!("LOAD failed: {e}");b.failures+=1;}
                            KillTimer(a.root,53);
                        });
                    });
                }
                if b.left==0{
                    if b.waiting{SetTimer(a.root,50,30,None);return}
                    set_window_text(a.edit,"终端 中文🙂");let utf16=read_window_text(a.edit)=="终端 中文🙂";
                    b.failures+=usize::from(!utf16);
                    b.frames.sort_by(f64::total_cmp);
                    let percentile=|p:usize|b.frames.get((b.frames.len()*p).div_ceil(100).saturating_sub(1)).copied().unwrap_or(0.);
                    println!("RESULT ui={} failures={} ocr={} utf16={utf16} frame_ms_p50={:.3} frame_ms_p95={:.3}",b.frames.len(),b.failures,b.recognized,percentile(50),percentile(95));
                    PostQuitMessage(i32::from(b.failures!=0));return
                }
                b.left-=1;a.hide();SetTimer(a.root,51,if a.bench.as_ref().unwrap().load{60}else{25},None);
            },
            51=>{
                let e=|flags|INPUT{r#type:INPUT_KEYBOARD,Anonymous:INPUT_0{ki:KEYBDINPUT{wVk:VK_F24,wScan:0,dwFlags:flags,time:0,dwExtraInfo:hooks::BENCH_KEY}}};
                b.start=Some(Instant::now());SetTimer(a.root,52,1500,None);SendInput(2,[e(0),e(KEYEVENTF_KEYUP)].as_ptr(),std::mem::size_of::<INPUT>() as _);
            },
            52|53=>{println!("timeout timer={w} ui={} failures={} ocr={}",b.frames.len(),b.failures+1,b.recognized);PostQuitMessage(1);},_=>()
        }
    }}
    pub fn painted(a:&mut App){unsafe{
        KillTimer(a.root,52);let Some(t)=a.bench.as_mut().unwrap().start.take() else{return};
        let paint=ms(t.elapsed());let hook=ms(hooks::START.get().unwrap_or(t).saturating_duration_since(t));let ready=visible(a.root,a.edit);let frame=ms(t.elapsed());
        let b=a.bench.as_mut().unwrap();if ready==(true,true,true){b.frames.push(frame)}else{b.failures+=1}
        println!("HOT hook={hook:.3} paint={paint:.3} frame={frame:.3} ready={ready:?}");SetTimer(a.root,50,25,None);
    }}
}
