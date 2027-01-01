use crate::config::Config;
use crate::http::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc,Mutex};
use std::time::Instant;

const DICTIONARY: &[(&str, &str)] = &[
    ("Helldiver", "绝地潜兵(冻肉)"), ("Super Earth", "超级地球"), ("Terminids", "虫族"),
    ("Automatons", "机器人"), ("Illuminate", "鱿鱼"), ("SEAF", "SEAF"), ("SC", "蓝币"),
    ("General Brasch", "布拉施将军(不拉屎将军)"), ("Malevelon Creek", "麦河"), ("Bug Breach", "拉烟"),
    ("Bot Drop", "拉烟"), ("Experimental Infusion", "冰针"), ("Scavenger", "蚂蚁"),
    ("Hunter", "跳虫"), ("Stalker", "隐身虫"), ("Shrieker", "飞龙"), ("Shrieker Nest", "蘑菇"),
    ("Charger", "牛牛"), ("Charger Behemoth", "牛牛"), ("Bile Spewer", "绿胖"), ("Bile Titan", "泰坦"),
    ("Strider", "双足"), ("Berserker", "电锯人"), ("Heavy Devastator", "盾哥"), ("Hulk", "无畏"),
    ("Factory Strider", "大狗/ATAT"), ("Watcher", "棍哥"), ("Overseer", "苍蝇"), ("Crescent Overseer", "迫击炮"),
    ("SG-225IE Breaker Incendiary", "火喷"), ("SG-451 Cookout", "野炊"), ("ARC-12 Blitzer", "电喷"),
    ("SG-8P Punisher Plasma", "离子喷"), ("R-63CS Diligence Counter Sniper", "大勤勉"),
    ("R-63 Diligence", "小勤勉"), ("GP-31 Grenade Pistol", "榴弹手枪"), ("GP-20 Ultimatum", "最后通牒"),
    ("P-4 Senator", "左轮"), ("P-113 Verdict", "沙鹰"), ("SG-22 Bushwhacker", "副手喷"),
    ("CQC-19 Stun Lance", "电矛"), ("Expendable Anti-Tank", "次抛"), ("EAT-17", "次抛"),
    ("FAF-14 Spear", "飞矛"), ("G-16 Impact", "摔炮"), ("G-109 Urchin", "电雷"),
    ("Shield Generator Pack", "大蛋盾"), ("Guard Dog", "实弹狗"), ("Rover", "激光狗"), ("K-9", "电狗"),
    ("Jump Pack", "跳包"), ("Hover Pack", "飞包"), ("Portable Hellbomb", "核弹背包"),
    ("Patriot Exosuit", "机枪机甲"), ("Emancipator Exosuit", "机炮机甲"), ("EMS Mortar Sentry", "EMP迫击炮"),
    ("Anti-Tank Emplacement", "轮椅炮"), ("Orbital Napalm Barrage", "轨汽"),
];

const INVALID:&str="翻译仅支持官方 HTTPS 地址 https://api.deepseek.com 或其 /v1 路径";
const FAILED:&str="翻译接口连接失败";
struct Client{connection:Connection,path:String}
fn official_endpoint(url: &str) -> bool {
    matches!(url.trim_end_matches('/').to_ascii_lowercase().as_str(),
        "https://api.deepseek.com" | "https://api.deepseek.com/v1" |
        "https://api.deepseek.com:443" | "https://api.deepseek.com:443/v1")
}

pub fn validate_endpoint(config: &Config) -> Result<(), String> {
    if official_endpoint(base_url(config)) { Ok(()) } else { Err(INVALID.into()) }
}

impl Client{
    fn open(url:&str)->Result<Self,String>{
        #[cfg(test)]
        if let Some(local)=url.strip_prefix("http://127.0.0.1:"){
            let (port,path)=local.split_once('/').unwrap_or((local,""));
            return Ok(Self{connection:Connection::open("127.0.0.1",port.parse().map_err(|_|INVALID)?)?,path:format!("/{path}")});
        }
        if !official_endpoint(url){return Err(INVALID.into())}
        let path=if url.trim_end_matches('/').to_ascii_lowercase().ends_with("/v1"){"/v1"}else{"/"};
        Ok(Self{connection:Connection::open("api.deepseek.com",443)?,path:path.into()})
    }
    fn send(&self,key:&str,body:&[u8],active:impl Fn()->bool)->Result<(u32,Vec<u8>),String>{
        let warm=body.is_empty();
        let path=if warm{self.path.clone()}else{format!("{}/chat/completions",self.path.trim_end_matches('/'))};
        if key.chars().any(|c|c.is_control()){return Err("翻译密钥格式错误".into())}
        let headers=if warm{String::new()}else{format!("Content-Type: application/json\r\nAuthorization: Bearer {key}\r\n")};
        self.connection.send(&path,&headers,body,active)
    }
}

struct Cache {
    values: HashMap<String, String>,
    order: VecDeque<String>,
}

struct Inner {
    client: Option<(Arc<Client>,Instant)>,
    signature: String,
    cache: Cache,
}

pub struct Translator { inner: Mutex<Inner> }

impl Translator {
    pub fn new() -> Self {
        Self { inner: Mutex::new(Inner { client: None, signature: String::new(), cache: Cache { values: HashMap::new(), order: VecDeque::new() } }) }
    }

    pub fn warmup(&self, config: &Config) -> bool {
        !config.secret_key.is_empty() && self.client(config).and_then(|c|c.send("",&[],||true)).is_ok()
    }

    pub fn translate(&self, config: &Config, texts: &[String], source: &str, target: &str) -> (Vec<String>, Option<String>) {
        self.translate_while(config, texts, source, target, || true)
    }

    pub fn translate_while(&self, config: &Config, texts: &[String], source: &str, target: &str, active: impl Fn() -> bool) -> (Vec<String>, Option<String>) {
        if texts.is_empty() { return (Vec::new(), None); }
        let valid: Vec<(usize, &String)> = texts.iter().enumerate().filter(|(_, text)| !text.trim().is_empty()).collect();
        let mut result = vec![String::new(); texts.len()];
        if valid.is_empty() { return (result, None); }
        if config.secret_key.is_empty() { return (texts.to_vec(), Some("未填写翻译API密钥".into())); }
        let signature=format!("{}\n{}",base_url(config),config.secret_key);
        let mut missing = Vec::new();
        let mut missing_indexes = Vec::new();
        {
            let mut inner = self.inner.lock().unwrap();
            for (index, text) in &valid {
                let key = cache_key(text, source, target);
                if inner.signature != signature{missing_indexes.push(*index);missing.push((*text).clone());continue}
                if let Some(value) = inner.cache.values.get(&key).cloned() {
                    touch(&mut inner.cache, &key);
                    result[*index] = value;
                } else {
                    missing_indexes.push(*index);
                    missing.push((*text).clone());
                }
            }
        }
        if !missing.is_empty() {
            let translated = match self.request(config, &missing, target, &active) {
                Ok(lines) if lines.len() != missing.len() => {
                    // 批量回复无法按行对应时逐句补译，避免把译文配给错误的玩家。
                    let mut recovered = Vec::with_capacity(missing.len());
                    for text in &missing {
                        match self.request(config, std::slice::from_ref(text), target, &active) {
                            Ok(lines) => recovered.extend(lines),
                            Err(error) => return (texts.to_vec(), Some(error)),
                        }
                    }
                    recovered
                }
                Ok(value) => value,
                Err(error) => return (texts.to_vec(), Some(error)),
            };
            let mut inner = self.inner.lock().unwrap();
            for ((index, source_text), translated_text) in missing_indexes.into_iter().zip(missing.iter()).zip(translated) {
                result[index] = translated_text.clone();
                if inner.signature != signature{continue}
                let key = cache_key(source_text, source, target);
                inner.cache.values.insert(key.clone(), translated_text);
                touch(&mut inner.cache, &key);
                while inner.cache.order.len() > 300 {
                    if let Some(old) = inner.cache.order.pop_front() { inner.cache.values.remove(&old); }
                }
            }
        }
        (result, None)
    }

    fn client(&self, config: &Config) -> Result<Arc<Client>, String> {
        let signature = format!("{}\n{}", base_url(config), config.secret_key);
        let mut inner = self.inner.lock().unwrap();
        if inner.signature == signature {
            if let Some((client,time))=&mut inner.client{if time.elapsed().as_secs()<120{*time=Instant::now();return Ok(client.clone())}}
        }else{
            inner.cache.values.clear();inner.cache.order.clear();inner.client=None;
        }
        let client=Arc::new(Client::open(base_url(config))?);
        inner.signature = signature;
        inner.client = Some((client.clone(),Instant::now()));
        Ok(client)
    }

    fn request(&self, config: &Config, texts: &[String], target: &str, active: impl Fn() -> bool) -> Result<Vec<String>, String> {
        let client = self.client(config)?;
        let request = ChatRequest {
            model: "deepseek-chat",
            temperature: 0.1,
            messages: vec![
                Message { role: "system", content: system_prompt(target) },
                Message { role: "user", content: user_prompt(texts) },
            ],
        };
        let body=serde_json::to_vec(&request).map_err(|_|FAILED)?;
        let started = Instant::now();
        let mut last_error = None;
        for _ in 0..if cfg!(test) {1} else {2} {
            if !active() { return Err("对话已取消".into()); }
            let response=client.send(&config.secret_key,&body,&active);
            match response {
                Ok((status,response)) => {
                    if !(200..300).contains(&status) {
                        let error = match status { 401 => "翻译密钥无效(401)".into(), 402 => "翻译账户余额不足(402)".into(), 429 => "翻译请求太频繁(429)".into(), code => format!("翻译接口出错(HTTP {code})") };
                        last_error = Some(error);
                        if status<500 && !matches!(status,408|429){break}
                        continue;
                    }
                    let json: Value = serde_json::from_slice(&response).map_err(|_|FAILED)?;
                    let content = json.get("choices").and_then(|x| x.get(0)).and_then(|x| x.get("message")).and_then(|x| x.get("content")).and_then(Value::as_str).ok_or_else(|| "翻译接口连接失败".to_string())?;
                    let result: Vec<String> = content.lines().map(str::trim).map(remove_number_prefix).filter(|x|!x.is_empty()).collect();
                    eprintln!("翻译耗时: {:.2}秒, 请求{}句", started.elapsed().as_secs_f64(), texts.len());
                    if texts.len() == 1 {
                        if result.is_empty() { return Err("翻译接口未返回译文".into()); }
                        return Ok(vec![result.join(" ")]);
                    }
                    return Ok(result);
                }
                Err(error) => {
                    last_error=Some(error);
                }
            }
        }
        Err(last_error.unwrap_or_else(|| "翻译接口连接失败".into()))
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> { model: &'a str, temperature: f32, messages: Vec<Message<'a>> }
#[derive(Serialize)]
struct Message<'a> { role: &'a str, content: String }

fn base_url(config: &Config) -> &str { if config.secret_id.trim().is_empty() { "https://api.deepseek.com" } else { config.secret_id.trim() } }

#[test]
fn endpoint_policy() {
    for url in ["https://api.deepseek.com", "https://API.DEEPSEEK.COM:443/v1/"] {
        assert!(official_endpoint(url));
        assert!(Client::open(url).is_ok()); // WinHttpConnect 仅创建句柄，不发送请求
    }
    for url in ["http://api.deepseek.com", "http://127.0.0.1.example.org", "https://api.deepseek.com.evil.example",
        "https://api.deepseek.com@other.example", "https://api.deepseek.com:444", "https://api.deepseek.com/?test", "https://api.deepseek.com/other"] {
        assert!(!official_endpoint(url));
        assert!(Client::open(url).is_err());
    }
    assert!(!official_endpoint("http://127.0.0.1:8080"));
}
fn cache_key(text: &str, source: &str, target: &str) -> String { format!("{source}\n{target}\n{text}") }
fn touch(cache: &mut Cache, key: &str) { cache.order.retain(|x| x != key); cache.order.push_back(key.into()); }

fn system_prompt(target: &str) -> String {
    let direction = if target == "zh" { "英译中" } else { "中译英" };
    let rule = if target == "zh" {
        "1. 文本来自OCR，有错字缺字，请自动纠错！\n2. 遇到词汇表内容，必须翻译为等号右侧的【中文黑话】！"
    } else {
        "1. 准确翻译为老外懂的英文。\n2. 遇到词汇表等号右侧的【中文黑话】，必须翻译为左侧的【官方英文】！"
    };
    let mut prompt = format!("你是《绝地潜兵2》翻译引擎。进行【{direction}】。\n规范：\n{rule}\n3. 严禁废话，逐行对应输出，直接输出译文，不要输出“第N句：”之类的编号或前缀。\n\n【专属词汇表】\n");
    for (en, zh) in DICTIONARY { prompt.push_str(&format!("- {en} = {zh}\n")); }
    prompt
}

fn user_prompt(texts: &[String]) -> String { texts.iter().enumerate().map(|(i, text)| format!("第{}句：{text}", i + 1)).collect::<Vec<_>>().join("\n") }
fn remove_number_prefix(value: &str) -> String {
    let result = value.strip_prefix('第').and_then(|s|{
        let digits=s.trim_start();
        let rest=digits.trim_start_matches(|c:char|c.is_ascii_digit());
        if rest.len()==digits.len(){return None}
        rest.trim_start().strip_prefix('句')?.trim_start().strip_prefix([':', '：'])
    });
    result.unwrap_or(value).trim().into()
}

#[test]
fn local_api(){
    use std::io::{BufRead,BufReader,Read,Write};
    let socket=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let fake_key=["local","only"].join("-");
    let expected_header=format!("Authorization: Bearer {fake_key}");
    let c=Config{secret_id:format!("http://{}/v1/",socket.local_addr().unwrap()),secret_key:fake_key,..Default::default()};
    let api=Translator::new();
    for s in ["ftp://example.org","xxx","https://bad?query","https://a@b/"]{assert!(Client::open(s).is_err())}
    let worker=std::thread::spawn(move||{
        for (code,content) in [(200,"第 1 句：跳虫"),(401,""),(402,""),(429,""),(200,"合成一行"),(200,"第一\n句"),(200,"第二句")] {
            let (mut conn,_)=socket.accept().unwrap();let mut r=BufReader::new(&mut conn);
            let headers:Vec<_>=r.by_ref().lines().map_while(Result::ok).take_while(|s|!s.is_empty()).collect();
            assert!(headers[0].starts_with("POST /v1/chat/completions "));assert!(headers.iter().any(|h|h.eq_ignore_ascii_case(&expected_header)));
            let body_len=headers.iter().find_map(|h|h.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v|v.trim().parse::<usize>().ok())).unwrap_or(0);
            let mut body=vec![0;body_len];r.read_exact(&mut body).unwrap();drop(r);
            let data=serde_json::json!({"choices":[{"message":{"content":content}}]}).to_string();
            write!(conn,"HTTP/1.1 {code} result\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).unwrap();
        }
    });
    for _ in 0..2{let (s,e)=api.translate(&c,&["Hunter".into(),String::new()],"en","zh");assert!(e.is_none(),"{e:?}");assert_eq!(s,["跳虫",""])}
    for code in ["401","402","429"]{let (s,e)=api.translate(&c,&["Error".into()],"en","zh");assert_eq!(s,["Error"]);let err=e.unwrap_or_default();assert!(err.contains(code),"期望包含 {code:?}，实际错误: {err:?}")}
    for _ in 0..2 {
        let (s,e)=api.translate(&c,&["First".into(),"Second".into()],"en","zh");
        assert_eq!(e,None);
        assert_eq!(s,["第一 句","第二句"]);
    }
    worker.join().unwrap();
}

#[test]
#[ignore="手动授权后运行，最多 11 次付费调用，不发送本地数据"]
fn live_deepseek(){
    assert!(std::env::var("HD2_PAID_TEST").as_deref()==Ok("yes"),"请先明确授权 HD2_PAID_TEST=yes");
    let (c,_)=crate::config::load(&crate::config::config_path()).unwrap();
    assert!(matches!(base_url(&c).trim_end_matches('/'),"https://api.deepseek.com"|"https://api.deepseek.com/v1") && !c.secret_key.is_empty());
    let api=Translator::new();
    let t=Instant::now();println!("warmup={} {:?}",api.warmup(&c),t.elapsed());
    for (i,text) in ["终端","虫族增援","拉烟","机器人增援","加农炮塔","Scavenger","Hunter","Warrior","Charger","Bile Titan","Stalker\nFactory Strider\nOverseer\nHelldiver"].iter().enumerate(){
        let (s,d)=if i<5 {("zh","en")}else{("en","zh")};
        let lines:Vec<_>=text.lines().map(String::from).collect();
        let t=Instant::now(); let (out,err)=api.translate(&c,&lines,s,d);let time=t.elapsed();
        if let Some(e)=err {panic!("request {}: {} {:?}",i+1,e,time)}
        let t=Instant::now(); let (cached,e)=api.translate(&c,&lines,s,d);let cache=t.elapsed();assert!(e.is_none() && out==cached);
        println!("{}: {} -> {} {:?} cache={:?}",i+1,text.replace('\n',"/"),out.join("/"),time,cache);
    }
}
