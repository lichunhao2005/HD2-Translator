use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const VERSION: &str = "3.0";
pub const CONFIG_SECTION: &str = "CONFIG";
pub const TEXT_SECTION: &str = "TEXT_CONFIG";
/// 只接受当前 Windows 用户持久化的环境变量。
pub const API_KEY_ENV: &str = "DEEPSEEK_API_KEY";

#[derive(Clone, PartialEq)]
pub struct Config {
    pub input_width: i32,
    pub input_height: i32,
    pub input_right_margin: i32,
    pub input_bottom_margin: i32,
    pub input_interval_time: i32,
    pub secret_id: String,
    pub secret_key: String,
    pub input_hotkey: String,
    pub dialogue_translate_hotkey: String,
    pub screenshot_left: f64,
    pub screenshot_top: f64,
    pub screenshot_width: f64,
    pub screenshot_height: f64,
    pub dialogue_lift_height: i32,
    pub text_recognize_module: String,
    pub window_type_limit: String,
    pub customize_program_title: String,
    pub wait_time_before_input: i32,
    pub text_color: String,
    pub border_color: String,
    pub input_before_enter: bool,
    pub input_after_enter: bool,
    pub show_crosshair: bool,
    pub admin_start: bool,
    pub crosshair_size: i32,
    pub steam_game_id: String,
    pub shooting_top_wait_time: i32,
    pub shooting_wait_time: i32,
    pub shooting_bottom_wait_time: i32,
    pub shooting_mouse_move_distance: i32,
    pub input_method: String,
    pub nuclear_bomb_shooting_state: bool,
    pub pounce_hotkey: String,
    pub melee_attack_hotkey: String,
    pub equipment_hotkey: String,
    /// 战备圆环触发键（键盘热键，默认反斜杠），替代原鼠标 X1 侧键。
    pub summon_hotkey: String,
    /// 方案一新增：战备圆环手动截图快捷键（默认 Shift + -，即下划线 _）。
    /// 圆环识别期间按下它才截图并更新识别缓存；旧 INI 没有该字段时取默认值。
    pub summon_capture_hotkey: String,
    pub equipment_left: f64,
    pub equipment_top: f64,
    pub equipment_width: f64,
    pub equipment_height: f64,
    pub equipment_window_size: i32,
    pub summon_identify_state: bool,
    pub equipment_key_type: String,
    pub summon_equipment_key_type: String,
    /// 方案一·输出时序试验（2026-12-30）：方向键按下的持续时间（毫秒，默认 30），与原来的 Tap(按键, 30) 一致。
    /// 旧 INI 没有该字段时取默认值；用于发送缓存方向序列。
    pub summon_key_hold_ms: i32,
    /// 方案一·输出时序试验（2026-12-30）：相邻两个方向键之间的间隔（毫秒，默认 10），与原来的 delay(10) 一致。
    pub summon_key_gap_ms: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            input_width: 300,
            input_height: 50,
            input_right_margin: 40,
            input_bottom_margin: 50,
            input_interval_time: 10,
            secret_id: "https://api.deepseek.com".into(),
            secret_key: String::new(),
            input_hotkey: "ctrl + /".into(),
            dialogue_translate_hotkey: "ctrl + \\".into(),
            screenshot_left: 79.0,
            screenshot_top: 69.0,
            screenshot_width: 20.0,
            screenshot_height: 21.0,
            dialogue_lift_height: 350,
            text_recognize_module: "rapid_ocr".into(),
            window_type_limit: "window_type_unlimited".into(),
            customize_program_title: String::new(),
            wait_time_before_input: 50,
            text_color: String::new(),
            border_color: "#f80".into(),
            input_before_enter: true,
            input_after_enter: true,
            show_crosshair: false,
            admin_start: false,
            crosshair_size: 20,
            steam_game_id: "-553850".into(),
            shooting_top_wait_time: 100,
            shooting_wait_time: 110,
            shooting_bottom_wait_time: 140,
            shooting_mouse_move_distance: 300,
            input_method: "keyboard".into(),
            nuclear_bomb_shooting_state: true,
            pounce_hotkey: "alt".into(),
            melee_attack_hotkey: "f".into(),
            equipment_hotkey: "ctrl".into(),
            summon_hotkey: "\\".into(),
            summon_capture_hotkey: "_".into(),
            equipment_left: 2.0,
            equipment_top: 6.0,
            equipment_width: 14.0,
            equipment_height: 45.0,
            equipment_window_size: 600,
            summon_identify_state: true,
            equipment_key_type: "hold_down_key".into(),
            summon_equipment_key_type: "direction_keys".into(),
            summon_key_hold_ms: 30,
            summon_key_gap_ms: 10,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        check_i32(self.input_width, 20, 1000, "输入框宽度")?;
        check_i32(self.input_height, 20, 1000, "输入框高度")?;
        check_i32(self.input_right_margin, 0, 1000, "输入框右边距")?;
        check_i32(self.input_bottom_margin, 0, 1000, "输入框下边距")?;
        check_i32(self.input_interval_time, 0, 100, "输入间隔时间")?;
        check_len(&self.secret_id, 100, "secret_id")?;
        if self.input_hotkey.trim().is_empty() || self.dialogue_translate_hotkey.trim().is_empty() || self.summon_hotkey.trim().is_empty() || self.summon_capture_hotkey.trim().is_empty() {
            return Err("快捷键不能为空".into());
        }
        for (value, name) in [
            (self.screenshot_left, "对话截图左边距"),
            (self.screenshot_top, "对话截图上边距"),
            (self.screenshot_width, "对话截图宽度"),
            (self.screenshot_height, "对话截图高度"),
            (self.equipment_left, "战备截图左边距"),
            (self.equipment_top, "战备截图上边距"),
            (self.equipment_width, "战备截图宽度"),
            (self.equipment_height, "战备截图高度"),
        ] {
            if !(0.0..=100.0).contains(&value) {
                return Err(format!("{name}应该为 0~100"));
            }
        }
        check_i32(self.dialogue_lift_height, -2000, 2000, "对话框提升高度")?;
        check_i32(self.wait_time_before_input, 0, 1000, "输入前等待时间")?;
        check_i32(self.crosshair_size, 5, 100, "准星大小")?;
        check_i32(self.shooting_top_wait_time, 0, 1000, "核弹顶部等待时间")?;
        check_i32(self.shooting_wait_time, 0, 1000, "核弹初始等待时间")?;
        check_i32(self.shooting_bottom_wait_time, 0, 1000, "核弹底部等待时间")?;
        check_i32(self.shooting_mouse_move_distance, -1000, 1000, "核弹横移距离")?;
        check_i32(self.equipment_window_size, 300, 1000, "战备窗口大小")?;
        check_i32(self.summon_key_hold_ms, 10, 200, "战备方向键按下时间")?;
        check_i32(self.summon_key_gap_ms, 0, 300, "战备方向键间隔")?;
        for (v,choices,label) in [
            (&self.text_recognize_module, &["rapid_ocr", "windows_ocr"][..], "OCR 引擎"),
            (&self.window_type_limit, &["window_type_unlimited", "window_type_full_screen", "window_type_customize"][..], "程序限制"),
            (&self.input_method, &["keyboard", "pynput"], "输入方式"),
            (&self.equipment_key_type, &["hold_down_key", "press_down_key"], "战备按键类型"),
            (&self.summon_equipment_key_type, &["direction_keys", "wasd_keys"], "方向键类型"),
        ] { if !choices.contains(&v.as_str()) {return Err(format!("无效的{label}"));} }
        if !valid_color(&self.text_color,true) || !valid_color(&self.border_color,false) {return Err("颜色格式应为 #RRGGBB".into());}
        if self.values().iter().any(|(_,v)|v.contains(['\n','\r','\0'])) {return Err("设置不能包含换行或空字符".into())}
        Ok(())
    }

    // 保留旧 INI 的加载能力，但禁止在界面保存空区域或跨出主屏的区域。
    pub fn validate_regions(&self) -> Result<(), String> {
        for (label, x, y, w, h) in [
            ("对话", self.screenshot_left, self.screenshot_top, self.screenshot_width, self.screenshot_height),
            ("战备", self.equipment_left, self.equipment_top, self.equipment_width, self.equipment_height),
        ] {
            if w < 0.01 || h < 0.01 || x + w > 100.0 || y + h > 100.0 {
                return Err(format!("{label}截图范围无效：宽高必须大于零，左边距加宽度、上边距加高度均不能超过 100%。"));
            }
        }
        Ok(())
    }

    pub fn values(&self) -> Vec<(&'static str, String)> {
        vec![
            ("input_width", self.input_width.to_string()),
            ("input_height", self.input_height.to_string()),
            ("input_right_margin", self.input_right_margin.to_string()),
            ("input_bottom_margin", self.input_bottom_margin.to_string()),
            ("input_interval_time", self.input_interval_time.to_string()),
            ("secret_id", self.secret_id.clone()),
            ("secret_key", String::new()),
            ("input_hotkey", self.input_hotkey.clone()),
            ("dialogue_translate_hotkey", self.dialogue_translate_hotkey.clone()),
            ("screenshot_left", fmt_float(self.screenshot_left)),
            ("screenshot_top", fmt_float(self.screenshot_top)),
            ("screenshot_width", fmt_float(self.screenshot_width)),
            ("screenshot_height", fmt_float(self.screenshot_height)),
            ("dialogue_lift_height", self.dialogue_lift_height.to_string()),
            ("text_recognize_module", self.text_recognize_module.clone()),
            ("window_type_limit", self.window_type_limit.clone()),
            ("customize_program_title", self.customize_program_title.clone()),
            ("wait_time_before_input", self.wait_time_before_input.to_string()),
            ("text_color", self.text_color.clone()),
            ("border_color", self.border_color.clone()),
            ("input_before_enter", bool_str(self.input_before_enter)),
            ("input_after_enter", bool_str(self.input_after_enter)),
            ("show_crosshair", bool_str(self.show_crosshair)),
            ("admin_start", bool_str(self.admin_start)),
            ("crosshair_size", self.crosshair_size.to_string()),
            ("steam_game_id", self.steam_game_id.clone()),
            ("shooting_top_wait_time", self.shooting_top_wait_time.to_string()),
            ("shooting_wait_time", self.shooting_wait_time.to_string()),
            ("shooting_bottom_wait_time", self.shooting_bottom_wait_time.to_string()),
            ("shooting_mouse_move_distance", self.shooting_mouse_move_distance.to_string()),
            ("input_method", self.input_method.clone()),
            ("nuclear_bomb_shooting_state", bool_str(self.nuclear_bomb_shooting_state)),
            ("pounce_hotkey", self.pounce_hotkey.clone()),
            ("melee_attack_hotkey", self.melee_attack_hotkey.clone()),
            ("equipment_hotkey", self.equipment_hotkey.clone()),
            ("summon_hotkey", self.summon_hotkey.clone()),
            ("summon_capture_hotkey", self.summon_capture_hotkey.clone()),
            ("equipment_left", fmt_float(self.equipment_left)),
            ("equipment_top", fmt_float(self.equipment_top)),
            ("equipment_width", fmt_float(self.equipment_width)),
            ("equipment_height", fmt_float(self.equipment_height)),
            ("equipment_window_size", self.equipment_window_size.to_string()),
            ("summon_identify_state", bool_str(self.summon_identify_state)),
            ("equipment_key_type", self.equipment_key_type.clone()),
            ("summon_equipment_key_type", self.summon_equipment_key_type.clone()),
            ("summon_key_hold_ms", self.summon_key_hold_ms.to_string()),
            ("summon_key_gap_ms", self.summon_key_gap_ms.to_string()),
        ]
    }
}

fn check_i32(value: i32, min: i32, max: i32, name: &str) -> Result<(), String> {
    if (min..=max).contains(&value) { Ok(()) } else { Err(format!("{name}应该为 {min}~{max}")) }
}

fn check_len(value: &str, max: usize, name: &str) -> Result<(), String> {
    if value.chars().count() <= max { Ok(()) } else { Err(format!("{name}长度应该不超过 {max}")) }
}

fn bool_str(value: bool) -> String { if value { "True".into() } else { "False".into() } }
fn fmt_float(value: f64) -> String { if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.2}") } }

fn valid_color(s:&str,empty:bool)->bool {
    (s.is_empty() && empty) || s.strip_prefix('#').is_some_and(|v| (v.len()==6 || (!empty && v.len()==3)) && v.bytes().all(|b|b.is_ascii_hexdigit()))
}

pub fn config_path() -> PathBuf {
    let dir = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let original=dir.join("chinese_input_config-3.ini");
    let other=dir.join("chinese_input_config-3.0.ini");
    if matches!(original.try_exists(), Ok(false)) && other.try_exists().unwrap_or(true) {other} else {original}
}

#[cfg(test)]
pub fn temp_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Pictures")
        .join("hd2_temp_img")
}

pub fn load(path: &Path) -> Result<(Config, Vec<(String, String)>), String> {
    load_with_key(path, api_key_from_env)
}

fn load_with_key(path: &Path, key: impl FnOnce() -> Option<String>) -> Result<(Config, Vec<(String, String)>), String> {
    let mut config = Config::default();
    let mut texts = default_texts();
    let data = match fs::read_to_string(path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("读取配置失败: {e}")),
    };
    let sections = parse_ini(&data)?;
    if let Some(values) = sections.get(CONFIG_SECTION) {
        apply_values(&mut config, values)?;
    }
    if let Some(values) = sections.get(TEXT_SECTION) {
        for i in 1..=9 {
            if let Some(value) = values.get(&format!("color-{i}")) {
                if valid_color(value,true) { texts[i - 1].0 = value.clone(); }
            }
            if let Some(value) = values.get(&format!("text-{i}")) {
                texts[i - 1].1 = value.clone();
            }
        }
    }
    // 兼容旧版云识别选项，当前版本只提供本地 OCR。
    if config.text_recognize_module == "tencent_ocr" { config.text_recognize_module = "rapid_ocr".into(); }
    if config.secret_id.starts_with("AKID") || config.secret_id.contains("tencentcloudapi.com") {
        config.secret_id=Config::default().secret_id;
    }
    // 密钥只从环境变量 DEEPSEEK_API_KEY 读取, 不信任 ini 里的 secret_key(旧配置残留的密钥直接忽略)
    config.secret_key = key().unwrap_or_default();
    config.validate()?;
    Ok((config, texts))
}

/// Windows 在创建进程时会合并系统和用户环境变量。直接读 HKCU，避免继承
/// 错误的系统值或启动器的旧值。无效值只影响翻译，不能触发 INI 重置。
pub fn api_key_from_env() -> Option<String> {
    #[cfg(test)]
    if std::env::var("HD2_PAID_TEST").as_deref() != Ok("yes") { return None; }
    user_environment_string(API_KEY_ENV)
}

fn user_environment_string(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    use crate::win::wide;
    let mut buffer = [0u16; 1025];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide("Environment").as_ptr(), wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(), &mut size)
    };
    if status != 0 || size < 2 || size % 2 != 0 { return None; }
    let value = String::from_utf16(&buffer[..size as usize / 2 - 1]).ok()?;
    let value = value.trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then(|| value.to_owned())
}

pub fn save_if_changed(path: &Path, config: &Config, texts: &[(String, String)]) -> Result<bool, String> {
    let (old, presets) = load_with_key(path, || Some(config.secret_key.clone()))
        .map_err(|e| format!("无法核对磁盘配置，未保存。请修复后重试。\n{e}"))?;
    if old == *config && presets == texts { return Ok(false); }
    save(path, config, texts)?;
    Ok(true)
}

pub fn save(path: &Path, config: &Config, texts: &[(String, String)]) -> Result<(), String> {
    config.validate()?;
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let mut output = String::from("[CONFIG]\n");
    // 密钥不落盘: secret_key 永远写空, 运行时由 config::load 从环境变量 DEEPSEEK_API_KEY 读取
    for (key, value) in config.values() { output.push_str(&format!("{key} = {}\n",value.replace('%',"%%"))); }
    output.push_str("\n[TEXT_CONFIG]\n");
    for (index, (color, text)) in texts.iter().take(9).enumerate() {
        if text.contains(['\r','\n','\0']) || !valid_color(color,true) { return Err("预设文本或颜色格式错误".into()) }
        output.push_str(&format!("color-{} = {color}\ntext-{} = {}\n", index + 1, index + 1,text.replace('%',"%%")));
    }
    let tmp=path.with_extension(format!("{}.tmp",std::process::id()));
    let write=fs::write(&tmp,output).and_then(|_|fs::rename(&tmp,path));
    if write.is_err(){let _=fs::remove_file(tmp);}
    write.map_err(|e| format!("写入配置失败: {e}"))
}

pub fn backup(path: &Path) -> Result<(), String> {
    if path.exists() {
        let backup = path.with_file_name("chinese_input_config-3_备份.ini");
        let data = fs::read_to_string(path).map_err(|e| e.to_string())?;
        // 备份里同样不保留密钥(旧配置可能还带着 secret_key)
        fs::write(&backup, strip_secret_key(&data)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn strip_secret_key(data: &str) -> String {
    let mut out = String::new();
    for line in data.lines() {
        let key = line.trim_start_matches('\u{feff}').trim_start().split(['=', ':']).next().unwrap_or("").trim().to_ascii_lowercase();
        if matches!(key.as_str(), "secret_key" | "deepseek_api_key" | "api_key") { out.push_str(&key); out.push_str(" = "); } else { out.push_str(line); }
        out.push_str("\r\n");
    }
    out
}

fn parse_ini(data: &str) -> Result<HashMap<String, HashMap<String, String>>,String> {
    let mut result = HashMap::<String, HashMap<String, String>>::new();
    let mut section = String::new();
    for (i,line) in data.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_uppercase();
            result.entry(section.clone()).or_default();
        } else if !line.is_empty() && !line.starts_with(';') && !line.starts_with('#') {
            if let Some((key, value)) = line.split_once(['=',':']).filter(|_|!section.is_empty()) {
                result.entry(section.clone()).or_default().insert(key.trim().to_lowercase(), value.trim().replace("%%","%"));
            } else { return Err(format!("第 {} 行 INI 格式错误",i+1)) }
        }
    }
    Ok(result)
}

pub fn apply_values(config: &mut Config, values: &HashMap<String, String>) -> Result<(), String> {
    macro_rules! int { ($field:ident) => { if let Some(v) = values.get(stringify!($field)) { config.$field = v.parse().map_err(|_| format!("{} 不是整数", stringify!($field)))?; } }; }
    macro_rules! float { ($field:ident) => { if let Some(v) = values.get(stringify!($field)) { config.$field = v.parse().map_err(|_| format!("{} 不是浮点数", stringify!($field)))?; } }; }
    macro_rules! boolean { ($field:ident) => { if let Some(v) = values.get(stringify!($field)) { config.$field = parse_bool(v).ok_or_else(|| format!("{} 不是布尔值", stringify!($field)))?; } }; }
    macro_rules! string { ($field:ident) => { if let Some(v) = values.get(stringify!($field)) { config.$field = v.clone(); } }; }
    int!(input_width); int!(input_height); int!(input_right_margin); int!(input_bottom_margin); int!(input_interval_time);
    int!(dialogue_lift_height); int!(wait_time_before_input); int!(crosshair_size); int!(shooting_top_wait_time);
    int!(shooting_wait_time); int!(shooting_bottom_wait_time); int!(shooting_mouse_move_distance); int!(equipment_window_size);
    float!(screenshot_left); float!(screenshot_top); float!(screenshot_width); float!(screenshot_height);
    float!(equipment_left); float!(equipment_top); float!(equipment_width); float!(equipment_height);
    boolean!(input_before_enter); boolean!(input_after_enter); boolean!(show_crosshair); boolean!(admin_start);
    boolean!(nuclear_bomb_shooting_state); boolean!(summon_identify_state);
    string!(secret_id); string!(input_hotkey); string!(dialogue_translate_hotkey);
    string!(text_recognize_module); string!(window_type_limit); string!(customize_program_title); string!(text_color);
    string!(border_color); string!(steam_game_id); string!(input_method); string!(pounce_hotkey); string!(melee_attack_hotkey);
    string!(equipment_hotkey); string!(summon_hotkey); string!(summon_capture_hotkey); string!(equipment_key_type); string!(summon_equipment_key_type);
    // 方案一·输出时序试验：超出范围的数值直接夹到允许区间，避免手改 INI 写错导致程序无法启动。
    int!(summon_key_hold_ms); int!(summon_key_gap_ms);
    config.summon_key_hold_ms=config.summon_key_hold_ms.clamp(10,200); config.summon_key_gap_ms=config.summon_key_gap_ms.clamp(0,300);
    Ok(())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

pub fn default_texts() -> Vec<(String, String)> {
    [
        ("#FF2222", "╮(￣▽￣)╭"), ("#FF6600", "（⌒▽⌒）"), ("#FFCC00", "(╯°口°)╯(┴—┴"),
        ("#33CC33", "_(≧∇≦」∠)_"), ("#00CCFF", "(｀・ ω ・ ´)"), ("#6666FF", "(〜￣△￣)〜"),
        ("#CC66FF", "( ゜- ゜)つロ"), ("#ffe66d", "（/TДT)/"), ("#4ecdc4", "B站搜索绝地潜兵2中文输入和对话翻译"),
    ].into_iter().map(|(a, b)| (a.into(), b.into())).collect()
}

#[test]
fn user_environment_and_backup() {
    // 测试系统调用使用普通用户变量，不读取真实翻译密钥。
    assert!(user_environment_string("TEMP").is_some());
    assert!(user_environment_string("HD2_TEST_MISSING_USER_VALUE").is_none());
    let clean = strip_secret_key("\u{feff}SECRET_KEY: fixture\n  DeepSeek_API_Key = fixture\ninput_width=311");
    assert!(!clean.contains("fixture") && clean.contains("311"));
    let mut c = Config::default();
    c.validate_regions().unwrap();
    c.screenshot_width = 22.;
    assert!(c.validate_regions().is_err());
    c.screenshot_width = 21.;
    c.equipment_height = 0.;
    assert!(c.validate_regions().is_err());
}

#[test]
fn first_launch_initializes_translation() {
    let dir = std::env::temp_dir().join(format!("hd2-first-launch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("new.ini");
    let fixture = ["offline", "fixture"].join("-");
    let legacy_ini = format!("[CONFIG]\ninput_width=320\n{}=ignored", ["secret", "key"].join("_"));
    for data in [None, Some(String::new()), Some(legacy_ini)] {
        if let Some(data) = &data { fs::write(&path, data).unwrap(); }
        let (config, texts) = load_with_key(&path, || Some(fixture.clone())).unwrap();
        assert!(config.secret_key == fixture);
        assert!(config.values().iter().all(|(_,v)|v != &fixture));
        assert_eq!(config.input_width, if data.as_ref().is_some_and(|s| !s.is_empty()) { 320 } else { 300 });
        assert_eq!(texts.len(), 9);
        assert!(load_with_key(&path, || None).unwrap().0.secret_key.is_empty());
        assert_eq!(path.exists(), data.is_some());
    }
    let (config, texts) = load_with_key(&path, || Some(fixture.clone())).unwrap();
    save(&path, &config, &texts).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains(&fixture));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn save_rejects_unreadable_config_and_allows_retry() {
    let dir = std::env::temp_dir().join(format!("hd2-retry-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.ini");
    let edited = Config { input_width: 401, ..Config::default() };
    let presets = default_texts();
    assert!(save_if_changed(&dir, &edited, &presets).is_err());
    for bad in [b"[CONFIG".as_slice(), b"[CONFIG]\ninput_width=no", &[0xff]] {
        fs::write(&path, bad).unwrap();
        assert!(save_if_changed(&path, &edited, &presets).unwrap_err().contains("未保存"));
        assert_eq!(fs::read(&path).unwrap(), bad);
    }
    fs::write(&path, "[CONFIG]\ninput_width=300").unwrap();
    assert!(save_if_changed(&path, &edited, &presets).unwrap());
    assert_eq!(load_with_key(&path, || None).unwrap().0.input_width, 401);
    assert!(!save_if_changed(&path, &edited, &presets).unwrap());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_ocr_uses_local_engine() {
    let dir=std::env::temp_dir().join(format!("hd2-local-ocr-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path=dir.join("fixture.ini");
    fs::write(&path,"[CONFIG]\ntext_recognize_module=tencent_ocr\ninput_width=321").unwrap();
    let (c,_)=load_with_key(&path,||None).unwrap();
    assert_eq!(c.text_recognize_module,"rapid_ocr");
    assert_eq!(c.input_width,321);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ini_roundtrip(){
    let dir=std::env::temp_dir().join(format!("hd2-ini-test-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();let path=dir.join("old.ini");
    fs::write(&path,"\u{feff}[CONFIG]\ninput_width = 322\nunknown = 2\nadmin_start = yes\ntext_recognize_module = windows_ocr\n[TEXT_CONFIG]\ntext-1 = 100%% 测试\ncolor-2 = \n").unwrap();
    let (c,t)=load_with_key(&path,||None).unwrap();assert_eq!(c.input_width,322);assert!(c.admin_start);assert_eq!(c.text_recognize_module,"windows_ocr");assert_eq!(t[0].1,"100% 测试");assert!(t[1].0.is_empty());
    let time=std::time::Instant::now();save(&path,&c,&t).unwrap();assert!(load_with_key(&path,||None).unwrap()==(c,t));println!("INI save+reload {:?}",time.elapsed());
    fs::write(&path,"[CONFIG]\nscreenshot_width=NaN").unwrap();assert!(load_with_key(&path,||None).is_err());fs::remove_dir_all(dir).unwrap();
}

#[test]
fn capture_hotkey_defaults_and_roundtrip(){
    // 方案一新增：旧 INI 没有 summon_capture_hotkey 时取默认 "_"；保存后写回 INI；空值校验失败。
    let dir=std::env::temp_dir().join(format!("hd2-capture-ini-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();let path=dir.join("old.ini");
    fs::write(&path,"[CONFIG]\nsummon_hotkey = `\n").unwrap();
    let (c,t)=load_with_key(&path,||None).unwrap();
    assert_eq!(c.summon_capture_hotkey,"_");assert_eq!(c.summon_hotkey,"`");
    assert_eq!(crate::input::hotkey(&c.summon_capture_hotkey),Some((4,189))); // MOD_SHIFT=4, VK_OEM_MINUS=189
    let mut c2=c.clone();c2.summon_capture_hotkey="f8".into();save(&path,&c2,&t).unwrap();
    let text=fs::read_to_string(&path).unwrap();assert!(text.contains("summon_capture_hotkey = f8"),"{text}");
    let (c3,_)=load_with_key(&path,||None).unwrap();assert_eq!(c3.summon_capture_hotkey,"f8");
    assert!(Config{summon_capture_hotkey:"  ".into(),..Config::default()}.validate().is_err());
    assert!(Config::default().validate().is_ok());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn key_timing_defaults_and_roundtrip(){
    // 方案一·输出时序试验：旧 INI 没有 summon_key_hold_ms / summon_key_gap_ms 时取默认 30/10（与原发键时序一致）；
    // 写入后能读回并原样保存；超出范围的值夹到允许区间；非整数仍报错。
    let dir=std::env::temp_dir().join(format!("hd2-timing-ini-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();let path=dir.join("old.ini");
    fs::write(&path,"[CONFIG]\nsummon_hotkey = `\n").unwrap();
    let (c,t)=load_with_key(&path,||None).unwrap();
    assert_eq!((c.summon_key_hold_ms,c.summon_key_gap_ms),(30,10));
    let mut c2=c.clone();c2.summon_key_hold_ms=55;c2.summon_key_gap_ms=35;save(&path,&c2,&t).unwrap();
    let text=fs::read_to_string(&path).unwrap();assert!(text.contains("summon_key_hold_ms = 55")&&text.contains("summon_key_gap_ms = 35"),"{text}");
    let (c3,_)=load_with_key(&path,||None).unwrap();assert_eq!((c3.summon_key_hold_ms,c3.summon_key_gap_ms),(55,35));
    fs::write(&path,"[CONFIG]\nsummon_key_hold_ms = 999\nsummon_key_gap_ms = -5\n").unwrap();
    let (c4,_)=load_with_key(&path,||None).unwrap();assert_eq!((c4.summon_key_hold_ms,c4.summon_key_gap_ms),(200,0));
    fs::write(&path,"[CONFIG]\nsummon_key_hold_ms = 30.5\n").unwrap();assert!(load_with_key(&path,||None).is_err());
    assert!(Config::default().validate().is_ok());
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn preset_sections_roundtrip() {
    let dir=std::env::temp_dir().join(format!("hd2-preset-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path=dir.join("fixture.ini");
    fs::write(&path,"[CONFIG]\ninput_width=425\n[TEXT_CONFIG]\ncolor-1=\ntext-1=\ntext-9=keep").unwrap();
    let (edited,presets)=load_with_key(&path,||None).unwrap();
    assert_eq!(presets[0],(String::new(),String::new()));
    assert_eq!(presets[1],default_texts()[1]);
    save(&path,&Config::default(),&presets).unwrap();
    let (main,kept)=load_with_key(&path,||None).unwrap();
    assert_eq!(main.input_width,300);
    assert_eq!(presets,kept);
    save(&path,&edited,&default_texts()).unwrap();
    let (kept,reset)=load_with_key(&path,||None).unwrap();
    assert_eq!(kept.input_width,425);
    assert_eq!(reset,default_texts());
    fs::remove_dir_all(dir).unwrap();
}
