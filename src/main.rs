#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod hooks;
mod http;
mod game;
mod vision;
mod settings;
mod perf;
mod config;
mod input;
mod ocr;
mod log;
mod translation;
mod win;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("程序启动失败: {error}");
        if !std::env::args().any(|s|matches!(s.as_str(),"--bench-ui"|"--bench-load")) {
            win::message_box("启动失败", &error);
        }
        std::process::exit(1);
    }
}
