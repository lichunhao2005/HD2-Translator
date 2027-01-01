use super::{Area, Line};
use image::{imageops, GrayImage, RgbImage};
use std::time::{Duration, Instant};
use windows::{
    core::HSTRING,
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_future::AsyncStatus;

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn preprocess(image: &RgbImage, max: u32) -> Result<GrayImage, String> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 || max == 0 {
        return Err("Windows OCR 图片为空".into());
    }
    let mut gray = imageops::grayscale(image);
    // 深色聊天框的亮字转成深字，较小的截图放大后再识别。
    let sum: u64 = gray.as_raw().iter().map(|&v| u64::from(v)).sum();
    if sum < 128 * u64::from(w) * u64::from(h) {
        imageops::invert(&mut gray);
    }
    let scale = (max as f64 / w.max(h) as f64).min(if h < 400 { 2.0 } else { 1.0 });
    if scale == 1.0 {
        return Ok(gray);
    }
    let dim = |n| ((n as f64 * scale).round() as u32).clamp(1, max);
    Ok(imageops::resize(
        &gray,
        dim(w),
        dim(h),
        imageops::FilterType::Triangle,
    ))
}

fn line_area(
    words: impl Iterator<Item = (f32, f32, f32, f32)>,
    source: (u32, u32),
    scaled: (u32, u32),
) -> Option<Area> {
    let (mut left, mut top, mut right, mut bottom) = (scaled.0 as f32, scaled.1 as f32, 0f32, 0f32);
    for (x, y, w, h) in words {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + w);
        bottom = bottom.max(y + h);
    }
    let x = |v: f32| (v * source.0 as f32 / scaled.0 as f32).clamp(0., source.0 as f32);
    let y = |v: f32| (v * source.1 as f32 / scaled.1 as f32).clamp(0., source.1 as f32);
    let (l, t, r, b) = (
        x(left).floor() as i32,
        y(top).floor() as i32,
        x(right).ceil() as i32,
        y(bottom).ceil() as i32,
    );
    (l < r && t < b).then_some((l, t, r - l, b - t))
}

// 恢复 windows_image_ocr.py 中的标点与数字纠错。保留玩家名和英文中的大写 O。
fn normalize(text: &str) -> String {
    let mut chars:Vec<_>=text.trim().chars().map(|ch|match ch {
        '．'|'、'|'·'=>'.','，'=>',','：'=>':','〔'|'（'=>'(','〕'|'）'=>')',c=>c,
    }).collect();
    let start=chars.iter().position(|&c|c==':').map_or(0,|i|i+1);
    for word in chars[start..].split_mut(|c|!c.is_ascii_alphanumeric()) {
        if word.iter().any(char::is_ascii_digit) && word.iter().all(|c|c.is_ascii_digit() || matches!(c,'O'|'o')) {
            for c in word { if matches!(c,'O'|'o'){*c='0';} }
        }
    }
    chars.into_iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn windows_punctuation_and_numbers(){
    assert_eq!(normalize(" O2：  GO   2OO，〔OK〕· "),"O2: GO 200,(OK).");
}

pub fn recognize(image: &RgbImage, active: impl Fn() -> bool) -> Result<Vec<Line>, String> {
    if !active() {
        return Err("对话已取消".into());
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| "Windows OCR 初始化失败")?;
    let _apartment = Apartment;
    let engine = Language::CreateLanguage(&HSTRING::from("en-US"))
        .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
        .map_err(|_| "Windows OCR 不可用，请安装系统 OCR 语言包")?;
    let gray = preprocess(
        image,
        OcrEngine::MaxImageDimension().map_err(|_| "无法读取系统 OCR 尺寸限制")?,
    )?;
    let failed = |_: windows::core::Error| "Windows OCR 识别失败";
    let writer = DataWriter::new().map_err(failed)?;
    writer.WriteBytes(gray.as_raw()).map_err(failed)?;
    let bytes = writer.DetachBuffer().map_err(failed)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &bytes,
        BitmapPixelFormat::Gray8,
        gray.width() as i32,
        gray.height() as i32,
    )
    .map_err(failed)?;
    if !active() {
        return Err("对话已取消".into());
    }
    let operation = engine.RecognizeAsync(&bitmap).map_err(failed)?;
    let start = Instant::now();
    while operation.Status().map_err(failed)? == AsyncStatus::Started {
        if !active() || start.elapsed() >= Duration::from_secs(15) {
            let _ = operation.Cancel();
            return Err("Windows OCR 已取消或超时".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let result = operation.GetResults().map_err(failed)?;
    let mut rows = Vec::new();
    for line in result.Lines().map_err(failed)? {
        let text = line.Text().map_err(failed)?.to_string();
        if text.trim().is_empty() {
            continue;
        }
        let mut words = Vec::new();
        for word in line.Words().map_err(failed)? {
            let r = word.BoundingRect().map_err(failed)?;
            words.push((r.X, r.Y, r.Width, r.Height));
        }
        if let Some(rect) = line_area(words.into_iter(), image.dimensions(), gray.dimensions()) {
            rows.push(Line {
                text: normalize(&text),
                rect,
            });
        }
    }
    Ok(rows)
}

#[test]
fn preprocessing_and_coordinates() {
    let gray = preprocess(&RgbImage::new(200, 100), 300).unwrap();
    assert_eq!(gray.dimensions(), (300, 150));
    assert_eq!(gray[(0, 0)].0[0], 255);
    let words = [(4., 6., 20., 14.), (30., 4., 10., 12.)];
    assert_eq!(
        line_area(words.into_iter(), (100, 50), (200, 100)),
        Some((2, 2, 18, 8))
    );
    assert_eq!(line_area(std::iter::empty(), (100, 50), (200, 100)), None);
}

pub(super) fn synthetic_image() -> RgbImage {
    use windows_sys::Win32::Graphics::Gdi::*;
    let (w, h) = (480, 100);
    let mut image = RgbImage::new(w, h);
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        assert!(!dc.is_null());
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        assert!(!bitmap.is_null());
        let old = SelectObject(dc, bitmap);
        let font = crate::win::font(30, "Arial");
        let old_font = SelectObject(dc, font);
        SetBkColor(dc, 0);
        SetTextColor(dc, 0xffffff);
        let text: Vec<_> = "Alpha: Hunter".encode_utf16().collect();
        TextOutW(dc, 15, 20, text.as_ptr(), text.len() as i32);
        GdiFlush();
        for (pixel, src) in image.pixels_mut().zip(
            std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).chunks_exact(4),
        ) {
            pixel.0 = [src[2], src[1], src[0]];
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old);
        DeleteObject(font);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
    image
}

#[test]
#[ignore = "需要本机 Windows OCR 和语言包；仅使用内存生成的测试图"]
fn synthetic_system_ocr() {
    let lines = recognize(&synthetic_image(), || true).unwrap();
    assert!(lines
        .iter()
        .any(|l| l.text.replace(' ', "").to_lowercase().contains("hunter") && l.rect.2 > 0));
}
