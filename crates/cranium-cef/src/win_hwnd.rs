use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use cranium_core::SwipeDirection;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_AND, RGN_DIFF,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DestroyWindow, IsWindow, SetParent, SetWindowPos, SetWindowsHookExW,
    ShowWindow, HHOOK, MSG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, WH_GETMESSAGE, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_XBUTTONDOWN,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildHwndLayout {
    pub hwnd: isize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub visible: bool,
    pub corner_radius_px: i32,
    pub round_top: bool,
    /// Optional local-coordinate cutout rects `[left, top, right, bottom, corner_radius_px]`
    /// subtracted via `RGN_DIFF` so overlays render above live Chromium without hiding the webpage.
    pub exclude_rects: Vec<[i32; 5]>,
}

/// Applies child CEF `HWND` bounds and visibility using `SetWindowPos` (must run on
/// the thread owning the child windows—CEF's `ThreadId::UI`—so Windows never drops
/// cross-thread `DeferWindowPos` batches).
pub fn apply_child_layouts_sync(layouts: &[ChildHwndLayout]) {
    if layouts.is_empty() {
        return;
    }
    unsafe {
        for item in layouts {
            let hwnd = item.hwnd as HWND;
            if hwnd.is_null() || IsWindow(hwnd) == 0 {
                continue;
            }
            if !item.visible || item.width <= 0 || item.height <= 0 {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_HIDEWINDOW,
                );
            } else {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    item.x,
                    item.y,
                    item.width,
                    item.height,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let r = item.corner_radius_px.max(0);
                let has_exclusions = !item.exclude_rects.is_empty();
                if (r > 0 && item.width > r * 2 && item.height > r * 2) || has_exclusions {
                    let base_rgn = if r > 0 && item.width > r * 2 && item.height > r * 2 {
                        let diam = r * 2;
                        let top_offset = if item.round_top { 0 } else { -r };
                        let rgn = CreateRoundRectRgn(
                            0,
                            top_offset,
                            item.width,
                            item.height,
                            diam,
                            diam,
                        );
                        if !rgn.is_null() && !item.round_top {
                            let clip = CreateRectRgn(0, 0, item.width, item.height);
                            if !clip.is_null() {
                                CombineRgn(rgn, rgn, clip, RGN_AND);
                                DeleteObject(clip as _);
                            }
                        }
                        rgn
                    } else {
                        CreateRectRgn(0, 0, item.width, item.height)
                    };
                    if !base_rgn.is_null() {
                        for &[el, et, er, eb, er_rad] in &item.exclude_rects {
                            if er <= el || eb <= et {
                                continue;
                            }
                            let ex = if er_rad > 0 {
                                CreateRoundRectRgn(el, et, er, eb, er_rad * 2, er_rad * 2)
                            } else {
                                CreateRectRgn(el, et, er, eb)
                            };
                            if !ex.is_null() {
                                CombineRgn(base_rgn, base_rgn, ex, RGN_DIFF);
                                DeleteObject(ex as _);
                            }
                        }
                        if SetWindowRgn(hwnd, base_rgn, 1) == 0 {
                            DeleteObject(base_rgn as _);
                        } else if let Ok(mut g) = HWNDS_WITH_RGN.get_or_init(|| Mutex::new(Vec::new())).lock() {
                            if !g.contains(&item.hwnd) {
                                g.push(item.hwnd);
                            }
                        }
                    }
                } else if let Ok(mut g) = HWNDS_WITH_RGN.get_or_init(|| Mutex::new(Vec::new())).lock() {
                    if let Some(pos) = g.iter().position(|&h| h == item.hwnd) {
                        g.remove(pos);
                        SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
                    }
                }
            }
        }
    }
}

static HWNDS_WITH_RGN: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();

/// Safely destroys a child Chromium `HWND` without closing the parent host window.
pub fn destroy_child_browser_hwnd(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    unsafe {
        if IsWindow(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
            SetParent(hwnd, std::ptr::null_mut());
            DestroyWindow(hwnd);
        }
    }
}

static H_WHEEL_ACCUM: AtomicI32 = AtomicI32::new(0);
static SIDEBAR_DELTA_ACCUM: AtomicI32 = AtomicI32::new(0);
static PENDING_NAV_DIR: AtomicI32 = AtomicI32::new(0); // -1 = Back, 1 = Forward
static LAST_SWIPE_INSTANT: OnceLock<Mutex<Instant>> = OnceLock::new();
static SWIPE_COOLDOWN_UNTIL: OnceLock<Mutex<Instant>> = OnceLock::new();
static CEF_HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static mut CEF_GETMSG_HOOK: HHOOK = std::ptr::null_mut();

pub fn take_sidebar_hwheel_delta() -> i32 {
    SIDEBAR_DELTA_ACCUM.swap(0, Ordering::Relaxed)
}

pub fn clear_hwheel_accum() {
    H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
    SIDEBAR_DELTA_ACCUM.store(0, Ordering::Relaxed);
}

pub fn record_hwheel(delta: i32) {
    if delta == 0 {
        return;
    }
    // Ignore Shift+ScrollWheel (conventional horizontal pan, not two-finger touchpad gesture)
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if shift_down {
        return;
    }
    SIDEBAR_DELTA_ACCUM.fetch_add(delta, Ordering::Relaxed);
    let now = Instant::now();
    if let Some(cd) = SWIPE_COOLDOWN_UNTIL.get() {
        if let Ok(until) = cd.lock() {
            if now < *until {
                return;
            }
        }
    }
    let prev = H_WHEEL_ACCUM.load(Ordering::Relaxed);
    if (prev > 0 && delta < 0) || (prev < 0 && delta > 0) {
        H_WHEEL_ACCUM.store(delta, Ordering::Relaxed);
    } else {
        H_WHEEL_ACCUM.fetch_add(delta, Ordering::Relaxed);
    }
    let lock = LAST_SWIPE_INSTANT.get_or_init(|| Mutex::new(now));
    if let Ok(mut g) = lock.lock() {
        *g = now;
    }
}

pub fn record_vwheel(delta: i32) {
    if delta.abs() > 35 {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        SIDEBAR_DELTA_ACCUM.store(0, Ordering::Relaxed);
    }
}

pub fn record_xbutton(xbutton: u16) {
    if xbutton == 1 {
        PENDING_NAV_DIR.store(-1, Ordering::Relaxed);
    } else if xbutton == 2 {
        PENDING_NAV_DIR.store(1, Ordering::Relaxed);
    }
}

/// Polls unified horizontal trackpad swipe + mouse side-button navigation across both
/// host chrome and Chromium child windows.
pub fn poll_horizontal_swipe(now: Instant) -> (Option<SwipeDirection>, f32, bool) {
    let xbtn = PENDING_NAV_DIR.swap(0, Ordering::Relaxed);
    if xbtn == -1 {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        return (Some(SwipeDirection::Back), 1.0, true);
    } else if xbtn == 1 {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        return (Some(SwipeDirection::Forward), 1.0, true);
    }

    let accum = H_WHEEL_ACCUM.load(Ordering::Relaxed);
    if accum == 0 {
        return (None, 0.0, false);
    }
    let last_lock = LAST_SWIPE_INSTANT.get_or_init(|| Mutex::new(now));
    let elapsed_ms = last_lock
        .lock()
        .map(|t| now.saturating_duration_since(*t).as_millis())
        .unwrap_or(0);

    let threshold = 155.0_f32;
    let progress = (accum.abs() as f32 / threshold).min(1.0);
    let dir = if accum < 0 {
        SwipeDirection::Back
    } else {
        SwipeDirection::Forward
    };

    // Immediate commit once swipe exceeds full threshold, plus cooldown to prevent double-flip.
    if progress >= 1.0 {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        let cd = SWIPE_COOLDOWN_UNTIL
            .get_or_init(|| Mutex::new(now + std::time::Duration::from_millis(280)));
        if let Ok(mut g) = cd.lock() {
            *g = now + std::time::Duration::from_millis(280);
        }
        return (Some(dir), 1.0, true);
    }

    if elapsed_ms > 125 {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        let committed = progress >= 0.78;
        if committed {
            let cd = SWIPE_COOLDOWN_UNTIL
                .get_or_init(|| Mutex::new(now + std::time::Duration::from_millis(260)));
            if let Ok(mut g) = cd.lock() {
                *g = now + std::time::Duration::from_millis(260);
            }
        }
        return (Some(dir), progress, committed);
    }

    (Some(dir), progress, false)
}

unsafe extern "system" fn cef_ui_getmsg_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let msg = &*(lparam as *const MSG);
        match msg.message {
            WM_MOUSEHWHEEL => {
                let delta = ((msg.wParam >> 16) & 0xFFFF) as i16 as i32;
                record_hwheel(delta);
            }
            WM_MOUSEWHEEL => {
                let delta = ((msg.wParam >> 16) & 0xFFFF) as i16 as i32;
                record_vwheel(delta);
            }
            WM_XBUTTONDOWN => {
                let xbtn = ((msg.wParam >> 16) & 0xFFFF) as u16;
                record_xbutton(xbtn);
            }
            _ => {}
        }
    }
    CallNextHookEx(CEF_GETMSG_HOOK, code, wparam, lparam)
}

/// Installs a lightweight per-thread `WH_GETMESSAGE` hook on CEF's `ThreadId::UI` so
/// precision touchpad two-finger horizontal swipes and XBUTTON Back/Forward presses over
/// webpages feed the browser's edge-peek history navigation.
pub fn install_ui_thread_gesture_hook() {
    if CEF_HOOK_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    unsafe {
        let tid = GetCurrentThreadId();
        let hook = SetWindowsHookExW(WH_GETMESSAGE, Some(cef_ui_getmsg_proc), std::ptr::null_mut(), tid);
        if hook.is_null() {
            CEF_HOOK_INSTALLED.store(false, Ordering::SeqCst);
        } else {
            CEF_GETMSG_HOOK = hook;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_gesture_accumulates_and_resets() {
        H_WHEEL_ACCUM.store(0, Ordering::Relaxed);
        PENDING_NAV_DIR.store(0, Ordering::Relaxed);

        // Swipe right (negative HWHEEL) triggers Back after threshold
        record_hwheel(-150);
        record_hwheel(-150);
        let now = Instant::now() + std::time::Duration::from_millis(200);
        let (dir, prog, commit) = poll_horizontal_swipe(now);
        assert_eq!(dir, Some(SwipeDirection::Back));
        assert!((prog - 1.0).abs() < 0.01);
        assert!(commit);

        // XBUTTON2 triggers immediate Forward
        record_xbutton(2);
        let (dir2, _, commit2) = poll_horizontal_swipe(Instant::now());
        assert_eq!(dir2, Some(SwipeDirection::Forward));
        assert!(commit2);
    }
}
