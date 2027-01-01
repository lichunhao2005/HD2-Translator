//! 只回放内存图片、记录按键事件；不接触桌面或游戏。
use super::*;
use crate::vision::equipment_image;
use std::cell::Cell;
use Key::*;

fn sample(offset: usize) -> Frame { (equipment_image(1080, offset), 1080) }

fn cd_scene() -> RgbImage {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/cd_region_288x486.png");
    image::open(path).unwrap().into_rgb8()
}

fn begin(g: &mut Game) -> mpsc::Receiver<Action> {
    let (tx, rx) = mpsc::channel();
    g.tx = Some(tx);
    g.serial += 1;
    g.target = 42;
    g.offset = (190, 190); // 四扇区的第 2 行
    rx
}

fn finish(g: &mut Game) {
    let tx = g.tx.take().unwrap();
    tx.send(Action::Finish(g.cached_choice(600))).unwrap();
    g.clear_gesture();
}

const HOLD_KEYS: [Key; 6] = [Press(VK_CONTROL), Tap(VK_DOWN, 30), Tap(VK_LEFT, 30),
    Tap(VK_UP, 30), Tap(VK_RIGHT, 30), Release(VK_CONTROL)];

#[test]
fn one_manual_request_two_frames_then_zero_across_sessions() {
    let mut g = Game::default();
    assert!(!g.queue_capture(42));
    let rx = begin(&mut g);
    assert!(!g.queue_capture(99));
    assert!(g.queue_capture(42));
    assert!(!g.queue_capture(42)); // 忽略进行中的重复请求
    let mut shots = Vec::new();
    let mut keys = Vec::new();
    let ok = session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || true,
        || { shots.push(Instant::now()); Ok(sample(0)) },
        |result| {
            assert!(g.install(1, 42, result));
            assert_eq!(g.icons.len(), 4);
            assert_eq!(g.cached_choice(600), Some((1, vec![0, 1, 2, 3])));
            finish(&mut g);
        },
        |e| { keys.push(e); true });
    assert!(ok);
    assert_eq!(keys, HOLD_KEYS);
    assert_eq!(shots.len(), 2);
    assert!(shots[1].duration_since(shots[0]) >= FRAME_GAP);

    let rx = begin(&mut g);
    finish(&mut g);
    keys.clear();
    let start = Instant::now();
    let ok = session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || true,
        || panic!("复用缓存时不应截图"), |_| panic!("复用缓存时不应识别"),
        |e| {
            if matches!(e, Tap(..)) { assert!(start.elapsed() >= OPEN_GUARD); }
            keys.push(e); true
        });
    assert!(ok);
    assert_eq!(keys, HOLD_KEYS);
}

#[test]
fn empty_cache_center_or_disabled_sector_cancels_without_capture() {
    let mut g = Game::default();
    for case in 0..3 {
        let rx = begin(&mut g);
        if case != 0 {
            g.icons = recognize(sample(0), sample(0)).unwrap();
            g.offset = if case == 1 { (0, 0) } else { (190, -190) };
        }
        assert!(g.cached_choice(600).is_none());
        finish(&mut g);
        let mut keys = Vec::new();
        assert!(!session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || true,
            || panic!("未按截图键"), |_| unreachable!(), |e| { keys.push(e); true }));
        assert_eq!(keys, [Press(VK_CONTROL), Release(VK_CONTROL)]);
    }
}

#[test]
fn invalid_rows_stay_in_place_and_do_not_reuse_previous_arrows() {
    let mut g = Game::default();
    let _rx = begin(&mut g);
    g.icons = recognize(sample(0), sample(0)).unwrap();
    assert!(g.cached_choice(600).is_some());
    assert!(g.queue_capture(42));
    assert!(g.cached_choice(600).is_none());
    assert!(g.install(1, 42, recognize(sample(0), sample(1))));
    assert!(g.cached_choice(600).is_none());
    assert_eq!(g.icons.len(), 4);
    let gray = &g.icons[1].pixels;
    assert!(gray.iter().any(|&p| p > 0));
    assert!(gray.iter().all(|p| { let [_, r, g, b] = p.to_be_bytes(); r == g && g == b }));

    let (mut short, h) = sample(0);
    for (x, _, p) in short.enumerate_pixels_mut() {
        if x >= 135 { *p = image::Rgb([0; 3]); }
    }
    assert_eq!(List::find(&short).unwrap().sequence(&short, 1, h).unwrap().len(), 2);
    let icons = recognize((short.clone(), h), (short, h)).unwrap();
    assert!(icons[1].sequence.is_none());
}

#[test]
fn cd_scene_keeps_seven_confirmed_rows_and_one_gray_slot() {
    let img = cd_scene();
    let icons = recognize((img.clone(), 1080), (img, 1080)).unwrap();
    assert_eq!(icons.len(), 8);
    assert!(icons[0].sequence.is_none());
    assert_eq!(icons.iter().filter(|i| i.sequence.is_some()).count(), 7);
    assert_eq!(icons[7].sequence.as_deref(), Some([0, 2, 3, 2, 1, 2].as_slice()));
}

#[test]
fn last_row_missing_or_shifted_does_not_block_other_rows() {
    let first = cd_scene();
    let seven = RgbImage::from_fn(first.width(), first.height(), |x, y| {
        if y < 348 { first[(x, y)] } else { image::Rgb([0; 3]) }
    });
    assert_eq!(List::find(&seven).unwrap().count, 7);
    // 复现实测样本末行底边上移 1px 时，拟合行顶最大偏差 8px 的情况。
    let mut shifted = first.clone();
    for y in 380..390 { for x in 14..58 { shifted[(x, y)] = first[(x, y + 1)]; } }
    assert_eq!(List::find(&shifted).unwrap().count, 8);
    for second in [seven, shifted] {
        let icons = recognize((first.clone(), 1080), (second, 1080)).unwrap();
        assert_eq!(icons.len(), 8);
        assert_eq!(icons[1].sequence.as_deref(), Some([2, 0, 3, 2].as_slice()));
        assert!(icons[7].sequence.is_none());
    }
}

#[test]
fn bad_frame_or_changed_dimensions_cannot_rebuild_cache() {
    let blank = (RgbImage::new(240, 210), 1080);
    assert!(recognize(blank.clone(), sample(0)).is_err());
    assert!(recognize(sample(0), blank).is_err());
    assert!(recognize(sample(0), (sample(0).0, 1440)).is_err());
    assert!(recognize(sample(0), (cd_scene(), 1080)).is_err());
}

#[test]
fn refresh_failure_disarms_old_choice_then_retry_updates_it() {
    let mut g = Game::default();
    g.icons = recognize(sample(0), sample(0)).unwrap();
    let rx = begin(&mut g);
    assert!(g.queue_capture(42));
    let mut frames = [Ok(sample(0)), Err("第二帧失败".into()), Ok(sample(1)), Ok(sample(1))].into_iter();
    let mut keys = Vec::new();
    let mut attempts = 0;
    assert!(session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || true,
        || frames.next().expect("额外截图"),
        |result| {
            attempts += 1;
            assert!(g.install(1, 42, result));
            if attempts == 1 {
                assert_eq!(g.refresh_state, Refresh::Failed);
                assert!(g.cached_choice(600).is_none());
                assert_eq!(g.icons[1].sequence, Some(vec![0, 1, 2, 3]));
                assert!(g.queue_capture(42));
            } else {
                assert_eq!(g.cached_choice(600), Some((1, vec![1, 2, 3, 0])));
                finish(&mut g);
            }
        }, |e| { keys.push(e); true }));
    assert_eq!(attempts, 2);
    assert_eq!(frames.len(), 0);
    assert_eq!(keys, [Press(VK_CONTROL), Tap(VK_LEFT, 30), Tap(VK_UP, 30),
        Tap(VK_RIGHT, 30), Tap(VK_DOWN, 30), Release(VK_CONTROL)]);
}

#[test]
fn release_during_refresh_or_late_callback_cannot_send_or_replace_cache() {
    let mut g = Game::default();
    g.icons = recognize(sample(0), sample(0)).unwrap();
    let rx = begin(&mut g);
    assert!(g.queue_capture(42));
    let mut keys = Vec::new();
    let mut shots = 0;
    assert!(!session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || true,
        || { shots += 1; finish(&mut g); Ok(sample(1)) },
        |_| panic!("松开后不得更新缓存"), |e| { keys.push(e); true }));
    assert_eq!(shots, 1);
    assert_eq!(keys, [Press(VK_CONTROL), Release(VK_CONTROL)]);
    assert!(!g.install(1, 42, recognize(sample(1), sample(1))));
    let _next = begin(&mut g);
    assert!(g.queue_capture(42));
    assert!(!g.install(1, 42, recognize(sample(1), sample(1))));
    assert!(!g.install(2, 99, recognize(sample(1), sample(1))));
    assert_eq!(g.icons[1].sequence, Some(vec![0, 1, 2, 3]));
}

#[test]
fn timeout_disconnect_and_loss_of_focus_release_list_key() {
    for case in 0..3 {
        let (tx, rx) = mpsc::channel();
        if case == 1 { drop(tx); }
        let mut keys = Vec::new();
        let active = Cell::new(true);
        assert!(!session(&Config::default(), VK_CONTROL, rx, Duration::from_millis(20),
            || active.get(), || panic!("未按截图键"), |_| unreachable!(), |e| {
                keys.push(e);
                if case == 2 { active.set(false); }
                true
            }));
        assert_eq!(keys, [Press(VK_CONTROL), Release(VK_CONTROL)]);
    }
}

#[test]
fn toggle_wasd_and_timing_use_settings() {
    let c = Config { equipment_key_type: "press_down_key".into(),
        summon_equipment_key_type: "wasd_keys".into(), summon_key_hold_ms: 55,
        summon_key_gap_ms: 0, ..Config::default() };
    for send in [true, false] {
        let (tx, rx) = mpsc::channel();
        tx.send(Action::Finish(send.then(|| (1, vec![0, 1, 2, 3])))).unwrap();
        let mut keys = Vec::new();
        assert_eq!(session(&c, VK_CONTROL, rx, TIMEOUT, || true,
            || panic!("未按截图键"), |_| unreachable!(), |e| { keys.push(e); true }), send);
        if send {
            assert_eq!(keys, [Tap(VK_CONTROL, 50), Tap(VK_S, 55), Tap(VK_A, 55), Tap(VK_W, 55), Tap(VK_D, 55)]);
        } else {
            assert_eq!(keys, [Tap(VK_CONTROL, 50), Tap(VK_CONTROL, 50)]);
        }
    }
}

#[test]
fn focus_loss_mid_sequence_stops_remaining_keys() {
    let (tx, rx) = mpsc::channel();
    tx.send(Action::Finish(Some((1, vec![0, 1, 2, 3])))).unwrap();
    let active = Cell::new(true);
    let mut keys = Vec::new();
    assert!(!session(&Config::default(), VK_CONTROL, rx, TIMEOUT, || active.get(),
        || panic!("未按截图键"), |_| unreachable!(), |e| {
            keys.push(e);
            if matches!(e, Tap(..)) { active.set(false); }
            true
        }));
    assert_eq!(keys, [Press(VK_CONTROL), Tap(VK_DOWN, 30), Release(VK_CONTROL)]);
}
