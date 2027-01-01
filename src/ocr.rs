use crate::{config::Config, log};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use flate2::read::GzDecoder;
use image::RgbImage;
use serde::Deserialize;
use std::sync::{atomic::{AtomicBool,Ordering},mpsc::RecvTimeoutError};
use std::{collections::HashMap,io::{BufReader,BufRead,Read,Write},os::windows::process::CommandExt,path::Path,process::{Child,Command,Stdio},ptr::null_mut,sync::{mpsc::{sync_channel,Receiver,SyncSender},Mutex,OnceLock},time::{Instant,Duration}};
use windows_sys::Win32::{Graphics::Gdi::*,UI::WindowsAndMessaging::GetSystemMetrics};

mod windows_ocr;
mod fallback;
pub use fallback::recognize;

pub type Area=(i32,i32,i32,i32);
pub struct Line {pub text:String,pub rect:Area}
#[derive(Deserialize)]
struct Item {text:String,score:f64,#[serde(rename="box")] points:[[i32;2];4]}
struct Engine {child:Child,requests:SyncSender<String>,output:Receiver<String>}
impl Drop for Engine {fn drop(&mut self){let _=self.child.kill();let _=self.child.wait();}}

// 预热与识别都可能在等待子进程输出。退出时不能依赖分离线程自动执行 Drop。
fn read_reply(output:&Receiver<String>,deadline:Instant,closed:&AtomicBool,error:&str)->Result<String,String>{
    loop {
        if closed.load(Ordering::Acquire){return Err("OCR 已关闭".into())}
        let left=deadline.saturating_duration_since(Instant::now());
        if left.is_zero(){return Err(error.into())}
        match output.recv_timeout(left.min(Duration::from_millis(25))){
            Ok(line)=>return Ok(line),
            Err(RecvTimeoutError::Timeout)=>(),
            Err(RecvTimeoutError::Disconnected)=>return Err(error.into()),
        }
    }
}

impl Engine {
    fn command(exe: &Path) -> Command {
        let mut command=Command::new(exe);
        command.env_remove(crate::config::API_KEY_ENV);
        command
    }

    fn start(closed:&AtomicBool)->Result<Self,String>{
        let file="rapid_ocr/RapidOCR-json.exe";
        let started=Instant::now();
        let mut exe=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name("rapid_ocr").join("RapidOCR-json.exe");
        // 只从 exe 同级或开发工程自己的 dist 启动，避免从任意工作目录加载程序。
        if !exe.is_file() && std::env::current_exe().is_ok_and(|p|p.starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("target"))){exe=Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist").join(file);}
        let mut child=Self::command(&exe).current_dir(exe.parent().unwrap()).creation_flags(0x08000000)
            .args(["--det=ch_PP-OCRv4_det_infer.onnx","--rec=rec_ch_PP-OCRv4_infer.onnx","--doAngle=0","--mostAngle=0","--boxScoreThresh=0.5","--unClipRatio=1","--numThread=1","--boxThresh=0.7","--ensureAscii=1"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|{log::error("OCR","RapidOCR 子进程启动失败，错误类别：进程启动");format!("无法启动 {file}，请检查离线识别目录")})?;
        let mut stdin=child.stdin.take().unwrap();let stdout=child.stdout.take().unwrap();
        // 大图可能填满管道。将写入也纳入 15 秒超时，超时后销毁子进程解除阻塞。
        let (requests, pending) = sync_channel::<String>(1);
        std::thread::spawn(move || {
            for request in pending {
                if writeln!(stdin, "{request}").and_then(|_| stdin.flush()).is_err() { break; }
            }
        });
        let (tx,output)=sync_channel(2);
        std::thread::spawn(move||{for line in BufReader::new(stdout).split(b'\n').map_while(Result::ok){if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err(){break}}});
        let engine=Self{child,requests,output};
        let deadline=Instant::now()+Duration::from_secs(15);
        loop {
            match read_reply(&engine.output,deadline,closed,"RapidOCR 初始化失败或超过 15 秒"){
                Ok(line) if line.contains("OCR init completed.")=>{
                    log::info("OCR",&format!("RapidOCR 子进程启动成功，耗时 {:.2} 秒",started.elapsed().as_secs_f64()));
                    return Ok(engine);
                }
                Ok(_)=>{}
                Err(e)=>{
                    log::error("OCR",&format!("RapidOCR 子进程启动失败，耗时 {:.2} 秒，错误类别：{}",started.elapsed().as_secs_f64(),log::error_category(&e)));
                    return Err(e);
                }
            }
        }
    }
    fn recognize(&mut self,request:String,closed:&AtomicBool)->Result<Vec<Line>,String>{
        self.requests.try_send(request).map_err(|_|"OCR 进程写入失败")?;
        let line=read_reply(&self.output,Instant::now()+Duration::from_secs(15),closed,"OCR 进程退出或识别超时")?;
        let mut reply:serde_json::Value=serde_json::from_str(&line).map_err(|_|"OCR 返回格式错误")?;
        match reply["code"].as_i64(){Some(101)=>return Ok(vec![]),Some(100)=>(),Some(code)=>return Err(format!("RapidOCR 错误码 {code}")),None=>return Err("OCR 缺少状态码".into())}
        let items:Vec<Item>=serde_json::from_value(reply["data"].take()).map_err(|_|"OCR 行数据错误")?;
        Ok(items.into_iter().filter(|v|v.score>=0.7 && !v.text.trim().is_empty()).map(|v|{
            let [[x,y],_,[r,b],_]=v.points;Line{text:v.text.trim().into(),rect:(x,y,r-x,b-y)}
        }).collect())
    }
}

#[derive(Default)]
pub struct RapidOcr {
    engine:Mutex<Option<Engine>>,
    closed:AtomicBool,
}

fn png_base64(image: &RgbImage) -> Result<String, String> {
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).map_err(|_| "截图编码失败")?;
    Ok(STANDARD.encode(png.into_inner()))
}

fn image_request(image: &RgbImage) -> Result<String, String> {
    Ok(format!(r#"{{"image_base64":"{}"}}"#, png_base64(image)?))
}

impl RapidOcr {
    // 运行期间在工作线程串行访问；退出消息循环后等待最后一次读写释放锁。
    pub fn shutdown(&self){
        self.closed.store(true,Ordering::Release);
        let had=self.engine.lock().unwrap_or_else(|e|e.into_inner()).take().is_some();
        if had{log::info("OCR","已请求关闭 RapidOCR 子进程");}
    }
    pub fn warmup(&self)->Result<(),String>{
        let mut guard=self.engine.lock().unwrap();
        if self.closed.load(Ordering::Acquire){return Err("OCR 已关闭".into())}
        if guard.is_none(){*guard=Some(Engine::start(&self.closed)?)}
        Ok(())
    }
    #[cfg(test)]
    pub fn recognize(&self,path:&Path)->Result<Vec<Line>,String>{
        self.request(serde_json::json!({"image_path":path}).to_string(), || true)
    }
    pub fn recognize_image(&self,image:&RgbImage,active:impl Fn()->bool)->Result<Vec<Line>,String>{
        self.request(image_request(image)?, active)
    }
    fn request(&self, request:String, active:impl Fn()->bool)->Result<Vec<Line>,String>{
        if !active(){return Err("对话已取消".into())}
        let mut guard=self.engine.lock().unwrap();
        if self.closed.load(Ordering::Acquire){return Err("OCR 已关闭".into())}
        if !active(){return Err("对话已取消".into())}
        if guard.is_none(){
            log::info("OCR","RapidOCR 引擎未运行，开始启动或重建子进程");
            *guard=Some(Engine::start(&self.closed)?);
        }
        if !active() || self.closed.load(Ordering::Acquire){return Err("对话已取消".into())}
        let result=guard.as_mut().unwrap().recognize(request,&self.closed);
        if let Err(e)=&result{
            log::warn("OCR",&format!("RapidOCR 识别失败，错误类别：{}；销毁当前子进程以便下次重建",log::error_category(e)));
            *guard=None;
        }
        result
    }
}

pub fn synthetic_image()->RgbImage { windows_ocr::synthetic_image() }

#[test]
#[ignore="本机真实双引擎、子进程退出回退和重建，仅用合成图"]
fn rapid_recovery_and_local_fallback() {
    let image=synthetic_image();
    let rapid=RapidOcr::default();
    rapid.warmup().unwrap();
    {
        let mut guard=rapid.engine.lock().unwrap();
        let engine=guard.as_mut().unwrap();
        engine.child.kill().unwrap();engine.child.wait().unwrap();
    }
    for fallback in [true,false] {
        let (lines,notice)=recognize(&rapid,&image,"rapid_ocr",||true).unwrap();
        assert_eq!(notice.is_some(),fallback);
        assert!(lines.iter().any(|line|line.text.to_lowercase().contains("hunter")&&line.rect.2>0));
        assert_eq!(rapid.engine.lock().unwrap().is_some(),!fallback);
    }
    let (lines,notice)=recognize(&rapid,&RgbImage::new(480,100),"rapid_ocr",||true).unwrap();
    assert!(lines.is_empty() && notice.is_none());
    rapid.shutdown();
    assert!(rapid.engine.lock().unwrap().is_none());
    assert!(rapid.warmup().is_err());
}

#[test]
fn shutdown_interrupts_silent_ocr(){
    let rapid=RapidOcr::default();
    let (_tx,rx)=sync_channel(1);
    let (ready,started)=sync_channel(0);
    std::thread::scope(|scope|{
        let engine=&rapid;
        let worker=scope.spawn(move||{
            let _guard=engine.engine.lock().unwrap();
            ready.send(()).unwrap();
            read_reply(&rx,Instant::now()+Duration::from_secs(15),&engine.closed,"超时")
        });
        started.recv().unwrap();let start=Instant::now();rapid.shutdown();
        assert!(start.elapsed()<Duration::from_secs(1));
        assert_eq!(worker.join().unwrap().unwrap_err(),"OCR 已关闭");
    });
    assert!(rapid.warmup().is_err());
}

#[test]
fn ocr_excludes_translator_environment() {
    let command=Engine::command(Path::new("fixture.exe"));
    assert!(command.get_envs().any(|(name,value)|name==crate::config::API_KEY_ENV && value.is_none()));
}

#[test]
fn in_memory_screenshot() {
    let img = RgbImage::from_fn(110, 70, |x,y| image::Rgb([x as u8, y as u8, 255]));
    let request: serde_json::Value = serde_json::from_str(&image_request(&img).unwrap()).unwrap();
    assert!(request.get("image_path").is_none());
    let png = STANDARD.decode(request["image_base64"].as_str().unwrap()).unwrap();
    assert_eq!(image::load_from_memory(&png).unwrap().into_rgb8(), img);
    let engine = RapidOcr::default();
    assert!(engine.recognize_image(&img, || false).is_err());
    assert!(engine.engine.lock().unwrap().is_none());
}

pub fn region(c:&Config,equipment:bool)->Area{
    let (w,h)=unsafe{(GetSystemMetrics(0) as f64/100.,GetSystemMetrics(1) as f64/100.)};
    let (x,y,a,b)=if equipment{(c.equipment_left,c.equipment_top,c.equipment_width,c.equipment_height)}else{(c.screenshot_left,c.screenshot_top,c.screenshot_width,c.screenshot_height)};
    ((w*x) as i32,(h*y) as i32,(w*a) as i32,(h*b) as i32)
}

pub fn capture((x,y,w,h):Area)->Result<RgbImage,String>{unsafe{
    if w<=0 || h<=0 || x<0 || y<0 || x+w>GetSystemMetrics(0) || y+h>GetSystemMetrics(1){return Err("截图范围超出屏幕或为空，请检查设置".into())}
    let mut bmi:BITMAPINFO=std::mem::zeroed();
    bmi.bmiHeader.biSize=std::mem::size_of::<BITMAPINFOHEADER>() as _;
    bmi.bmiHeader.biWidth=w;bmi.bmiHeader.biHeight=-h;bmi.bmiHeader.biPlanes=1;bmi.bmiHeader.biBitCount=32;
    let screen=GetDC(null_mut());if screen.is_null(){return Err("无法读取屏幕".into())}
    let mem=CreateCompatibleDC(screen);let mut bits=null_mut();
    let bitmap=CreateDIBSection(screen,&bmi,DIB_RGB_COLORS,&mut bits,null_mut(),0);
    let mut result=Err("屏幕截图失败".into());
    if !mem.is_null() && !bitmap.is_null() && !bits.is_null(){
        let old=SelectObject(mem,bitmap);
        if !old.is_null() && BitBlt(mem,0,0,w,h,screen,x,y,SRCCOPY)!=0 && GdiFlush()!=0 {
            let pixels=std::slice::from_raw_parts(bits.cast::<u8>(),w as usize*h as usize*4);
            let mut image=RgbImage::new(w as _,h as _);
            for (src,dst) in pixels.chunks_exact(4).zip(image.pixels_mut()){dst.0=[src[2],src[1],src[0]];}
            result=Ok(image);
        }
        SelectObject(mem,old);
    }
    if !bitmap.is_null(){DeleteObject(bitmap);} if !mem.is_null(){DeleteDC(mem);} ReleaseDC(null_mut(),screen);result
}}

// 复用旧版 wordninja 词频表，按词排名的负对数概率找代价最小的分词。
pub fn dictionary()->&'static HashMap<String,f32>{
    static WORDS:OnceLock<HashMap<String,f32>>=OnceLock::new();
    WORDS.get_or_init(||{
        let mut data=String::new();GzDecoder::new(&include_bytes!("../wordninja_words.txt.gz")[..]).read_to_string(&mut data).expect("内置词表损坏");
        let log_n=(data.split_whitespace().count() as f32).ln();
        data.split_whitespace().enumerate().map(|(i,w)|(w.to_owned(),((i+1) as f32*log_n).ln())).collect()
    })
}
fn split_word(word:&str)->String{
    if word.len()<5 || word.bytes().all(|b|b.is_ascii_uppercase()){return word.into()}
    let lower=word.to_ascii_lowercase();let words=dictionary();
    let mut cost=vec![(f32::INFINITY,0);word.len()+1];cost[0].0=0.;
    for i in 1..=word.len(){for j in i.saturating_sub(64)..i{
        if let Some(c)=words.get(&lower[j..i]){let score=cost[j].0+c;if score<cost[i].0{cost[i]=(score,j)}}
    }}
    if !cost[word.len()].0.is_finite(){return word.into()}
    let mut i=word.len();let mut parts=vec![];while i>0{let j=cost[i].1;parts.push(&word[j..i]);i=j;}parts.reverse();parts.join(" ")
}
fn correct(input:&str)->String{
    let mut chars:Vec<_>=input.chars().collect();
    for i in 1..chars.len().saturating_sub(1){let (a,b)=(chars[i-1],chars[i+1]);
        if a.is_ascii_alphabetic() && b.is_ascii_alphabetic(){chars[i]=match chars[i]{'0'=>'O','5'=>'s',c=>c}}
        if a.is_ascii_digit() && b.is_ascii_digit(){chars[i]=match chars[i]{'o'|'O'=>'0','l'|'I'=>'1',c=>c}}
    }
    let mut out=String::new();let mut word=String::new();for c in chars.into_iter().chain([' ']){
        if c.is_ascii_alphabetic(){word.push(c)} else {if !word.is_empty(){out.push_str(&split_word(&word));word.clear()}out.push(c)}
    }out.trim().to_owned()
}
pub fn clean(lines:&[Line])->(Vec<String>,Vec<String>){
    let mut messages: Vec<(String,String)> = Vec::new();
    let mut continuation = false;
    let mut prefix:Option<(String,Area)>=None;
    for (index, line) in lines.iter().enumerate() {
        let mut s = line.text.replace('：', ":");
        // 有色名字与白色正文有时被拆为两个框。只拼接同一基线、位于名字右侧的正文。
        if let Some((name,(x,y,w,h)))=prefix.take(){
            let (left,top,_,height)=line.rect;
            if !s.contains(':') && h>0 && height>0 && left>=x+w-h/2 && left<=x+w+3*h && (top-y).abs()<=h.min(height)/2 {
                s=format!("{name}: {s}");
            }
        }
        let s = s.trim();
        if s.is_empty() || s.contains(['\0','\r','\n']) {
            continuation = false;
        } else if let Some((name, text)) = s.split_once(':') {
            // 即使这位玩家的消息被过滤，也必须断开上一位玩家的续行。
            continuation = !name.trim().is_empty() && text.bytes().any(|b| b.is_ascii_alphabetic());
            if !name.trim().is_empty() && text.trim().is_empty(){prefix=Some((name.trim().to_owned(),line.rect));}
            if continuation { messages.push((name.trim().into(), text.trim().into())); }
        } else if s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
            continuation = false;
        } else if continuation {
            if let Some((_,text)) = messages.last_mut() { text.push(' '); text.push_str(s); }
        } else if index == 0 && s.bytes().any(|b| b.is_ascii_alphabetic()) {
            // 滚动后第一条可见消息可能只剩正文。
            messages.push((String::new(), s.to_owned()));
            continuation = true;
        }
    }
    messages.into_iter().filter_map(|(name,text)| {
        let text = correct(&text);
        let distinct = text.chars().filter(|c| !c.is_whitespace()).collect::<std::collections::HashSet<_>>();
        (distinct.len() >= 3).then_some((name,text))
    }).unzip()
}

#[test]
fn clean_separate_name_boxes(){
    let rows=[("Alpha:",(0,0,65,20)),("Hunter",(68,2,60,18)),("Bravo：",(0,30,60,20)),("not his message",(65,55,150,20))];
    let lines=rows.map(|(text,rect)|Line{text:text.into(),rect});
    let (names,texts)=clean(&lines);
    assert_eq!(names,["Alpha"]);assert_eq!(texts,["Hunter"]);
}

#[test]
fn clean_mixed_speakers_and_short_lines() {
    let lines = ["A: help", "B: 你好", "wrong player", "C: OK", "D: gg gg", "E: GO", "now", "系统消息", "ignore me", "F：abc"]
        .map(|s| Line{text:s.into(),rect:(0,0,0,0)});
    let (names,texts) = clean(&lines);
    assert_eq!(names,["A","E","F"]);
    assert_eq!(texts,["help","GO now","abc"]);
}

#[test]
fn clean_scrolled_chat() {
    let lines = ["keep", "moving", "Meteor: help"].map(|s| Line{text:s.into(),rect:(0,0,0,0)});
    let (names, texts) = clean(&lines);
    assert_eq!(names, ["", "Meteor"]);
    assert_eq!(texts, ["keep moving", "help"]);
}

#[test]
fn clean_lines(){let lines=["系统消息","A： needhelp", "n0w!", "B: 你好", "C: 1O2 go"].map(|s|Line{text:s.into(),rect:(0,0,0,0)});let (n,t)=clean(&lines);assert_eq!(n,["A","C"]);assert_eq!(t,["need help nOw!","102 go"]);}

#[test]
#[ignore="仅本地回放已有截图，不联网"]
fn replay_ocr(){
    let path=crate::config::temp_dir().join("_temp_ocr.png");
    let engine=RapidOcr::default();let t=Instant::now();engine.warmup().unwrap();println!("OCR startup {:?}",t.elapsed());
    let t=Instant::now();dictionary();println!("wordninja {:?}",t.elapsed());
    for _ in 0..6{
        let t=Instant::now();let lines=engine.recognize(&path).unwrap();let ocr=t.elapsed();
        let t=Instant::now();let (_,texts)=clean(&lines);let clean=t.elapsed();
        println!("replay={ocr:?} clean={clean:?} lines={} dialogues={}",lines.len(),texts.len());
    }
}
