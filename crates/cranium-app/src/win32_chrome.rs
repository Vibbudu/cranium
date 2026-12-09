use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use cranium_cef::PageShortcutAction;
use cranium_core::VibrancyMaterial;
pub use cranium_cef::poll_horizontal_swipe;
use raw_window_handle::HasWindowHandle;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetFocus, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW,
    GetWindowRect, IsChild, IsWindowVisible, IsZoomed, SendMessageW, SetWindowLongPtrW,
    SetWindowPos, GUITHREADINFO, GWL_STYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION,
    HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, MA_ACTIVATE, MNC_CLOSE,
    NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_ACTIVATE,
    WM_CHAR, WM_EXITSIZEMOVE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MENUCHAR, WM_MOUSEACTIVATE,
    WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST, WM_PARENTNOTIFY, WM_RBUTTONDOWN,
    WM_SIZE, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_XBUTTONDOWN, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_THICKFRAME,
};

static CHILD_HWND_CLICKED: AtomicBool = AtomicBool::new(false);
static COMMAND_BAR_OPEN: AtomicBool = AtomicBool::new(false);
static CAPTION_DRAG_RECTS: OnceLock<Mutex<Vec<[i32; 4]>>> = OnceLock::new();
static HOST_SHORTCUTS: OnceLock<Mutex<Vec<PageShortcutAction>>> = OnceLock::new();
static HOST_EDIT_SHORTCUTS: OnceLock<Mutex<Vec<HostEditShortcut>>> = OnceLock::new();
static HOST_REPAINT_CB: OnceLock<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEditShortcut {
    SelectAll,
    Copy,
    Cut,
    Paste,
}

pub fn set_command_bar_open(open: bool) {
    COMMAND_BAR_OPEN.store(open, Ordering::Release);
}

pub fn take_host_edit_shortcuts() -> Vec<HostEditShortcut> {
    if let Ok(mut guard) = HOST_EDIT_SHORTCUTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        std::mem::take(&mut *guard)
    } else {
        Vec::new()
    }
}

pub fn register_host_repaint_cb<F: Fn() + Send + Sync + 'static>(cb: F) {
    if let Ok(mut guard) = HOST_REPAINT_CB.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(Arc::new(cb));
    }
}

fn trigger_host_repaint() {
    if let Some(lock) = HOST_REPAINT_CB.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }
}

pub fn take_host_shortcuts() -> Vec<PageShortcutAction> {
    if let Ok(mut guard) = HOST_SHORTCUTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        std::mem::take(&mut *guard)
    } else {
        Vec::new()
    }
}

fn map_host_vk_shortcut(ctrl: bool, shift: bool, alt: bool, vk: i32) -> Option<PageShortcutAction> {
    match (ctrl, shift, alt, vk) {
        (false, false, false, 0x7B) | (true, true, false, 0x49) => Some(PageShortcutAction::DevTools), // F12 or Ctrl+Shift+I
        (true, false, false, 0x50) => Some(PageShortcutAction::Print),        // Ctrl+P
        (true, false, false, 0x55) => Some(PageShortcutAction::ViewSource),   // Ctrl+U
        (true, true, false, 0x4E) => Some(PageShortcutAction::TogglePrivate), // Ctrl+Shift+N
        (true, false, false, 0x54) => Some(PageShortcutAction::CommandBar), // Ctrl+T
        (true, false, false, 0x4C) => Some(PageShortcutAction::EditUrl),    // Ctrl+L
        (true, false, false, 0x4B) => Some(PageShortcutAction::CommandBar), // Ctrl+K
        (true, true, false, 0x54) => Some(PageShortcutAction::ReopenTab),   // Ctrl+Shift+T
        (true, false, false, 0x57) => Some(PageShortcutAction::CloseTab),   // Ctrl+W
        (true, false, false, 0x44) => Some(PageShortcutAction::PinTab),     // Ctrl+D
        (true, false, false, 0x53) => Some(PageShortcutAction::ToggleSidebar), // Ctrl+S
        (true, false, false, 0x46) => Some(PageShortcutAction::FindInPage), // Ctrl+F
        (true, false, false, 0x52) => Some(PageShortcutAction::Reload),     // Ctrl+R
        (true, true, false, 0x52) => Some(PageShortcutAction::HardReload),  // Ctrl+Shift+R
        (true, true, false, 0x43) => Some(PageShortcutAction::CopyUrl),     // Ctrl+Shift+C
        (true, false, false, 0x48) => Some(PageShortcutAction::History),    // Ctrl+H
        (true, false, false, 0x4A) => Some(PageShortcutAction::Downloads),  // Ctrl+J
        (true, false, false, 0xBC) => Some(PageShortcutAction::Settings),   // Ctrl+,
        (true, true, false, 0xDC) => Some(PageShortcutAction::SplitView),   // Ctrl+Shift+\
        (true, false, false, 0x09) => Some(PageShortcutAction::NextTab),    // Ctrl+Tab
        (true, true, false, 0x09) => Some(PageShortcutAction::PrevTab),     // Ctrl+Shift+Tab
        (false, false, true, 0x25) => Some(PageShortcutAction::Back),       // Alt+Left
        (false, false, true, 0x27) => Some(PageShortcutAction::Forward),    // Alt+Right
        (true, false, false, 0xBB) => Some(PageShortcutAction::ZoomIn),     // Ctrl+=
        (true, false, false, 0xBD) => Some(PageShortcutAction::ZoomOut),    // Ctrl+-
        (true, false, false, 0x30) => Some(PageShortcutAction::ZoomReset),  // Ctrl+0
        (false, false, false, 0x74) => Some(PageShortcutAction::Reload),    // F5
        (true, false, false, 0x74) => Some(PageShortcutAction::HardReload), // Ctrl+F5
        (false, false, false, 0x7A) => Some(PageShortcutAction::ToggleFullscreen), // F11
        (true, false, false, 0x31..=0x39) => {
            Some(PageShortcutAction::SwitchSpaceIndex((vk - 0x31) as usize))
        }
        _ => None,
    }
}

pub fn clear_caption_drag_rects() {
    if let Ok(mut guard) = CAPTION_DRAG_RECTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        guard.clear();
    }
}

/// Registers a logical-coordinate titlebar drag region so `WM_NCHITTEST` returns native `HTCAPTION`,
/// enabling first-click drag from unfocused monitors, native double-click maximize, and Aero Snap.
pub fn register_caption_drag_rect(rect: egui::Rect, ppp: f32) {
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let px = [
        (rect.left() * ppp).round() as i32,
        (rect.top() * ppp).round() as i32,
        (rect.right() * ppp).round() as i32,
        (rect.bottom() * ppp).round() as i32,
    ];
    if let Ok(mut guard) = CAPTION_DRAG_RECTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        guard.push(px);
    }
}

#[allow(dead_code)]
pub fn is_ctrl_down() -> bool {
    unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }
}

#[allow(dead_code)]
pub fn is_shift_down() -> bool {
    unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }
}

#[allow(dead_code)]
pub fn is_alt_down() -> bool {
    unsafe { GetKeyState(VK_MENU.0 as i32) < 0 }
}

pub fn take_child_hwnd_clicked() -> bool {
    CHILD_HWND_CLICKED.swap(false, Ordering::AcqRel)
}

unsafe extern "system" fn cranium_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                if IsZoomed(hwnd).as_bool() {
                    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                        params.rgrc[0] = mi.rcWork;
                    }
                }
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let default_res = DefSubclassProc(hwnd, msg, wparam, lparam);
            if default_res.0 != HTCLIENT as isize {
                return default_res;
            }
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = GetCursorPos(&mut pt);
            if !IsZoomed(hwnd).as_bool() {
                let mut wr = RECT::default();
                if GetWindowRect(hwnd, &mut wr).is_ok() {
                    let border = 5;
                    let left = pt.x >= wr.left && pt.x < wr.left + border;
                    let right = pt.x <= wr.right && pt.x > wr.right - border;
                    let top = pt.y >= wr.top && pt.y < wr.top + border && pt.x < wr.right - 140;
                    let bottom = pt.y <= wr.bottom && pt.y > wr.bottom - border;
                    let edge = match (left, right, top, bottom) {
                        (true, _, true, _) => Some(HTTOPLEFT),
                        (_, true, true, _) => Some(HTTOPRIGHT),
                        (true, _, _, true) => Some(HTBOTTOMLEFT),
                        (_, true, _, true) => Some(HTBOTTOMRIGHT),
                        (true, _, _, _) => Some(HTLEFT),
                        (_, true, _, _) => Some(HTRIGHT),
                        (_, _, true, _) => Some(HTTOP),
                        (_, _, _, true) => Some(HTBOTTOM),
                        _ => None,
                    };
                    if let Some(hit) = edge {
                        return LRESULT(hit as isize);
                    }
                }
            }
            let mut client_pt = pt;
            if ScreenToClient(hwnd, &mut client_pt).as_bool() {
                if let Some(lock) = CAPTION_DRAG_RECTS.get() {
                    if let Ok(rects) = lock.try_lock() {
                        for &[l, t, r, b] in rects.iter() {
                            if client_pt.x >= l
                                && client_pt.x <= r
                                && client_pt.y >= t
                                && client_pt.y <= b
                            {
                                return LRESULT(HTCAPTION as isize);
                            }
                        }
                    }
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_MOUSEACTIVATE => {
            // Activate unfocused window immediately AND deliver the click/drag without swallowing it
            LRESULT(MA_ACTIVATE as isize)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // Clicking host chrome (sidebar, topbar, empty stage) immediately claims Win32 keyboard focus
            let _ = SetFocus(Some(hwnd));
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // Unified raw Win32 shortcut dispatch on host_hwnd (matches CraniumKeyboardHandler on CEF identically!)
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            let vk = wparam.0 as i32;
            if COMMAND_BAR_OPEN.load(Ordering::Acquire) {
                let edit_cmd = match (ctrl, shift, alt, vk) {
                    (true, false, false, 0x41) => Some(HostEditShortcut::SelectAll), // Ctrl+A
                    (true, false, false, 0x43) | (true, false, false, 0x2D) => {
                        Some(HostEditShortcut::Copy) // Ctrl+C / Ctrl+Insert
                    }
                    (true, false, false, 0x58) => Some(HostEditShortcut::Cut), // Ctrl+X
                    (true, false, false, 0x56) | (false, true, false, 0x2D) => {
                        Some(HostEditShortcut::Paste) // Ctrl+V / Shift+Insert
                    }
                    _ => None,
                };
                if let Some(cmd) = edit_cmd {
                    if let Ok(mut guard) = HOST_EDIT_SHORTCUTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
                        guard.push(cmd);
                    }
                    trigger_host_repaint();
                    return LRESULT(0);
                }
            }
            if let Some(act) = map_host_vk_shortcut(ctrl, shift, alt, vk) {
                if let Ok(mut guard) = HOST_SHORTCUTS.get_or_init(|| Mutex::new(Vec::new())).lock() {
                    guard.push(act);
                }
                trigger_host_repaint();
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_ACTIVATE | WM_EXITSIZEMOVE | WM_SIZE => {
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            if GetForegroundWindow() == hwnd {
                let focused = current_foreground_focus_hwnd();
                let owned_here = !focused.0.is_null()
                    && (focused == hwnd || IsChild(hwnd, focused).as_bool())
                    && IsWindowVisible(focused).as_bool();
                if !owned_here {
                    let _ = SetFocus(Some(hwnd));
                }
            }
            res
        }
        WM_CHAR => {
            // Swallow Ctrl+<key> control characters (e.g. Ctrl+S = 0x13) so Windows never plays error beep
            if wparam.0 < 0x20 && GetKeyState(VK_CONTROL.0 as i32) < 0 {
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_MENUCHAR => {
            // Prevent Windows system ding on Alt+Arrow / Alt+<key> shortcuts
            LRESULT(((MNC_CLOSE as usize) << 16) as isize)
        }
        WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            cranium_cef::record_hwheel(delta);
            trigger_host_repaint();
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            cranium_cef::record_vwheel(delta);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_XBUTTONDOWN => {
            let xbtn = ((wparam.0 >> 16) & 0xFFFF) as u16;
            cranium_cef::record_xbutton(xbtn);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_PARENTNOTIFY => {
            let child_msg = (wparam.0 & 0xFFFF) as u32;
            if child_msg == WM_LBUTTONDOWN || child_msg == WM_RBUTTONDOWN {
                CHILD_HWND_CLICKED.store(true, Ordering::Release);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

pub fn install_borderless_aero_snap(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let desired = style
            | (WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0)
                as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, desired);

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        // Restore authentic Windows 11 native DWM outer drop shadow on our borderless window
        let shadow_margins = MARGINS {
            cxLeftWidth: 1,
            cxRightWidth: 1,
            cyTopHeight: 1,
            cyBottomHeight: 1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &shadow_margins);

        let _ = SetWindowSubclass(hwnd, Some(cranium_subclass_proc), 0xC4A1, 0);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );
    }
}

pub fn apply_vibrancy<W: HasWindowHandle>(
    window: &W,
    material: VibrancyMaterial,
    is_dark: bool,
) {
    let _ = window_vibrancy::clear_acrylic(window);
    let _ = window_vibrancy::clear_mica(window);
    let _ = window_vibrancy::clear_tabbed(window);

    let tint = if is_dark {
        Some((18, 20, 26, 150))
    } else {
        Some((245, 247, 252, 160))
    };

    match material {
        VibrancyMaterial::Acrylic => {
            if window_vibrancy::apply_acrylic(window, tint).is_err() {
                let _ = window_vibrancy::apply_mica(window, Some(is_dark));
            }
        }
        VibrancyMaterial::Mica => {
            let _ = window_vibrancy::apply_mica(window, Some(is_dark));
        }
        VibrancyMaterial::Tabbed => {
            let _ = window_vibrancy::apply_tabbed(window, Some(is_dark));
        }
    }
}

pub fn get_client_size(hwnd_raw: isize) -> Option<(i32, i32)> {
    if hwnd_raw == 0 {
        return None;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    let mut rc = RECT::default();
    unsafe {
        if GetClientRect(hwnd, &mut rc).is_ok() {
            return Some((rc.right - rc.left, rc.bottom - rc.top));
        }
    }
    None
}

pub fn focus_hwnd(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

unsafe fn current_foreground_focus_hwnd() -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if GetGUIThreadInfo(0, &mut info).is_ok() {
        info.hwndFocus
    } else {
        HWND::default()
    }
}

/// Ensures keyboard focus stays valid across multi-threaded CEF child HWNDs (`ThreadId::UI`) and
/// the winit host window (`host_hwnd`):
/// - When an overlay (`CommandBar`, `Settings`, `FindBar`, etc.) is open, `host_hwnd` must own focus.
/// - When no overlay is open and a visible CEF webpage child HWND already owns focus, preserve it.
/// - When no overlay is open and focus is `NULL`, outside `host`, or stuck on a hidden HWND,
///   repair focus back to `host_hwnd` (blank stage) or `active_cef_hwnd` (live webpage).
pub fn ensure_focus_for_mode(
    host_hwnd_raw: isize,
    active_cef_hwnd: Option<isize>,
    overlay_open: bool,
) {
    if host_hwnd_raw == 0 {
        return;
    }
    let host = HWND(host_hwnd_raw as *mut _);
    unsafe {
        if GetForegroundWindow() != host {
            return;
        }
        let focused = current_foreground_focus_hwnd();
        if overlay_open || active_cef_hwnd.is_none() {
            if focused != host {
                let _ = SetFocus(Some(host));
            }
            return;
        }
        let valid_child = !focused.0.is_null()
            && (focused == host || IsChild(host, focused).as_bool())
            && IsWindowVisible(focused).as_bool();
        if !valid_child {
            let _ = SetFocus(Some(host));
        }
    }
}

pub fn read_text_from_clipboard() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let mut out = None;
        if let Ok(handle) = GetClipboardData(13) {
            let hmem = HGLOBAL(handle.0);
            let ptr = GlobalLock(hmem) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                out = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(hmem);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

pub fn start_native_drag(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = ReleaseCapture();
        let _ = SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(0xF012)), Some(LPARAM(0)));
    }
}

pub fn is_os_dark_mode() -> bool {
    let mut dark = true;
    if let Ok(output) = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("0x1") {
            dark = false;
        }
    }
    dark
}

pub fn copy_text_to_clipboard(text: &str) {
    // Native Win32 UTF-16 clipboard write (0.01ms, zero subprocess spawn or UI thread freeze)
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                // CF_UNICODETEXT = 13; on success Windows takes ownership of hmem
                let handle = HANDLE(hmem.0);
                if SetClipboardData(13, Some(handle)).is_err() {
                    let _ = windows::Win32::Foundation::GlobalFree(Some(HGLOBAL(hmem.0)));
                }
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(Some(HGLOBAL(hmem.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn show_in_explorer(path: &str) {
    if path.is_empty() {
        return;
    }
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn();
}
