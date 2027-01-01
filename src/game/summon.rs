//! 方案 A：只有手动截图请求能调用识别。松开时传递屏幕上所选图标绑定的方向。
use super::{selection, Game, Ui};
use crate::{config::Config, input, log, ocr, vision::List, win::screen};
use image::RgbImage;
use std::{
    sync::{atomic::{AtomicBool, Ordering}, mpsc},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const TIMEOUT: Duration = Duration::from_secs(10);
const OPEN_GUARD: Duration = Duration::from_millis(350);
const FRAME_GAP: Duration = Duration::from_millis(40);

#[derive(Default, PartialEq, Debug)]
pub(super) enum Refresh {
    #[default]
    Ready,
    Pending,
    Failed,
}

pub(super) struct Icon {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    pub sequence: Option<Vec<usize>>,
}

impl Icon {
    // 刷新时生成一次 DIB 像素，缓存不持有整张截图。不可用图标维持原来的扇区。
    pub(super) fn new(img: RgbImage, sequence: Option<Vec<usize>>) -> Self {
        let pixels = img.pixels().map(|p| {
            let [r, g, b] = p.0;
            if sequence.is_some() {
                u32::from_be_bytes([0, r, g, b])
            } else {
                let gray = ((r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1600) as u8;
                u32::from_be_bytes([0, gray, gray, gray])
            }
        }).collect();
        Self { width: img.width() as _, height: img.height() as _, pixels, sequence }
    }
}

type Choice = (usize, Vec<usize>);
type Frame = (RgbImage, i32);
type RefreshResult = Result<Vec<Icon>, String>;

pub(super) enum Action {
    Capture,
    Finish(Option<Choice>),
}

impl Game {
    pub fn request_capture(&mut self, source: usize, c: &Config) {
        if self.queue_capture(source) { self.render(c); }
    }

    fn queue_capture(&mut self, source: usize) -> bool {
        if source == 0 || source != self.target || self.refresh_state == Refresh::Pending {
            return false;
        }
        let Some(tx) = &self.tx else { return false };
        if tx.send(Action::Capture).is_err() { return false; }
        self.refresh_state = Refresh::Pending;
        true
    }

    // 识别和绘制通过 UI 消息交接，仅仍按住该次圆环键时才能替换缓存。
    fn install(&mut self, id: u64, foreground: usize, result: RefreshResult) -> bool {
        if self.serial != id || self.tx.is_none() || self.target != foreground
            || self.refresh_state != Refresh::Pending {
            return false;
        }
        match result {
            Ok(icons) => {
                let usable = icons.iter().filter(|i| i.sequence.is_some()).count();
                log::info("战备", &format!("手动缓存已更新：{} 个图标，{usable} 个可用", icons.len()));
                self.icons = icons;
                self.refresh_state = Refresh::Ready;
            }
            Err(reason) => {
                // 当前手势禁止沿用旧方向，允许保持按住并再次手动刷新。
                log::warn("战备", &format!("手动刷新失败：{reason}；保留原缓存，本次请重截"));
                self.refresh_state = Refresh::Failed;
            }
        }
        true
    }

    pub(super) fn cached_choice(&self, size: i32) -> Option<Choice> {
        if self.refresh_state != Refresh::Ready { return None; }
        let index = selection(self.offset, self.icons.len(), size)?;
        let Some(seq) = &self.icons[index].sequence else {
            log::info("战备", &format!("第 {} 行未确认，跳过方向键，请手动重截", index + 1));
            return None;
        };
        Some((index, seq.clone()))
    }
}

fn directions(seq: &[usize]) -> String {
    seq.iter().map(|&i| ['↓', '←', '↑', '→'][i]).collect()
}

fn recognize((first, height): Frame, (second, other_height): Frame) -> RefreshResult {
    if height != other_height || first.dimensions() != second.dimensions() {
        return Err("两帧尺寸或屏幕高度不同".into());
    }
    let a = List::find(&first).ok_or("第一帧未找到列表")?;
    let b = List::find(&second).ok_or("第二帧未找到列表")?;
    let images = a.icons(&first);
    if images.is_empty() || images.len() != a.count as usize {
        return Err("图标裁剪不完整".into());
    }

    // 第一帧决定扇区。只核对第二帧中同一位置的同一行，不拿旧缓存补缺失项。
    let mut report = Vec::with_capacity(images.len());
    let icons = images.into_iter().enumerate().map(|(i, img)| {
        let (sequence, note) = if !a.same_row(&b, i) {
            (None, "未对齐".to_string())
        } else {
            let left = a.sequence(&first, i, height);
            let right = b.sequence(&second, i, height);
            match (left, right) {
                (Some(x), Some(y)) if x.len() >= 3 && x == y => {
                    let note = directions(&x);
                    (Some(x), note)
                }
                (Some(x), Some(y)) if x != y => (None, format!("{}≠{}", directions(&x), directions(&y))),
                _ => (None, "缺失或少于3键".to_string()),
            }
        };
        report.push(format!("{}:{note}", i + 1));
        Icon::new(img, sequence)
    }).collect();
    log::info("战备", &format!("手动双帧：{} / {} 行，{}", a.count, b.count, report.join("，")));
    Ok(icons)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key { Press(u16), Release(u16), Tap(u16, i32) }

pub(super) fn run(c: &Config, target: usize, id: u64, ui: &Ui,
                  rx: mpsc::Receiver<Action>, cancelled: &AtomicBool) -> bool {
    let Some(k) = input::vk(&c.equipment_hotkey) else {
        log::warn("战备", "未执行：战备快捷键配置无效");
        return false;
    };
    if input::down(k) {
        log::warn("战备", "未执行：战备列表键当前处于按下状态");
        return false;
    }
    let _precision = input::Precise::new();
    session(c, k, rx, TIMEOUT,
        || !cancelled.load(Ordering::Acquire) && input::foreground() == target,
        || Ok((ocr::capture(ocr::region(c, true))?, screen().1)),
        |result| ui.send(move |a| {
            if a.game.install(id, input::foreground(), result) { a.game.render(&a.c); }
        }),
        |event| match event {
            Key::Press(k) => input::key(k, false),
            Key::Release(k) => input::key(k, true),
            Key::Tap(k, ms) => input::tap(k, ms),
        },
    )
}

// 一次只允许一个刷新请求。Pending 期间收到的下一条消息只可能是松开取消。
fn wait_held(rx: &mpsc::Receiver<Action>, until: Instant, active: &impl Fn() -> bool) -> bool {
    active() && matches!(rx.recv_timeout(until.saturating_duration_since(Instant::now())),
        Err(mpsc::RecvTimeoutError::Timeout)) && active()
}

#[allow(clippy::too_many_arguments)]
fn session(c: &Config, k: u16, rx: mpsc::Receiver<Action>, timeout: Duration,
           active: impl Fn() -> bool, mut capture: impl FnMut() -> Result<Frame, String>,
           mut publish: impl FnMut(RefreshResult), mut emit: impl FnMut(Key) -> bool) -> bool {
    use Key::*;
    let hold = c.equipment_key_type == "hold_down_key";
    let started = Instant::now();
    let opened = started + OPEN_GUARD;
    log::info("战备", &format!("开始（方案A·纯手动缓存），模式：{}", if hold {"按住"} else {"切换"}));
    if !active() || !emit(if hold { Press(k) } else { Tap(k, 50) }) {
        log::warn("战备", "未开始：窗口失焦或打开列表失败");
        return false;
    }
    let mut run = || {
        let mut deadline = Instant::now() + timeout;
        let (index, seq) = loop {
            if !active() { return false; }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                log::info("战备", "取消：等待手动截图或选择超时");
                return false;
            }
            match rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Action::Finish(None)) => {
                    log::info("战备", "取消：未选中可用的缓存方向");
                    return false;
                }
                Ok(Action::Capture) => {
                    if !wait_held(&rx, opened, &active) { return false; }
                    let result = match capture() {
                        Err(reason) => Err(reason),
                        Ok(first) => {
                            if !wait_held(&rx, Instant::now() + FRAME_GAP, &active) { return false; }
                            capture().and_then(|second| recognize(first, second))
                        }
                    };
                    if !active() { return false; }
                    publish(result);
                    deadline = Instant::now() + timeout;
                }
                Ok(Action::Finish(Some(choice))) => break choice,
            }
        };

        // 快速划选时只补足打开动画的剩余时间。松开后绝不截图、识别或更新缓存。
        while Instant::now() < opened {
            if !active() { return false; }
            thread::sleep(opened.saturating_duration_since(Instant::now()).min(Duration::from_millis(20)));
        }
        let keys = if c.summon_equipment_key_type == "wasd_keys" {
            [VK_S, VK_A, VK_W, VK_D]
        } else { [VK_DOWN, VK_LEFT, VK_UP, VK_RIGHT] };
        let dirs = directions(&seq);
        let (hold_ms, gap_ms) = (c.summon_key_hold_ms, c.summon_key_gap_ms);
        log::info("战备", &format!("缓存第 {} 行：{dirs}，按下 {hold_ms}ms，间隔 {gap_ms}ms", index + 1));
        let send_start = Instant::now();
        for (sent, &idx) in seq.iter().enumerate() {
            if !active() {
                log::info("战备", &format!("取消：失焦或已中止，已发送 {sent}/{}", seq.len()));
                return false;
            }
            if !emit(Tap(keys[idx], hold_ms)) {
                log::warn("战备", &format!("方向键发送失败，已发送 {sent}/{}", seq.len()));
                return false;
            }
            input::delay(gap_ms);
        }
        log::info("战备", &format!("缓存发送完成：{dirs}，共 {} 键，用时 {}ms", seq.len(), send_start.elapsed().as_millis()));
        input::delay(150);
        true
    };
    let success = run();
    // 按住模式始终松开；切换模式成功后由游戏关闭列表，取消且仍在前台才补点关闭。
    if hold { return emit(Release(k)) && success; }
    if !success && active() { emit(Tap(k, 50)); }
    success
}

#[cfg(test)]
mod tests;
