pub mod adblock;
pub mod client;
pub mod win_hwnd;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use cef::*;
use cranium_core::Rect;

pub use client::{CefEvent, ContextCommand, CraniumCefApp, JsDialogKind, PageShortcutAction};
use client::{CraniumClient, SharedCefState};
pub use win_hwnd::{
    clear_hwheel_accum, poll_horizontal_swipe, record_hwheel, record_vwheel, record_xbutton,
    take_sidebar_hwheel_delta, ChildHwndLayout,
};

pub fn apply_child_layouts(layouts: &[ChildHwndLayout]) {
    if layouts.is_empty() {
        return;
    }
    let vec = layouts.to_vec();
    run_on_ui_thread(move || {
        win_hwnd::apply_child_layouts_sync(&vec);
    });
}

pub enum SubprocessExit {
    ContinueBrowserProcess(cef::args::Args),
    ExitWithCode(i32),
}

pub fn init_cef_and_check_subprocess() -> SubprocessExit {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return SubprocessExit::ExitWithCode(1);
    };

    let switch = CefString::from("type");
    let is_browser = cmd_line.has_switch(Some(&switch)) == 0;
    let mut app = CraniumCefApp::new();
    let ret = execute_process(Some(args.as_main_args()), Some(&mut app), std::ptr::null_mut());

    if is_browser {
        if ret != -1 {
            return SubprocessExit::ExitWithCode(ret);
        }
        SubprocessExit::ContinueBrowserProcess(args)
    } else {
        SubprocessExit::ExitWithCode(ret)
    }
}

pub fn initialize_cef(args: &cef::args::Args, cache_root: &std::path::Path) -> Result<(), String> {
    let mut app = CraniumCefApp::new();
    let root_cache = cache_root.join("cef-cache");
    let _ = std::fs::create_dir_all(&root_cache);

    let settings = Settings {
        no_sandbox: 1,
        multi_threaded_message_loop: 1,
        external_message_pump: 0,
        root_cache_path: CefString::from(root_cache.to_string_lossy().as_ref()),
        ..Default::default()
    };

    let ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if ok != 1 {
        return Err("cef::initialize returned failure".to_string());
    }
    Ok(())
}

pub fn pump_cef_events() {
    // CEF runs with multi_threaded_message_loop = 1 on its own UI thread,
    // so the winit/eframe render thread never stalls in do_message_loop_work().
}

type UiClosure = Box<dyn FnOnce() + Send + 'static>;

wrap_task! {
    struct UiClosureTask {
        func: Arc<Mutex<Option<UiClosure>>>,
    }

    impl Task {
        fn execute(&self) {
            if let Ok(mut guard) = self.func.lock() {
                if let Some(f) = guard.take() {
                    f();
                }
            }
        }
    }
}

fn run_on_ui_thread<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    if currently_on(ThreadId::UI) == 1 {
        f();
    } else {
        let mut task = UiClosureTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }
}

pub fn shutdown_cef() {
    shutdown();
}

pub struct TabBrowserHandle {
    pub browser: Option<Browser>,
    pub hwnd: isize,
}

pub struct CefEngine {
    shared: SharedCefState,
    rx: Receiver<CefEvent>,
    browsers: HashMap<String, TabBrowserHandle>,
    request_contexts: HashMap<String, RequestContext>,
    cache_root: PathBuf,
}

impl CefEngine {
    pub fn new(cache_root: PathBuf, downloads_dir: PathBuf, ad_block_enabled: bool) -> Self {
        let _ = std::fs::create_dir_all(&downloads_dir);
        let (tx, rx) = mpsc::channel();
        let shared = SharedCefState {
            tx,
            browser_to_tab: Arc::new(Mutex::new(HashMap::new())),
            created_browsers: Arc::new(Mutex::new(HashMap::new())),
            download_callbacks: Arc::new(Mutex::new(HashMap::new())),
            js_dialog_callbacks: Arc::new(Mutex::new(HashMap::new())),
            permission_callbacks: Arc::new(Mutex::new(HashMap::new())),
            media_callbacks: Arc::new(Mutex::new(HashMap::new())),
            next_dialog_id: Arc::new(AtomicU64::new(1)),
            ad_block_enabled: Arc::new(AtomicBool::new(ad_block_enabled)),
            downloads_dir,
            repaint_cb: Arc::new(Mutex::new(None)),
        };
        client::register_default_cef_state(shared.clone());
        Self {
            shared,
            rx,
            browsers: HashMap::new(),
            request_contexts: HashMap::new(),
            cache_root,
        }
    }

    pub fn set_ad_block_enabled(&self, enabled: bool) {
        self.shared.ad_block_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_repaint_callback<F>(&self, cb: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.shared.repaint_cb.lock() {
            *guard = Some(Arc::new(cb));
        }
    }

    pub fn poll_events(&mut self) -> Vec<CefEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            if let CefEvent::BrowserCreated {
                ref tab_id, hwnd, ..
            } = ev
            {
                let created = self
                    .shared
                    .created_browsers
                    .lock()
                    .ok()
                    .and_then(|mut m| m.remove(tab_id));
                if let Some(handle) = self.browsers.get_mut(tab_id) {
                    handle.hwnd = hwnd;
                    if let Some(b) = created {
                        handle.browser = Some(b);
                    }
                }
            }
            out.push(ev);
        }
        out
    }

    pub fn attach_browser(&mut self, tab_id: &str, browser: Browser) {
        let hwnd = browser
            .host()
            .map(|h| h.window_handle().0 as isize)
            .unwrap_or(0);
        self.browsers.insert(
            tab_id.to_string(),
            TabBrowserHandle {
                browser: Some(browser),
                hwnd,
            },
        );
    }

    pub fn has_browser(&self, tab_id: &str) -> bool {
        self.browsers.contains_key(tab_id)
    }

    pub fn hwnd_for(&self, tab_id: &str) -> Option<isize> {
        self.browsers.get(tab_id).and_then(|h| (h.hwnd != 0).then_some(h.hwnd))
    }

    pub fn all_hwnds(&self) -> Vec<(String, isize)> {
        self.browsers
            .iter()
            .filter_map(|(k, h)| (h.hwnd != 0).then_some((k.clone(), h.hwnd)))
            .collect()
    }

    fn request_context_for_profile(&mut self, profile_id: &str) -> Option<RequestContext> {
        if profile_id == "default" {
            return None;
        }
        if let Some(ctx) = self.request_contexts.get(profile_id) {
            return Some(ctx.clone());
        }
        let settings = if profile_id == "incognito" {
            // True ephemeral in-memory context: empty cache_path & zero persisted session cookies
            RequestContextSettings {
                cache_path: CefString::default(),
                persist_session_cookies: 0,
                ..Default::default()
            }
        } else {
            let profile_cache = self
                .cache_root
                .join("cef-cache")
                .join(format!("profile-{profile_id}"));
            let _ = std::fs::create_dir_all(&profile_cache);
            RequestContextSettings {
                cache_path: CefString::from(profile_cache.to_string_lossy().as_ref()),
                persist_session_cookies: 1,
                ..Default::default()
            }
        };
        if let Some(ctx) = request_context_create_context(Some(&settings), None) {
            self.request_contexts.insert(profile_id.to_string(), ctx.clone());
            Some(ctx)
        } else {
            None
        }
    }

    pub fn create_tab_browser(
        &mut self,
        tab_id: &str,
        profile_id: &str,
        parent_hwnd: isize,
        url: &str,
        bounds: Rect,
    ) {
        if self.browsers.contains_key(tab_id) {
            return;
        }
        let cef_rect = cef::Rect {
            x: bounds.x.round() as i32,
            y: bounds.y.round() as i32,
            width: bounds.width.max(1.0).round() as i32,
            height: bounds.height.max(1.0).round() as i32,
        };
        let window_info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..Default::default()
        }
        .set_as_child(cef::sys::HWND(parent_hwnd as *mut _), &cef_rect);

        let mut client = CraniumClient::new(tab_id.to_string(), self.shared.clone());
        let browser_settings = BrowserSettings::default();
        let cef_url = CefString::from(if url.is_empty() { "about:blank" } else { url });
        let mut req_ctx = self.request_context_for_profile(profile_id);

        self.browsers.insert(
            tab_id.to_string(),
            TabBrowserHandle {
                browser: None,
                hwnd: 0,
            },
        );

        let created = browser_host_create_browser(
            Some(&window_info),
            Some(&mut client),
            Some(&cef_url),
            Some(&browser_settings),
            None,
            req_ctx.as_mut(),
        );
        if created == 0 {
            self.browsers.remove(tab_id);
        } else {
            run_on_ui_thread(|| {
                win_hwnd::install_ui_thread_gesture_hook();
            });
        }
    }

    pub fn register_created_browser(&mut self, tab_id: &str, browser: Browser) {
        let hwnd = browser
            .host()
            .map(|h| h.window_handle().0 as isize)
            .unwrap_or(0);
        self.browsers.insert(
            tab_id.to_string(),
            TabBrowserHandle {
                browser: Some(browser),
                hwnd,
            },
        );
    }

    pub fn close_tab_browser(&mut self, tab_id: &str) {
        if let Ok(mut bmap) = self.shared.created_browsers.lock() {
            bmap.remove(tab_id);
        }
        if let Some(mut handle) = self.browsers.remove(tab_id) {
            if let Some(browser) = handle.browser.take() {
                run_on_ui_thread(move || {
                    if let Some(host) = browser.host() {
                        host.close_browser(1);
                    }
                });
            } else if handle.hwnd != 0 {
                let hwnd_raw = handle.hwnd;
                run_on_ui_thread(move || {
                    win_hwnd::destroy_child_browser_hwnd(hwnd_raw);
                });
            }
        }
    }

    pub fn navigate(&self, tab_id: &str, url: &str) {
        if let Some(browser) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            let url = url.to_string();
            run_on_ui_thread(move || {
                if let Some(frame) = browser.main_frame() {
                    let u = CefString::from(url.as_str());
                    frame.load_url(Some(&u));
                }
            });
        }
    }

    pub fn go_back(&self, tab_id: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || b.go_back());
        }
    }

    pub fn go_forward(&self, tab_id: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || b.go_forward());
        }
    }

    pub fn reload(&self, tab_id: &str, ignore_cache: bool) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if ignore_cache {
                    b.reload_ignore_cache();
                } else {
                    b.reload();
                }
            });
        }
    }

    pub fn stop_load(&self, tab_id: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || b.stop_load());
        }
    }

    pub fn set_muted(&self, tab_id: &str, muted: bool) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    host.set_audio_muted(muted.into());
                }
            });
        }
    }

    pub fn set_zoom_level(&self, tab_id: &str, zoom: f64) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    host.set_zoom_level(zoom);
                }
            });
        }
    }

    pub fn find(&self, tab_id: &str, query: &str, forward: bool, find_next: bool) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            let query = query.to_string();
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    if query.is_empty() {
                        host.stop_finding(1);
                    } else {
                        let q = CefString::from(query.as_str());
                        host.find(Some(&q), forward.into(), 0, find_next.into());
                    }
                }
            });
        }
    }

    pub fn stop_finding(&self, tab_id: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    host.stop_finding(1);
                }
            });
        }
    }

    pub fn devtools_hwnd_for(&self, tab_id: &str) -> Option<isize> {
        let dev_id = format!("{tab_id}-devtools");
        self.hwnd_for(&dev_id)
    }

    pub fn open_devtools_at(
        &mut self,
        tab_id: &str,
        parent_hwnd: isize,
        bounds: Rect,
        inspect_pt: Option<(i32, i32)>,
    ) {
        let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) else {
            return;
        };
        let shared = self.shared.clone();
        let dev_id = format!("{tab_id}-devtools");
        self.browsers.insert(
            dev_id.clone(),
            TabBrowserHandle {
                browser: None,
                hwnd: 0,
            },
        );
        let cef_rect = cef::Rect {
            x: bounds.x.round() as i32,
            y: bounds.y.round() as i32,
            width: bounds.width.max(120.0).round() as i32,
            height: bounds.height.max(120.0).round() as i32,
        };
        run_on_ui_thread(move || {
            if let Some(host) = b.host() {
                let wi = if parent_hwnd != 0 {
                    WindowInfo {
                        runtime_style: RuntimeStyle::ALLOY,
                        ..Default::default()
                    }
                    .set_as_child(cef::sys::HWND(parent_hwnd as *mut _), &cef_rect)
                } else {
                    WindowInfo {
                        runtime_style: RuntimeStyle::ALLOY,
                        ..Default::default()
                    }
                    .set_as_popup(cef::sys::HWND(std::ptr::null_mut()), "Cranium DevTools")
                };
                let mut client = CraniumClient::new(dev_id, shared);
                let bs = BrowserSettings::default();
                let pt = match inspect_pt {
                    Some((x, y)) => Point { x, y },
                    None => Point { x: 0, y: 0 },
                };
                host.show_dev_tools(Some(&wi), Some(&mut client), Some(&bs), Some(&pt));
            }
        });
    }

    pub fn open_devtools(&mut self, tab_id: &str, parent_hwnd: isize, bounds: Rect) {
        self.open_devtools_at(tab_id, parent_hwnd, bounds, None);
    }

    pub fn close_devtools(&mut self, tab_id: &str) {
        let dev_id = format!("{tab_id}-devtools");
        if let Ok(mut bmap) = self.shared.created_browsers.lock() {
            bmap.remove(&dev_id);
        }
        self.browsers.remove(&dev_id);
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    host.close_dev_tools();
                }
            });
        }
    }

    pub fn execute_js(&self, tab_id: &str, code: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            let code = code.to_string();
            run_on_ui_thread(move || {
                if let Some(frame) = b.main_frame() {
                    let js = CefString::from(code.as_str());
                    let url = CefString::from("");
                    frame.execute_java_script(Some(&js), Some(&url), 0);
                }
            });
        }
    }

    pub fn control_download(&self, cef_id: u32, action: &str) {
        if let Ok(map) = self.shared.download_callbacks.lock() {
            if let Some(cb) = map.get(&cef_id).cloned() {
                let action = action.to_string();
                run_on_ui_thread(move || match action.as_str() {
                    "pause" => cb.pause(),
                    "resume" => cb.resume(),
                    "cancel" => cb.cancel(),
                    _ => {}
                });
            }
        }
    }

    pub fn print_page(&self, tab_id: &str) {
        if let Some(b) = self.browsers.get(tab_id).and_then(|h| h.browser.clone()) {
            run_on_ui_thread(move || {
                if let Some(host) = b.host() {
                    host.print();
                }
            });
        }
    }

    pub fn respond_js_dialog(&self, id: u64, success: bool, user_input: &str) {
        let cb = self
            .shared
            .js_dialog_callbacks
            .lock()
            .ok()
            .and_then(|mut m| m.remove(&id));
        if let Some(cb) = cb {
            let input = user_input.to_string();
            run_on_ui_thread(move || {
                let s = CefString::from(input.as_str());
                cb.cont(if success { 1 } else { 0 }, Some(&s));
            });
        }
    }

    pub fn respond_permission_prompt(&self, id: u64, allow: bool, is_media: bool, permissions_mask: u32) {
        if is_media {
            let cb = self
                .shared
                .media_callbacks
                .lock()
                .ok()
                .and_then(|mut m| m.remove(&id));
            if let Some(cb) = cb {
                run_on_ui_thread(move || {
                    if allow {
                        cb.cont(permissions_mask);
                    } else {
                        cb.cancel();
                    }
                });
            }
        } else {
            let cb = self
                .shared
                .permission_callbacks
                .lock()
                .ok()
                .and_then(|mut m| m.remove(&id));
            if let Some(cb) = cb {
                run_on_ui_thread(move || {
                    cb.cont(if allow {
                        PermissionRequestResult::ACCEPT
                    } else {
                        PermissionRequestResult::DENY
                    });
                });
            }
        }
    }

    pub fn close_all(&mut self) {
        let keys: Vec<String> = self.browsers.keys().cloned().collect();
        for k in keys {
            self.close_tab_browser(&k);
        }
        self.request_contexts.clear();
        if let Ok(mut map) = self.shared.created_browsers.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.shared.download_callbacks.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.shared.js_dialog_callbacks.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.shared.permission_callbacks.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.shared.media_callbacks.lock() {
            map.clear();
        }
    }
}
