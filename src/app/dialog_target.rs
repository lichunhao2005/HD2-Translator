use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub(super) struct DialogTarget {
    hwnd: usize,
    pid: u32,
    area: Area,
    title: Option<String>,
    fullscreen: bool,
    cancelled: AtomicBool,
    #[cfg(test)]
    smoke: bool,
}

fn permitted(c: &Config, game: bool, title: &str) -> bool {
    // 输入框的“无限制”不能授权对任意前台应用截图。
    match c.window_type_limit.as_str() {
        "window_type_customize" => {
            let keyword = c.customize_program_title.trim();
            !keyword.is_empty() && title.contains(keyword)
        }
        "window_type_full_screen" | "window_type_unlimited" => game,
        _ => false,
    }
}

pub(crate) fn game_process(pid: u32) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        ok != 0
            && String::from_utf16_lossy(&buf[..len as usize])
                .rsplit('\\')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("helldivers2.exe"))
    }
}

fn contains((x, y, w, h): Area, (left, top, width, height): Area) -> bool {
    width > 0
        && height > 0
        && left >= x
        && top >= y
        && i64::from(left) + i64::from(width) <= i64::from(x) + i64::from(w)
        && i64::from(top) + i64::from(height) <= i64::from(y) + i64::from(h)
}

impl DialogTarget {
    pub(super) fn new(hwnd: usize, c: &Config) -> Option<Self> {
        let mut pid = 0;
        if hwnd == 0 || unsafe { GetWindowThreadProcessId(hwnd as _, &mut pid) } == 0 {
            return None;
        }
        #[cfg(test)]
        let smoke = smoke::TARGET.get() == hwnd;
        #[cfg(not(test))]
        let smoke = false;
        let custom = c.window_type_limit == "window_type_customize";
        if !smoke
            && (pid == std::process::id()
                || !permitted(
                    c,
                    !custom && game_process(pid),
                    &read_window_text(hwnd as _),
                ))
        {
            return None;
        }
        let target = Self {
            hwnd,
            pid,
            area: ocr::region(c, false),
            title: custom.then(|| c.customize_program_title.trim().to_owned()),
            fullscreen: c.window_type_limit == "window_type_full_screen",
            cancelled: AtomicBool::new(false),
            #[cfg(test)]
            smoke,
        };
        target.matches().then_some(target)
    }

    fn matches(&self) -> bool {
        let h = self.hwnd as HWND;
        let mut pid = 0;
        unsafe {
            if GetWindowThreadProcessId(h, &mut pid) == 0
                || pid != self.pid
                || IsWindowVisible(h) == 0
                || IsIconic(h) != 0
            {
                return false;
            }
            #[cfg(test)]
            if self.smoke {
                return true;
            }
            if self
                .title
                .as_ref()
                .is_some_and(|s| !read_window_text(h).contains(s))
            {
                return false;
            }
            let mut origin = POINT { x: 0, y: 0 };
            let mut r: RECT = std::mem::zeroed();
            if GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut origin) == 0 {
                return false;
            }
            let client = (origin.x, origin.y, r.right, r.bottom);
            let (w, h) = screen();
            let primary = (0, 0, w, h);
            contains(primary, self.area)
                && contains(client, self.area)
                && (!self.fullscreen || contains(client, primary))
        }
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn check(&self, foreground: usize, matches: impl FnOnce() -> bool) -> bool {
        if foreground != self.hwnd || !matches() {
            self.cancel();
        }
        !self.cancelled.load(Ordering::Acquire)
    }

    pub(super) fn active(&self) -> bool {
        self.check(input::foreground(), || {
            self.matches() && input::foreground() == self.hwnd
        })
    }
}

#[test]
fn dialogue_policy_and_bounds() {
    let mut c = Config::default();
    assert!(!permitted(&c, false, "HELLDIVERS 2 - 浏览器"));
    assert!(permitted(&c, true, ""));
    c.window_type_limit = "window_type_full_screen".into();
    assert!(!permitted(&c, false, "全屏"));
    c.window_type_limit = "window_type_customize".into();
    assert!(!permitted(&c, true, ""));
    c.customize_program_title = "测试游戏".into();
    assert!(!permitted(&c, false, "文件资源管理器"));
    assert!(permitted(&c, false, "测试游戏 - 联机"));
    assert!(contains((0, 0, 1920, 1080), (1500, 700, 420, 380)));
    assert!(!contains((1920, 0, 1920, 1080), (1500, 700, 420, 380)));
    assert!(!contains((0, 0, 1920, 1080), (1500, 700, 421, 380)));
}

#[test]
fn dialogue_cancellation_is_sticky() {
    let target = || DialogTarget {
        hwnd: 1,
        pid: 1,
        area: (0, 0, 1, 1),
        title: None,
        fullscreen: false,
        cancelled: AtomicBool::new(false),
        smoke: false,
    };
    for reason in 0..3 {
        let t = target();
        assert!(t.check(1, || true));
        match reason {
            0 => t.cancel(),
            1 => assert!(!t.check(2, || true)),
            _ => assert!(!t.check(1, || false)),
        }
        assert!(!t.check(1, || true));
    }
}
