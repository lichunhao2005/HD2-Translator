use super::{windows_ocr, Line, RapidOcr, RgbImage};
use crate::log;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Backend {
    Rapid,
    Windows,
}
use Backend::*;

impl Backend {
    fn name(self) -> &'static str {
        match self {
            Rapid => "RapidOCR",
            Windows => "Windows OCR",
        }
    }
}

fn run(
    preferred: &str,
    active: impl Fn() -> bool,
    mut attempt: impl FnMut(Backend) -> Result<Vec<Line>, String>,
) -> Result<(Vec<Line>, Option<String>), String> {
    let order = match preferred {
        "rapid_ocr" => [Rapid, Windows],
        "windows_ocr" => [Windows, Rapid],
        _ => return Err("未知 OCR 引擎".into()),
    };
    let mut errors = Vec::new();
    for backend in order {
        if !active() {
            log::debug("OCR", "识别取消：对话已关闭或窗口失焦");
            return Err("对话已取消".into());
        }
        let started = Instant::now();
        let result = attempt(backend);
        let elapsed = started.elapsed().as_secs_f64();
        if !active() {
            log::debug("OCR", &format!("识别取消：对话已关闭或窗口失焦，耗时 {elapsed:.2} 秒"));
            return Err("对话已取消".into());
        }
        match result {
            // 空列表是有效结果，只有引擎错误才回退。
            Ok(lines) => {
                log::info("OCR", &format!("{} 识别完成，耗时 {elapsed:.2} 秒，行数：{}", backend.name(), lines.len()));
                let notice = errors
                    .first()
                    .map(|reason| format!("{reason}，已改用{}", backend.name()));
                if let Some(n) = &notice {
                    log::info("OCR", &format!("已回退到 {}，原因类别：{}", backend.name(), log::error_category(n)));
                }
                return Ok((lines, notice));
            }
            Err(e) => {
                log::warn("OCR", &format!("{} 识别失败，耗时 {elapsed:.2} 秒，错误类别：{}", backend.name(), log::error_category(&e)));
                errors.push(format!("{}：{e}", backend.name()));
            }
        }
    }
    Err(errors.join("；"))
}

pub fn recognize(
    rapid: &RapidOcr,
    image: &RgbImage,
    preferred: &str,
    active: impl Fn() -> bool,
) -> Result<(Vec<Line>, Option<String>), String> {
    run(preferred, &active, |backend| match backend {
        Rapid => rapid.recognize_image(image, &active),
        Windows => windows_ocr::recognize(image, &active),
    })
}

#[test]
fn local_fallback_order() {
    for (preferred, expected) in [
        ("rapid_ocr", vec![Rapid, Windows]),
        ("windows_ocr", vec![Windows, Rapid]),
    ] {
        let mut seen = Vec::new();
        let res = run(
            preferred,
            || true,
            |backend| {
                seen.push(backend);
                Err("不可用".into())
            },
        );
        assert!(res.is_err());
        assert_eq!(seen, expected);
    }
}

#[test]
fn empty_success_and_fallback_notice() {
    let mut calls = 0;
    let (lines, notice) = run(
        "rapid_ocr",
        || true,
        |b| {
            calls += 1;
            match b {
                Rapid => Err("缺少模型".into()),
                Windows => Ok(vec![]),
            }
        },
    )
    .unwrap();
    assert_eq!(calls, 2);
    assert!(lines.is_empty() && notice.unwrap().contains("Windows OCR"));
    let (_, notice) = run(
        "rapid_ocr",
        || true,
        |b| {
            assert_eq!(b, Rapid);
            Ok(vec![])
        },
    )
    .unwrap();
    assert!(notice.is_none());
}

#[test]
fn cancelled_attempt_stops_chain() {
    let active = std::cell::Cell::new(true);
    let res = run(
        "windows_ocr",
        || active.get(),
        |b| {
            assert_eq!(b, Windows);
            active.set(false);
            Err("模拟失焦".into())
        },
    );
    assert_eq!(res.err().unwrap(), "对话已取消");
}
