use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc::{sync_channel, Receiver, SyncSender, TrySendError}, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::SystemInformation::GetLocalTime,
};

const MAX_FILE_SIZE: u64 = 1024 * 1024;
const MAX_HISTORY: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }
}

enum Command {
    Record(String),
    Flush(SyncSender<()>),
}

struct Global {
    sender: Mutex<Option<SyncSender<Command>>>,
}

static GLOBAL: OnceLock<Global> = OnceLock::new();

fn global() -> &'static Global {
    GLOBAL.get_or_init(|| Global { sender: Mutex::new(None) })
}

pub struct Logger {
    sender: Option<SyncSender<Command>>,
    worker: Option<JoinHandle<()>>,
}

impl Logger {
    fn new(path: PathBuf) -> Self {
        let (sender, receiver) = sync_channel(1024);
        let worker = thread::Builder::new()
            .name("hd2-log-writer".into())
            .spawn(move || writer_loop(path, receiver))
            .ok();
        Self { sender: Some(sender), worker }
    }

    /// 仅单测直接调用；程序运行时通过全局函数写入、由 Drop 落盘。
    #[cfg(test)]
    pub fn record(&self, level: Level, tag: &str, message: &str) {
        let Some(sender) = &self.sender else { return };
        let line = format_line(level, tag, message);
        let _ = sender.try_send(Command::Record(line));
    }

    /// 仅单测显式调用以同步等待落盘；程序内由 Drop 完成同样的 flush 与线程回收。
    #[cfg(test)]
    pub fn shutdown(mut self) {
        clear_global();
        let Some(sender) = self.sender.take() else { return };
        if self.worker.is_some() {
            let (done, finished) = sync_channel(0);
            if sender.send(Command::Flush(done)).is_ok() {
                let _ = finished.recv();
            }
        }
        drop(sender);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        let Some(sender) = self.sender.take() else { return };
        clear_global();
        if self.worker.is_some() {
            let (done, finished) = sync_channel(0);
            if sender.send(Command::Flush(done)).is_ok() {
                let _ = finished.recv();
            }
        }
        drop(sender);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn init() -> Logger {
    init_at(log_path())
}

pub fn init_at(path: PathBuf) -> Logger {
    let logger = Logger::new(path);
    if let Some(sender) = &logger.sender {
        if let Ok(mut current) = global().sender.lock() {
            *current = Some(sender.clone());
        }
    }
    logger
}

pub fn log_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|profile| PathBuf::from(profile).join("AppData").join("Roaming"))
        })
        .unwrap_or_else(|| PathBuf::from("AppData").join("Roaming"));
    base.join("HD2Rust").join("app.log")
}

pub fn error(tag: &str, message: &str) {
    write_global(Level::Error, tag, message);
}

pub fn warn(tag: &str, message: &str) {
    write_global(Level::Warn, tag, message);
}

pub fn info(tag: &str, message: &str) {
    write_global(Level::Info, tag, message);
}

pub fn debug(tag: &str, message: &str) {
    write_global(Level::Debug, tag, message);
}

fn write_global(level: Level, tag: &str, message: &str) {
    let sender = global().sender.lock().ok().and_then(|current| current.clone());
    let Some(sender) = sender else { return };
    let line = format_line(level, tag, message);
    match sender.try_send(Command::Record(line)) {
        Ok(()) | Err(TrySendError::Disconnected(_)) => (),
        Err(TrySendError::Full(_)) => (),
    }
}

fn clear_global() {
    if let Ok(mut current) = global().sender.lock() {
        *current = None;
    }
}

fn format_line(level: Level, tag: &str, message: &str) -> String {
    format!("{} [{}] [{}] {}\n", timestamp(), level.as_str(), sanitize_tag(tag), sanitize(message))
}

fn timestamp() -> String {
    let mut local = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    unsafe { GetLocalTime(&mut local); }
    if local.wYear != 0 {
        return format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond, local.wMilliseconds
        );
    }
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |duration| duration.as_millis());
    format!("1970-01-01 00:00:00.{:03}", millis % 1000)
}

fn sanitize_tag(tag: &str) -> String {
    tag.chars().filter(|c| !c.is_control()).collect()
}

pub fn sanitize(message: &str) -> String {
    let mut value: String = message.chars().map(|c| if c == '\r' || c == '\n' { ' ' } else { c }).collect();
    for marker in [
        "authorization:", "bearer ", "api_key=", "api-key=", "secret_key=", "deepseek_api_key=",
        "access_token=", "token=", "?key=", "&key=",
    ] {
        redact_after_marker(&mut value, marker);
    }
    value
}

fn redact_after_marker(value: &mut String, marker: &str) {
    // 同一标记在一条日志里可能出现多次：逐次替换，直到不再出现。
    let mut from = 0usize;
    loop {
        let lower = value[from..].to_ascii_lowercase();
        let Some(relative) = lower.find(marker) else { return };
        let value_start = from + relative + marker.len();
        let end = value[value_start..]
            .find(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | '&' | ')'))
            .map_or(value.len(), |offset| value_start + offset);
        value.replace_range(value_start..end, "[REDACTED]");
        from = value_start + "[REDACTED]".len();
    }
}

pub fn error_category(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if lower.contains("取消") || lower.contains("cancel") { "取消" }
    else if lower.contains("超时") || lower.contains("timeout") { "超时" }
    else if lower.contains("启动") || lower.contains("start") { "启动" }
    else if lower.contains("进程") || lower.contains("process") { "进程" }
    else if lower.contains("格式") || lower.contains("format") { "格式" }
    else if lower.contains("连接") || lower.contains("connect") || lower.contains("网络") { "连接" }
    else if lower.contains("401") || lower.contains("402") || lower.contains("429") || lower.contains("http") { "接口" }
    else if lower.contains("密钥") || lower.contains("key") || lower.contains("auth") { "认证" }
    else { "未知" }
}

fn writer_loop(path: PathBuf, receiver: Receiver<Command>) {
    let mut file = None;
    let mut size = 0u64;
    while let Ok(command) = receiver.recv() {
        match command {
            Command::Record(line) => write_record(&path, &mut file, &mut size, line.as_bytes()),
            Command::Flush(done) => {
                if let Some(current) = file.as_mut() { let _ = current.flush(); }
                let _ = done.send(());
            }
        }
    }
    if let Some(current) = file.as_mut() { let _ = current.flush(); }
}

fn write_record(path: &Path, file: &mut Option<File>, size: &mut u64, line: &[u8]) {
    if line.len() as u64 > MAX_FILE_SIZE {
        return;
    }
    if !open_file(path, file, size) { return; }
    if *size > 0 && *size + line.len() as u64 > MAX_FILE_SIZE {
        *file = None;
        rotate(path);
        if !open_file(path, file, size) { return; }
    }
    let Some(current) = file.as_mut() else { return };
    if current.write_all(line).is_ok() {
        *size += line.len() as u64;
    } else {
        *file = None;
        *size = 0;
    }
}

fn open_file(path: &Path, file: &mut Option<File>, size: &mut u64) -> bool {
    if file.is_some() { return true; }
    let Some(parent) = path.parent() else { return false };
    if fs::create_dir_all(parent).is_err() { return false; }
    let existing_size = fs::metadata(path).map(|metadata| metadata.len()).unwrap_or(0);
    if existing_size >= MAX_FILE_SIZE {
        rotate(path);
    }
    let Ok(current) = OpenOptions::new().create(true).append(true).open(path) else { return false };
    *size = current.metadata().map(|metadata| metadata.len()).unwrap_or(0);
    *file = Some(current);
    true
}

fn rotate(path: &Path) {
    let history = |index: u8| path.with_file_name(format!("app.log.{index}"));
    let _ = fs::remove_file(history(MAX_HISTORY));
    for index in (1..MAX_HISTORY).rev() {
        let _ = fs::rename(history(index), history(index + 1));
    }
    let _ = fs::rename(path, history(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_path(name: &str) -> PathBuf {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("hd2-log-{name}-{}-{stamp}", std::process::id())).join("app.log")
    }

    #[test]
    fn format_and_levels() {
        let line = format_line(Level::Error, "OCR", "失败");
        assert!(line.starts_with("20"));
        assert!(line.contains(" [ERROR] [OCR] 失败\n"));
        assert_eq!(Level::Warn.as_str(), "WARN");
        assert_eq!(Level::Info.as_str(), "INFO");
        assert_eq!(Level::Debug.as_str(), "DEBUG");
        assert!(line.len() >= 30);
    }

    #[test]
    fn sanitize_redacts_fake_credentials() {
        let fake = "fixture-api-key-123";
        let line = sanitize(&format!("Authorization: Bearer {fake}; api_key={fake}&keep=yes"));
        assert!(!line.contains(fake));
        assert!(line.contains("[REDACTED]"));
        // 同一标记出现多次时全部替换，且不误伤后续非敏感字段。
        let repeated = sanitize(&format!("token={fake} then token={fake} keep=yes; Bearer {fake} bearer {fake}"));
        assert!(!repeated.contains(fake), "重复标记未完全脱敏: {repeated}");
        assert_eq!(repeated.matches("[REDACTED]").count(), 4);
        assert!(repeated.contains("keep=yes"));
        assert_eq!(sanitize("一行\n两行"), "一行 两行");
        // 经完整 Logger 落盘后，文件中同样不出现假密钥。
        let path = temp_path("redact");
        let logger = Logger::new(path.clone());
        let fake2 = "fixture-secret-token-456";
        logger.record(Level::Info, "翻译", &format!("token={fake2} Authorization: Bearer {fake2}"));
        logger.shutdown();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(fake2), "日志文件泄漏假密钥: {text}");
        assert!(text.contains("[REDACTED]"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rotation_keeps_three_history_files() {
        let path = temp_path("rotation");
        let logger = Logger::new(path.clone());
        for _ in 0..240 { logger.record(Level::Info, "TEST", &"x".repeat(20_000)); }
        logger.shutdown();
        assert!(path.is_file());
        assert!(path.with_file_name("app.log.1").is_file());
        assert!(path.with_file_name("app.log.2").is_file());
        assert!(path.with_file_name("app.log.3").is_file());
        assert!(!path.with_file_name("app.log.4").exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn shutdown_flushes_queued_records() {
        let path = temp_path("flush");
        let logger = Logger::new(path.clone());
        logger.record(Level::Info, "TEST", "flush marker");
        logger.shutdown();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("flush marker"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn write_failure_does_not_panic() {
        let root = std::env::temp_dir().join(format!("hd2-log-failure-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let blocker = root.join("blocker");
        fs::write(&blocker, "file").unwrap();
        let logger = Logger::new(blocker.join("app.log"));
        logger.record(Level::Error, "TEST", "discarded");
        logger.shutdown();
        let _ = fs::remove_dir_all(root);
    }
}
