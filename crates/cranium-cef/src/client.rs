use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use cef::*;
use cranium_core::DownloadState;

use crate::adblock::should_block_url;

#[derive(Debug, Clone)]
pub enum CefEvent {
    BrowserCreated {
        tab_id: String,
        browser_id: i32,
        hwnd: isize,
    },
    BrowserClosed {
        tab_id: String,
    },
    TitleChanged {
        tab_id: String,
        title: String,
    },
    AddressChanged {
        tab_id: String,
        url: String,
    },
    LoadingStateChanged {
        tab_id: String,
        is_loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    },
    LoadingProgress {
        tab_id: String,
        progress: f32,
    },
    TrackerBlocked {
        tab_id: String,
    },
    FindResult {
        tab_id: String,
        matches: i32,
        active_match_ordinal: i32,
    },
    OpenPopupUrl {
        tab_id: String,
        url: String,
    },
    DownloadUpdated {
        cef_id: u32,
        filename: String,
        url: String,
        save_path: String,
        received_bytes: i64,
        total_bytes: i64,
        state: DownloadState,
        is_paused: bool,
    },
    PageShortcut {
        action: PageShortcutAction,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageShortcutAction {
    CommandBar,
    EditUrl,
    CloseTab,
    ReopenTab,
    PinTab,
    ToggleSidebar,
    FindInPage,
    Reload,
    HardReload,
    CopyUrl,
    History,
    Downloads,
    Settings,
    SplitView,
    Back,
    Forward,
    DevTools,
    NextTab,
    PrevTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleFullscreen,
    SwitchSpaceIndex(usize),
}

pub type RepaintCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct SharedCefState {
    pub tx: Sender<CefEvent>,
    pub browser_to_tab: Arc<Mutex<HashMap<i32, String>>>,
    pub created_browsers: Arc<Mutex<HashMap<String, Browser>>>,
    pub download_callbacks: Arc<Mutex<HashMap<u32, DownloadItemCallback>>>,
    pub ad_block_enabled: Arc<AtomicBool>,
    pub downloads_dir: PathBuf,
    pub repaint_cb: Arc<Mutex<Option<RepaintCallback>>>,
}

impl SharedCefState {
    pub fn trigger_repaint(&self) {
        if let Ok(guard) = self.repaint_cb.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }
}

impl SharedCefState {
    fn tab_id_for(&self, browser: Option<&mut Browser>) -> Option<String> {
        let id = browser?.identifier();
        self.browser_to_tab.lock().ok()?.get(&id).cloned()
    }
}

wrap_app! {
    pub struct CraniumCefApp;

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            if let Some(cmd) = command_line {
                let s1 = CefString::from("disable-gpu-shader-disk-cache");
                cmd.append_switch(Some(&s1));
                let s2 = CefString::from("disable-features");
                let v2 = CefString::from("SkiaGraphite");
                cmd.append_switch_with_value(Some(&s2), Some(&v2));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(CraniumBrowserProcessHandler::new(RefCell::new(false)))
        }
    }
}

static DEFAULT_CEF_STATE: OnceLock<Mutex<Option<SharedCefState>>> = OnceLock::new();

pub fn register_default_cef_state(state: SharedCefState) {
    if let Ok(mut guard) = DEFAULT_CEF_STATE.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(state);
    }
}

wrap_browser_process_handler! {
    struct CraniumBrowserProcessHandler {
        initialized: RefCell<bool>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            *self.initialized.borrow_mut() = true;
        }

        fn default_client(&self) -> Option<Client> {
            let state = DEFAULT_CEF_STATE
                .get()
                .and_then(|m| m.lock().ok())
                .and_then(|g| g.clone())?;
            Some(CraniumClient::new("__chrome_unmanaged__".to_string(), state))
        }
    }
}

wrap_client! {
    pub struct CraniumClient {
        pub tab_id: String,
        pub state: SharedCefState,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(CraniumLifeSpanHandler::new(self.tab_id.clone(), self.state.clone()))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(CraniumDisplayHandler::new(self.state.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(CraniumLoadHandler::new(self.state.clone()))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(CraniumDownloadHandler::new(self.state.clone()))
        }

        fn find_handler(&self) -> Option<FindHandler> {
            Some(CraniumFindHandler::new(self.state.clone()))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(CraniumRequestHandler::new(self.state.clone()))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(CraniumKeyboardHandler::new(self.state.clone()))
        }
    }
}

wrap_life_span_handler! {
    struct CraniumLifeSpanHandler {
        tab_id: String,
        state: SharedCefState,
    }

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            // Intercept unsolicited Chrome windows spawned by extension installs / chrome.tabs.create
            // and redirect their URL into a managed Cranium tab instead of leaving a stray Chromium window.
            if self.tab_id == "__chrome_unmanaged__" {
                let url = browser
                    .main_frame()
                    .map(|f| CefString::from(&f.url()).to_string())
                    .unwrap_or_default();
                if !url.is_empty() && url != "about:blank" {
                    let _ = self.state.tx.send(CefEvent::OpenPopupUrl {
                        tab_id: String::new(),
                        url,
                    });
                    self.state.trigger_repaint();
                }
                if let Some(host) = browser.host() {
                    host.close_browser(1);
                }
                return;
            }
            let browser_id = browser.identifier();
            let hwnd = browser
                .host()
                .map(|h| h.window_handle().0 as isize)
                .unwrap_or(0);
            if let Ok(mut map) = self.state.browser_to_tab.lock() {
                map.insert(browser_id, self.tab_id.clone());
            }
            if let Ok(mut bmap) = self.state.created_browsers.lock() {
                bmap.insert(self.tab_id.clone(), browser.clone());
            }
            let _ = self.state.tx.send(CefEvent::BrowserCreated {
                tab_id: self.tab_id.clone(),
                browser_id,
                hwnd,
            });
        }

        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            if !url.is_empty() && url != "about:blank" {
                let tab_id = self.state.tab_id_for(browser).unwrap_or_else(|| self.tab_id.clone());
                let _ = self.state.tx.send(CefEvent::OpenPopupUrl { tab_id, url });
                self.state.trigger_repaint();
            }
            1 // Cancel native popup window; Cranium opens it as a managed tab
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            if let Some(b) = browser {
                if let Some(host) = b.host() {
                    let hwnd_raw = host.window_handle().0 as isize;
                    crate::win_hwnd::destroy_child_browser_hwnd(hwnd_raw);
                }
            }
            1 // Child HWND destroyed directly; prevent CEF from sending WM_CLOSE to main host window
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                let id = browser.identifier();
                let removed = self.state.browser_to_tab.lock().ok().and_then(|mut m| m.remove(&id));
                if let Some(tab_id) = removed {
                    let _ = self.state.tx.send(CefEvent::BrowserClosed { tab_id });
                }
            }
        }
    }
}

wrap_display_handler! {
    struct CraniumDisplayHandler {
        state: SharedCefState,
    }

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(tab_id) = self.state.tab_id_for(browser) {
                let title = title.map(CefString::to_string).unwrap_or_default();
                let _ = self.state.tx.send(CefEvent::TitleChanged { tab_id, title });
            }
        }

        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let is_main = frame.map(|f| f.is_main() != 0).unwrap_or(true);
            if !is_main {
                return;
            }
            if let Some(tab_id) = self.state.tab_id_for(browser) {
                let url = url.map(CefString::to_string).unwrap_or_default();
                let _ = self.state.tx.send(CefEvent::AddressChanged { tab_id, url });
            }
        }

        fn on_loading_progress_change(&self, browser: Option<&mut Browser>, progress: f64) {
            if let Some(tab_id) = self.state.tab_id_for(browser) {
                let _ = self.state.tx.send(CefEvent::LoadingProgress {
                    tab_id,
                    progress: progress as f32,
                });
            }
        }

        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: cef::LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if let Some(msg) = message.map(CefString::to_string) {
                if let Some(rest) = msg.strip_prefix("__cranium_swipe:") {
                    let mut parts = rest.split(':');
                    let dx = parts.next().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                    let dy = parts.next().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                    crate::win_hwnd::record_vwheel(dy);
                    crate::win_hwnd::record_hwheel(dx);
                    return 1;
                }
            }
            0
        }
    }
}

wrap_load_handler! {
    struct CraniumLoadHandler {
        state: SharedCefState,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if let Some(tab_id) = self.state.tab_id_for(browser) {
                let _ = self.state.tx.send(CefEvent::LoadingStateChanged {
                    tab_id,
                    is_loading: is_loading != 0,
                    can_go_back: can_go_back != 0,
                    can_go_forward: can_go_forward != 0,
                });
            }
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: ::std::os::raw::c_int,
        ) {
            if let Some(frame) = frame {
                if frame.is_main() != 0 {
                    let js = CefString::from(
                        "(()=>{if(window.__craniumSwipeBound)return;window.__craniumSwipeBound=true;\
window.addEventListener('wheel',function(e){\
if(e.shiftKey||Math.abs(e.deltaX)<2||Math.abs(e.deltaX)<=Math.abs(e.deltaY)*1.1)return;\
var root=document.scrollingElement||document.documentElement;\
var el=e.target;\
while(el&&el!==document.body&&el!==document.documentElement){\
var st=getComputedStyle(el);\
if((st.overflowX==='auto'||st.overflowX==='scroll')&&el.scrollWidth>el.clientWidth+2){\
if(e.deltaX<0&&el.scrollLeft>1)return;\
if(e.deltaX>0&&el.scrollLeft+el.clientWidth<el.scrollWidth-1)return;\
}\
el=el.parentElement;\
}\
var maxL=Math.max(0,root.scrollWidth-window.innerWidth);\
var atL=root.scrollLeft<=1;\
var atR=root.scrollLeft>=maxL-1;\
if((e.deltaX<0&&atL)||(e.deltaX>0&&atR)){\
console.debug('__cranium_swipe:'+Math.round(e.deltaX*1.35)+':'+Math.round(e.deltaY));\
}\
},{passive:true});})();",
                    );
                    let url = CefString::from("cranium://swipe-hook");
                    frame.execute_java_script(Some(&js), Some(&url), 0);
                }
            }
        }
    }
}

wrap_download_handler! {
    struct CraniumDownloadHandler {
        state: SharedCefState,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let name = suggested_name
                .map(CefString::to_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "download.bin".to_string());
            let target = self.state.downloads_dir.join(&name);
            let target_str = target.to_string_lossy().to_string();

            if let Some(item) = download_item {
                let _ = self.state.tx.send(CefEvent::DownloadUpdated {
                    cef_id: item.id(),
                    filename: name,
                    url: CefString::from(&item.url()).to_string(),
                    save_path: target_str.clone(),
                    received_bytes: item.received_bytes(),
                    total_bytes: item.total_bytes(),
                    state: DownloadState::Progressing,
                    is_paused: false,
                });
            }

            if let Some(cb) = callback {
                let path_cef = CefString::from(target_str.as_str());
                cb.cont(Some(&path_cef), 0);
            }
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let cef_id = item.id();
            if let Some(cb) = callback {
                if let Ok(mut map) = self.state.download_callbacks.lock() {
                    map.insert(cef_id, cb.clone());
                }
            }
            let state = if item.is_complete() != 0 {
                DownloadState::Completed
            } else if item.is_canceled() != 0 {
                DownloadState::Cancelled
            } else if item.is_interrupted() != 0 {
                DownloadState::Interrupted
            } else {
                DownloadState::Progressing
            };

            if state != DownloadState::Progressing {
                if let Ok(mut map) = self.state.download_callbacks.lock() {
                    map.remove(&cef_id);
                }
            }

            let save_path = CefString::from(&item.full_path()).to_string();
            let filename = std::path::Path::new(&save_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("download")
                .to_string();

            let _ = self.state.tx.send(CefEvent::DownloadUpdated {
                cef_id,
                filename,
                url: CefString::from(&item.url()).to_string(),
                save_path,
                received_bytes: item.received_bytes(),
                total_bytes: item.total_bytes(),
                state,
                is_paused: false,
            });
        }
    }
}

wrap_find_handler! {
    struct CraniumFindHandler {
        state: SharedCefState,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            if let Some(tab_id) = self.state.tab_id_for(browser) {
                let _ = self.state.tx.send(CefEvent::FindResult {
                    tab_id,
                    matches: count,
                    active_match_ordinal,
                });
            }
        }
    }
}

wrap_request_handler! {
    struct CraniumRequestHandler {
        state: SharedCefState,
    }

    impl RequestHandler {
        fn on_open_urlfrom_tab(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            if !url.is_empty() && url != "about:blank" {
                let tab_id = self.state.tab_id_for(browser).unwrap_or_default();
                let _ = self.state.tx.send(CefEvent::OpenPopupUrl { tab_id, url });
                self.state.trigger_repaint();
            }
            1 // Open inside Cranium as a managed tab instead of spawning a default Chrome window
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(CraniumResourceRequestHandler::new(self.state.clone()))
        }
    }
}

wrap_resource_request_handler! {
    struct CraniumResourceRequestHandler {
        state: SharedCefState,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            if !self.state.ad_block_enabled.load(Ordering::Relaxed) {
                return ReturnValue::CONTINUE;
            }
            if let Some(req) = request {
                if req.resource_type() != ResourceType::MAIN_FRAME {
                    let url = CefString::from(&req.url()).to_string();
                    if should_block_url(&url) {
                        if let Some(tab_id) = self.state.tab_id_for(browser) {
                            let _ = self.state.tx.send(CefEvent::TrackerBlocked { tab_id });
                        }
                        return ReturnValue::CANCEL;
                    }
                }
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_keyboard_handler! {
    struct CraniumKeyboardHandler {
        state: SharedCefState,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(ev) = event else { return 0 };
            let ctrl = (ev.modifiers & sys::cef_event_flags_t::EVENTFLAG_CONTROL_DOWN.0 as u32) != 0;
            let shift = (ev.modifiers & sys::cef_event_flags_t::EVENTFLAG_SHIFT_DOWN.0 as u32) != 0;
            let alt = (ev.modifiers & sys::cef_event_flags_t::EVENTFLAG_ALT_DOWN.0 as u32) != 0;
            if ev.type_ == KeyEventType::CHAR {
                // Swallow Ctrl+letter control chars so Chromium/Windows never emits an error beep
                if ctrl && !alt && ev.character < 0x20 {
                    return 1;
                }
                return 0;
            }
            if ev.type_ != KeyEventType::RAWKEYDOWN && ev.type_ != KeyEventType::KEYDOWN {
                return 0;
            }
            let vk = ev.windows_key_code;

            let action = match (ctrl, shift, alt, vk) {
                (false, false, false, 0x7B) | (true, true, false, 0x49) => Some(PageShortcutAction::DevTools), // F12 or Ctrl+Shift+I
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
            };

            if let Some(act) = action {
                let _ = self.state.tx.send(CefEvent::PageShortcut { action: act });
                self.state.trigger_repaint();
                return 1;
            }
            0
        }
    }
}
