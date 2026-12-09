use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use cranium_cef::{
    apply_child_layouts, clear_hwheel_accum, pump_cef_events, take_sidebar_hwheel_delta, CefEngine,
    CefEvent, ChildHwndLayout, ContextCommand, PageShortcutAction,
};
use cranium_core::{
    clamp_sidebar_width, clamp_split_ratio, compute_viewport_bounds, is_internal_page_url, now_ms,
    resolve_navigation_input, AppSettings, BookmarkEntry, DownloadItem, DownloadState, EdgeSwipeState, FindState, Folder, HistoryEntry, LibraryTab, OverlayKind,
    PersistedWorkspace, Profile, Rect as CoreRect, SitePermissionRule, Space, SplitOrientation,
    Spring, SslStatus, StorageService, SwipeDirection, Tab, TabLayoutMode, TabSection,
    ToastMessage, ViewportLayoutInput, SPLIT_PANE_TOOLBAR_HEIGHT,
};
use egui::{Key, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use uuid::Uuid;

use crate::favicons::FaviconCache;
use crate::suggest::SuggestClient;
use crate::ui::actions::UiAction;
use crate::ui::browser_dialogs::{
    draw_hover_status_pill, draw_js_dialog_modal, draw_load_error_page, draw_permission_prompt,
    origin_host, permission_label, PendingJsDialog, PendingPermission, TabLoadError,
};
use crate::ui::command_bar::{draw_command_bar, CommandBarUiState};
use crate::ui::downloads::{draw_downloads_full_page, draw_downloads_popover};
use crate::ui::edge_peek::{draw_edge_peek, draw_toast};
use crate::ui::extensions::{
    discover_installed_extensions, draw_extensions_popover, InstalledExtension,
};
use crate::ui::find_bar::draw_find_bar;
use crate::ui::library::{draw_history_full_page, draw_library_overlay, LibraryUiState};
use crate::ui::settings::{draw_settings_modal, SettingsUiState};
use crate::ui::sidebar::{draw_sidebar, SidebarUiState};
use crate::ui::space_editor::{draw_space_editor, SpaceEditorUiState};
use crate::ui::ssl_popover::draw_ssl_popover;
use crate::ui::theme::{apply_egui_visuals, CraniumPalette};
use crate::ui::top_bar::draw_top_bar;
use crate::ui::viewport::draw_viewport_stage;
use crate::ui::{clear_overlay_cutouts, take_overlay_cutouts};
use crate::win32_chrome::{
    apply_vibrancy, clear_caption_drag_rects, copy_text_to_clipboard, ensure_focus_for_mode,
    focus_hwnd, get_client_size, install_borderless_aero_snap, is_os_dark_mode,
    poll_horizontal_swipe, register_host_repaint_cb, set_command_bar_open, show_in_explorer,
    start_native_drag, take_child_hwnd_clicked, take_host_edit_shortcuts, take_host_shortcuts,
};

/// Clamps continuous touchpad swipe position to at most ±1 Space from the locked gesture `anchor`,
/// applying subtle rubber-band attenuation past ±0.82 so rapid swipes feel tactile yet cannot skip multiple Spaces.
pub fn step_space_swipe_pos(current: f32, anchor: usize, space_count: usize, delta_raw: i32) -> f32 {
    if space_count <= 1 {
        return 0.0;
    }
    let max_idx = space_count - 1;
    let min_pos = anchor.saturating_sub(1) as f32;
    let max_pos = (anchor + 1).min(max_idx) as f32;
    let dist_from_anchor = (current - anchor as f32).abs();
    let resistance = if dist_from_anchor > 0.72 { 0.38 } else { 1.0 };
    // Responsive, smooth precision trackpad curve for fluid Space switching
    let step = (delta_raw as f32 / 640.0) * resistance;
    (current + step).clamp(min_pos, max_pos)
}

/// Resolves settled Space index, strictly capped within `[anchor - 1 ..= anchor + 1]`.
pub fn resolve_space_swipe_target(pos: f32, anchor: usize, space_count: usize) -> usize {
    if space_count <= 1 {
        return 0;
    }
    let max_idx = space_count - 1;
    let min_idx = anchor.saturating_sub(1);
    let max_allowed = (anchor + 1).min(max_idx);
    let offset = pos - anchor as f32;
    let raw = if offset > 0.30 {
        (anchor + 1).min(max_idx)
    } else if offset < -0.30 {
        anchor.saturating_sub(1)
    } else {
        anchor
    };
    raw.clamp(min_idx, max_allowed)
}

#[derive(Debug, Clone)]
struct ClosedTabRecord {
    space_id: String,
    section: TabSection,
    url: String,
    title: String,
}

pub struct CraniumApp {
    host_hwnd: isize,
    storage: StorageService,
    cef: CefEngine,
    suggest: SuggestClient,
    favicons: FaviconCache,

    settings: AppSettings,
    spaces: Vec<Space>,
    active_space_id: String,
    folders: Vec<Folder>,
    tabs: Vec<Tab>,
    profiles: Vec<Profile>,
    downloads: Vec<DownloadItem>,
    bookmarks: Vec<BookmarkEntry>,
    history: Vec<HistoryEntry>,
    closed_tabs: Vec<ClosedTabRecord>,

    overlay: OverlayKind,
    find: FindState,
    edge_swipe: EdgeSwipeState,
    toast: Option<ToastMessage>,

    sidebar_spring: Spring,
    space_transition: Spring,
    prev_space_theme_id: Option<String>,
    os_dark: bool,
    last_frame_time: Instant,
    last_hibernation_check: Instant,
    last_layouts: Vec<ChildHwndLayout>,
    wgpu_format: Option<eframe::wgpu::TextureFormat>,

    sidebar_ui: SidebarUiState,
    cmd_ui: CommandBarUiState,
    find_focus_requested: bool,
    lib_ui: LibraryUiState,
    downloads_search: String,
    installed_extensions: Vec<InstalledExtension>,
    devtools_tab_key: Option<String>,
    devtools_width: f32,
    last_stage_rect: CoreRect,
    settings_ui: SettingsUiState,
    space_ui: SpaceEditorUiState,
    is_private_mode: bool,
    compact_peek_open: bool,
    hover_status: Option<String>,
    tab_errors: HashMap<String, TabLoadError>,
    js_dialog_queue: VecDeque<PendingJsDialog>,
    permission_queue: VecDeque<PendingPermission>,
    site_permissions: Vec<SitePermissionRule>,
}

fn canonical_fav_key(tab: &Tab) -> String {
    let base = if !tab.origin_url.is_empty() {
        tab.origin_url.as_str()
    } else {
        tab.url.as_str()
    };
    format!("shared_fav::{}", base.trim_end_matches('/').to_ascii_lowercase())
}

fn install_windows_segoe_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let crisp_hinted = egui::epaint::text::FontTweak {
        hinting: Some(true),
        hinting_target: egui::epaint::text::HintingTarget::Smooth(
            egui::epaint::text::SmoothHinting {
                light: false,
                symmetric_rendering: false,
                preserve_linear_metrics: false,
            },
        ),
        subpixel_binning: Some(false),
        ..Default::default()
    };
    let with_tweak = |bytes: &'static [u8]| {
        let mut fd = egui::FontData::from_static(bytes);
        fd.tweak = crisp_hinted.clone();
        std::sync::Arc::new(fd)
    };
    fonts.font_data.insert(
        "manrope_medium".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/Manrope-Medium.ttf")),
    );
    fonts.font_data.insert(
        "manrope_semibold".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/Manrope-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        "geist_light".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/Geist-Light.ttf")),
    );
    fonts.font_data.insert(
        "geist_regular".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/Geist-Regular.ttf")),
    );
    fonts.font_data.insert(
        "geist_medium".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/Geist-Medium.ttf")),
    );
    fonts.font_data.insert(
        "geist_mono_regular".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/GeistMono-Regular.ttf")),
    );
    fonts.font_data.insert(
        "geist_mono_medium".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/GeistMono-Medium.ttf")),
    );
    fonts.font_data.insert(
        "space_grotesk_medium".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf")),
    );
    fonts.font_data.insert(
        "space_grotesk_semibold".to_owned(),
        with_tweak(include_bytes!("../assets/fonts/SpaceGrotesk-SemiBold.ttf")),
    );

    // Load native Windows TrueType-hinted fonts (Segoe UI Regular & Bold) for razor-sharp UI labels
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        let mut fd = egui::FontData::from_owned(bytes);
        fd.tweak = crisp_hinted.clone();
        fonts.font_data.insert("segoe_ui".to_owned(), std::sync::Arc::new(fd));
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        let mut fd = egui::FontData::from_owned(bytes);
        fd.tweak = crisp_hinted.clone();
        fonts
            .font_data
            .insert("segoe_ui_bold".to_owned(), std::sync::Arc::new(fd));
    }

    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        if fonts.font_data.contains_key("segoe_ui") {
            prop.insert(0, "segoe_ui".to_owned());
            prop.insert(1, "manrope_medium".to_owned());
            prop.insert(2, "geist_regular".to_owned());
        } else {
            prop.insert(0, "manrope_medium".to_owned());
            prop.insert(1, "geist_regular".to_owned());
        }
    }
    if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        mono.insert(0, "geist_mono_regular".to_owned());
        mono.insert(1, "geist_mono_medium".to_owned());
    }
    fonts.families.insert(
        egui::FontFamily::Name("url_manrope".into()),
        vec![
            "manrope_medium".to_owned(),
            "segoe_ui".to_owned(),
            "geist_medium".to_owned(),
        ],
    );
    fonts.families.insert(
        egui::FontFamily::Name("url_manrope_semibold".into()),
        vec![
            "manrope_semibold".to_owned(),
            "segoe_ui_bold".to_owned(),
            "manrope_medium".to_owned(),
        ],
    );
    fonts.families.insert(
        egui::FontFamily::Name("light".into()),
        vec!["geist_light".to_owned(), "segoe_ui".to_owned()],
    );
    fonts.families.insert(
        egui::FontFamily::Name("medium".into()),
        vec![
            "segoe_ui".to_owned(),
            "manrope_medium".to_owned(),
            "geist_medium".to_owned(),
        ],
    );
    fonts.families.insert(
        egui::FontFamily::Name("semibold".into()),
        vec![
            "segoe_ui_bold".to_owned(),
            "manrope_semibold".to_owned(),
            "manrope_medium".to_owned(),
        ],
    );
    fonts.families.insert(
        egui::FontFamily::Name("display".into()),
        vec![
            "manrope_semibold".to_owned(),
            "segoe_ui_bold".to_owned(),
            "space_grotesk_semibold".to_owned(),
        ],
    );

    ctx.set_fonts(fonts);
    ctx.tessellation_options_mut(|opts| {
        opts.feathering = false;
        opts.round_text_to_pixels = true;
        opts.round_line_segments_to_pixels = true;
        opts.bezier_tolerance = 0.02;
    });
}

impl CraniumApp {
    pub fn new(cc: &eframe::CreationContext<'_>, storage: StorageService) -> Self {
        install_windows_segoe_font(&cc.egui_ctx);
        let settings = storage.load_settings();
        let ws = storage.load_workspace();
        let downloads = storage.load_downloads();
        let bookmarks = storage.list_bookmarks();
        let history = storage.list_history(500);

        let downloads_dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| storage.data_dir().join("downloads"));

        let cef = CefEngine::new(
            storage.data_dir().to_path_buf(),
            downloads_dir,
            settings.ad_block_enabled,
        );
        let repaint_ctx = cc.egui_ctx.clone();
        cef.set_repaint_callback(move || {
            repaint_ctx.request_repaint();
        });
        let host_repaint_ctx = cc.egui_ctx.clone();
        register_host_repaint_cb(move || {
            host_repaint_ctx.request_repaint();
        });

        let os_dark = is_os_dark_mode();
        let is_dark = match settings.theme {
            cranium_core::ThemeMode::Dark => true,
            cranium_core::ThemeMode::Light => false,
            cranium_core::ThemeMode::System => os_dark,
        };

        let host_hwnd = cc
            .window_handle()
            .ok()
            .and_then(|wh| match wh.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
                _ => None,
            })
            .unwrap_or(0);

        install_borderless_aero_snap(host_hwnd);
        apply_vibrancy(cc, settings.vibrancy_material, is_dark);

        let initial_sb_w = if settings.tab_layout == TabLayoutMode::Sidebar && !settings.sidebar_collapsed {
            settings.sidebar_width
        } else {
            0.0
        };

        let favicons = FaviconCache::new(storage.data_dir());
        let site_permissions = storage.list_site_permissions();
        let wgpu_format = cc.wgpu_render_state.as_ref().map(|rs| rs.target_format);

        Self {
            host_hwnd,
            storage,
            cef,
            suggest: SuggestClient::default(),
            favicons,
            settings,
            spaces: ws.spaces,
            active_space_id: ws.active_space_id,
            folders: ws.folders,
            tabs: ws.tabs,
            profiles: ws.profiles,
            downloads,
            bookmarks,
            history,
            closed_tabs: Vec::new(),
            overlay: OverlayKind::None,
            find: FindState::default(),
            edge_swipe: EdgeSwipeState::default(),
            toast: None,
            sidebar_spring: Spring::mac_ui(initial_sb_w),
            space_transition: Spring::mac_ui(1.0),
            prev_space_theme_id: None,
            os_dark,
            last_frame_time: Instant::now(),
            last_hibernation_check: Instant::now(),
            last_layouts: Vec::new(),
            wgpu_format,
            sidebar_ui: SidebarUiState::default(),
            cmd_ui: CommandBarUiState::default(),
            find_focus_requested: false,
            lib_ui: LibraryUiState::default(),
            downloads_search: String::new(),
            installed_extensions: Vec::new(),
            devtools_tab_key: None,
            devtools_width: 420.0,
            last_stage_rect: CoreRect {
                x: 260.0,
                y: 34.0,
                width: 900.0,
                height: 700.0,
            },
            settings_ui: SettingsUiState::default(),
            space_ui: SpaceEditorUiState::default(),
            is_private_mode: false,
            compact_peek_open: false,
            hover_status: None,
            tab_errors: HashMap::new(),
            js_dialog_queue: VecDeque::new(),
            permission_queue: VecDeque::new(),
            site_permissions,
        }
    }

    /// Returns the CEF browser key for a tab.
    /// When `shared_favorites_across_spaces` is enabled, Favorites with the same origin URL
    /// across different Spaces share ONE live Chromium browser instance (100% shared state & memory).
    fn cef_key_for_tab_ref(&self, tab: &Tab) -> String {
        if self.settings.shared_favorites_across_spaces && tab.section == TabSection::Favorite {
            canonical_fav_key(tab)
        } else {
            tab.id.clone()
        }
    }

    fn cef_key_for_tab(&self, tab_id: &str) -> String {
        self.tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| self.cef_key_for_tab_ref(t))
            .unwrap_or_else(|| tab_id.to_string())
    }

    fn matches_cef_key(&self, tab: &Tab, cef_key: &str) -> bool {
        tab.id == cef_key || self.cef_key_for_tab_ref(tab) == cef_key
    }

    fn save_workspace(&self) {
        self.storage.save_workspace(&PersistedWorkspace {
            spaces: self.spaces.clone(),
            active_space_id: self.active_space_id.clone(),
            folders: self.folders.clone(),
            tabs: self.tabs.clone(),
            profiles: self.profiles.clone(),
        });
    }

    /// Mirrors Favorite tiles across all Spaces when `shared_favorites_across_spaces` is enabled.
    /// When `merge_union` is true (initial toggle ON), collects unique Favorites across every Space
    /// first so no existing user Favorite is lost.
    fn sync_shared_favorites(&mut self, source_space_id: &str, merge_union: bool) {
        if !self.settings.shared_favorites_across_spaces || self.spaces.is_empty() {
            return;
        }
        let canon_key = |t: &Tab| -> String {
            let u = if !t.origin_url.is_empty() {
                t.origin_url.as_str()
            } else {
                t.url.as_str()
            };
            u.trim_end_matches('/').to_ascii_lowercase()
        };

        let mut src_favs: Vec<Tab> = self
            .tabs
            .iter()
            .filter(|t| t.space_id == source_space_id && t.section == TabSection::Favorite)
            .cloned()
            .collect();
        src_favs.sort_by_key(|t| t.order);

        let mut template: Vec<(String, String, String, i32)> = Vec::new();
        for f in &src_favs {
            let k = canon_key(f);
            if !k.is_empty() && !template.iter().any(|(tk, _, _, _)| tk == &k) {
                let url = if !f.origin_url.is_empty() {
                    f.origin_url.clone()
                } else {
                    f.url.clone()
                };
                template.push((k, f.title.clone(), url, template.len() as i32));
            }
        }

        if merge_union {
            let mut others: Vec<Tab> = self
                .tabs
                .iter()
                .filter(|t| t.space_id != source_space_id && t.section == TabSection::Favorite)
                .cloned()
                .collect();
            others.sort_by_key(|t| t.order);
            for f in &others {
                let k = canon_key(f);
                if !k.is_empty() && !template.iter().any(|(tk, _, _, _)| tk == &k) {
                    let url = if !f.origin_url.is_empty() {
                        f.origin_url.clone()
                    } else {
                        f.url.clone()
                    };
                    template.push((k, f.title.clone(), url, template.len() as i32));
                }
            }
        }

        let space_ids: Vec<String> = self.spaces.iter().map(|s| s.id.clone()).collect();
        for sid in space_ids {
            if !merge_union && sid == source_space_id {
                // Keep exact order in source space
                for (k, _, _, ord) in &template {
                    if let Some(t) = self.tabs.iter_mut().find(|t| {
                        t.space_id == sid && t.section == TabSection::Favorite && &canon_key(t) == k
                    }) {
                        t.order = *ord;
                    }
                }
                continue;
            }
            // Remove mirrored favorites in non-source spaces when removed/demoted in source space
            // (never turn them into Today tabs in other spaces!)
            if !merge_union {
                let removed_ids: Vec<String> = self
                    .tabs
                    .iter()
                    .filter(|t| {
                        t.space_id == sid
                            && t.section == TabSection::Favorite
                            && !template.iter().any(|(tk, _, _, _)| tk == &canon_key(t))
                    })
                    .map(|t| t.id.clone())
                    .collect();
                if !removed_ids.is_empty() {
                    self.tabs.retain(|t| !removed_ids.contains(&t.id));
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == sid) {
                        sp.split_tab_ids.retain(|id| !removed_ids.contains(id));
                        if sp.split_tab_ids.len() < 2 {
                            sp.split_tab_ids.clear();
                        }
                        if sp
                            .active_tab_id
                            .as_ref()
                            .map(|aid| removed_ids.contains(aid))
                            .unwrap_or(false)
                        {
                            sp.active_tab_id = self
                                .tabs
                                .iter()
                                .filter(|t| t.space_id == sp.id && !t.is_hibernated)
                                .max_by_key(|t| t.last_active_ms)
                                .or_else(|| self.tabs.iter().find(|t| t.space_id == sp.id))
                                .map(|t| t.id.clone());
                        }
                    }
                }
            }
            for (k, title, url, ord) in &template {
                if let Some(existing) = self.tabs.iter_mut().find(|t| {
                    t.space_id == sid && t.section == TabSection::Favorite && &canon_key(t) == k
                }) {
                    existing.order = *ord;
                } else {
                    self.tabs.push(Tab {
                        id: Uuid::new_v4().to_string(),
                        space_id: sid.clone(),
                        folder_id: None,
                        section: TabSection::Favorite,
                        title: title.clone(),
                        url: url.clone(),
                        origin_url: url.clone(),
                        is_loading: false,
                        progress: 1.0,
                        can_go_back: false,
                        can_go_forward: false,
                        is_audible: false,
                        is_muted: false,
                        is_hibernated: true,
                        is_reader_mode: false,
                        zoom_level: 0.0,
                        last_active_ms: now_ms(),
                        order: *ord,
                        ssl: SslStatus::from_url(url, 0),
                    });
                }
            }
        }
    }

    fn active_space(&self) -> Option<&Space> {
        self.spaces
            .iter()
            .find(|s| s.id == self.active_space_id)
            .or_else(|| self.spaces.first())
    }

    fn active_tab_id(&self) -> Option<String> {
        self.active_space().and_then(|s| s.active_tab_id.clone())
    }

    fn visible_pane_tab_ids(&self) -> Vec<String> {
        let Some(sp) = self.active_space() else {
            return Vec::new();
        };
        let split_valid: Vec<String> = sp
            .split_tab_ids
            .iter()
            .filter(|id| self.tabs.iter().any(|t| &t.id == *id))
            .take(2)
            .cloned()
            .collect();
        if split_valid.len() >= 2 {
            return split_valid;
        }
        if let Some(act) = &sp.active_tab_id {
            if self.tabs.iter().any(|t| &t.id == act) {
                return vec![act.clone()];
            }
        }
        Vec::new()
    }

    fn show_toast(&mut self, text: impl Into<String>, now_sec: f64) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            expires_at_sec: now_sec + 2.2,
        });
    }

    fn devtools_phys_rect(&self, ctx: &egui::Context) -> CoreRect {
        let screen = ctx.viewport_rect();
        let (sx, sy) = if let Some((cw, ch)) = get_client_size(self.host_hwnd) {
            if screen.width() > 1.0 && screen.height() > 1.0 && cw > 0 && ch > 0 {
                (cw as f32 / screen.width(), ch as f32 / screen.height())
            } else {
                let p = ctx.pixels_per_point();
                (p, p)
            }
        } else {
            let p = ctx.pixels_per_point();
            (p, p)
        };
        let st = self.last_stage_rect;
        let dev_w = self.devtools_width.min((st.width * 0.48).max(260.0));
        CoreRect {
            x: (st.x + st.width - dev_w) * sx,
            y: st.y * sy,
            width: dev_w * sx,
            height: st.height.max(120.0) * sy,
        }
    }

    fn process_cef_events(&mut self, ctx: &egui::Context, now_sec: f64, actions: &mut Vec<UiAction>) {
        let events = self.cef.poll_events();
        let mut workspace_dirty = false;
        let mut downloads_dirty = false;

        for ev in events {
            match ev {
                CefEvent::BrowserCreated { tab_id, .. } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.is_hibernated = false;
                        }
                    }
                }
                CefEvent::BrowserClosed { tab_id } => {
                    if self
                        .devtools_tab_key
                        .as_deref()
                        .map(|k| format!("{k}-devtools") == tab_id)
                        .unwrap_or(false)
                    {
                        self.devtools_tab_key = None;
                    }
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.is_hibernated = true;
                            tab.is_loading = false;
                        }
                    }
                }
                CefEvent::TitleChanged { tab_id, title } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    let mut recorded_url: Option<String> = None;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.title = title.clone();
                            if recorded_url.is_none() {
                                recorded_url = Some(tab.url.clone());
                            }
                            workspace_dirty = true;
                        }
                    }
                    if let Some(u) = recorded_url {
                        self.storage.record_history(&u, &title);
                        self.history = self.storage.list_history(500);
                    }
                }
                CefEvent::AddressChanged { tab_id, url } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    let mut cleared_ids = Vec::new();
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.url = url.clone();
                            tab.ssl = SslStatus::from_url(&url, 0);
                            cleared_ids.push(tab.id.clone());
                            workspace_dirty = true;
                        }
                    }
                    for id in cleared_ids {
                        self.tab_errors.remove(&id);
                    }
                }
                CefEvent::LoadingStateChanged {
                    tab_id,
                    is_loading,
                    can_go_back,
                    can_go_forward,
                } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    let active_hit = self
                        .active_tab_id()
                        .map(|id| self.cef_key_for_tab(&id) == tab_id)
                        .unwrap_or(false);
                    if active_hit && is_loading {
                        self.hover_status = None;
                    }
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.is_loading = is_loading;
                            tab.can_go_back = can_go_back;
                            tab.can_go_forward = can_go_forward;
                            if !is_loading {
                                tab.progress = 1.0;
                            }
                        }
                    }
                }
                CefEvent::LoadingProgress { tab_id, progress } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.progress = progress;
                        }
                    }
                }
                CefEvent::TrackerBlocked { tab_id } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.ssl.blocked_trackers += 1;
                        }
                    }
                }
                CefEvent::FindResult {
                    matches,
                    active_match_ordinal,
                    ..
                } => {
                    self.find.matches = matches;
                    self.find.active_match_ordinal = active_match_ordinal;
                }
                CefEvent::OpenPopupUrl { tab_id, url } => {
                    let _ = tab_id;
                    actions.push(UiAction::CreateTab {
                        url,
                        section: TabSection::Today,
                        activate: true,
                        in_split: false,
                    });
                }
                CefEvent::DownloadUpdated {
                    cef_id,
                    filename,
                    url,
                    save_path,
                    received_bytes,
                    total_bytes,
                    state,
                    is_paused,
                } => {
                    if let Some(existing) = self.downloads.iter_mut().find(|d| d.cef_id == cef_id) {
                        existing.save_path = if save_path.is_empty() {
                            existing.save_path.clone()
                        } else {
                            save_path
                        };
                        if !filename.is_empty() {
                            existing.filename = filename.clone();
                        }
                        existing.received_bytes = received_bytes;
                        existing.total_bytes = total_bytes;
                        existing.state = state;
                        existing.is_paused = is_paused;
                    } else {
                        self.downloads.insert(
                            0,
                            DownloadItem {
                                id: Uuid::new_v4().to_string(),
                                cef_id,
                                filename: filename.clone(),
                                url,
                                save_path,
                                received_bytes,
                                total_bytes,
                                state,
                                is_paused,
                                started_ms: now_ms(),
                            },
                        );
                    }
                    if state == DownloadState::Completed {
                        self.sidebar_ui.last_download_complete_sec = now_sec;
                        self.show_toast(format!("Downloaded {filename}"), now_sec);
                    }
                    downloads_dirty = true;
                }
                CefEvent::PageShortcut { action } => {
                    self.dispatch_page_shortcut(action, actions);
                }
                CefEvent::FaviconUrls { tab_id, urls } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    if let Some(tab) = self.tabs.iter().find(|t| {
                        t.id == tab_id
                            || (shared_fav
                                && t.section == TabSection::Favorite
                                && canonical_fav_key(t) == tab_id)
                    }) {
                        self.favicons.seed_favicon_urls(&tab.url, &urls);
                    }
                }
                CefEvent::StatusMessage { tab_id, text } => {
                    let active_hit = self
                        .active_tab_id()
                        .map(|id| self.cef_key_for_tab(&id) == tab_id)
                        .unwrap_or(false);
                    if active_hit {
                        let trimmed = text.trim();
                        self.hover_status = (!trimmed.is_empty()).then(|| trimmed.to_string());
                    }
                }
                CefEvent::LoadError {
                    tab_id,
                    error_code,
                    error_text,
                    failed_url,
                } => {
                    let shared_fav = self.settings.shared_favorites_across_spaces;
                    for tab in &mut self.tabs {
                        if tab.id == tab_id
                            || (shared_fav
                                && tab.section == TabSection::Favorite
                                && canonical_fav_key(tab) == tab_id)
                        {
                            tab.is_loading = false;
                            self.tab_errors.insert(
                                tab.id.clone(),
                                TabLoadError {
                                    error_code,
                                    error_text: error_text.clone(),
                                    failed_url: failed_url.clone(),
                                },
                            );
                        }
                    }
                }
                CefEvent::JsDialogRequest {
                    id,
                    tab_id,
                    origin_url,
                    kind,
                    message,
                    default_prompt,
                } => {
                    self.js_dialog_queue.push_back(PendingJsDialog {
                        id,
                        tab_id,
                        origin_url,
                        kind,
                        message,
                        input_buf: default_prompt,
                    });
                }
                CefEvent::PermissionPrompt {
                    id,
                    tab_id,
                    origin_url,
                    permissions_mask,
                    is_media,
                } => {
                    let host = origin_host(&origin_url);
                    let perm_name = permission_label(permissions_mask, is_media);
                    if let Some(saved_allow) = self.storage.get_site_permission(&host, perm_name) {
                        self.cef.respond_permission_prompt(
                            id,
                            saved_allow,
                            is_media,
                            permissions_mask,
                        );
                    } else {
                        self.permission_queue.push_back(PendingPermission {
                            id,
                            tab_id,
                            origin_url,
                            permissions_mask,
                            is_media,
                            remember: true,
                        });
                    }
                }
                CefEvent::ContextMenuCommand { tab_id, cmd } => match cmd {
                    ContextCommand::OpenLinkNewTab(url) => actions.push(UiAction::CreateTab {
                        url,
                        section: TabSection::Today,
                        activate: true,
                        in_split: false,
                    }),
                    ContextCommand::OpenLinkSplitView(url) => actions.push(UiAction::CreateTab {
                        url,
                        section: TabSection::Today,
                        activate: true,
                        in_split: true,
                    }),
                    ContextCommand::InspectElement { x, y } => {
                        if let Some(old_key) = self.devtools_tab_key.take() {
                            if old_key != tab_id {
                                self.cef.close_devtools(&old_key);
                            }
                        }
                        let dev_phys = self.devtools_phys_rect(ctx);
                        self.cef
                            .open_devtools_at(&tab_id, self.host_hwnd, dev_phys, Some((x, y)));
                        self.devtools_tab_key = Some(tab_id);
                    }
                    ContextCommand::ViewSource(url) => actions.push(UiAction::CreateTab {
                        url: format!("view-source:{url}"),
                        section: TabSection::Today,
                        activate: true,
                        in_split: false,
                    }),
                    ContextCommand::Print => actions.push(UiAction::PrintPage),
                },
            }
        }

        if workspace_dirty {
            self.save_workspace();
        }
        if downloads_dirty {
            self.storage.save_downloads(&self.downloads);
        }
    }

    fn dispatch_page_shortcut(&mut self, action: PageShortcutAction, actions: &mut Vec<UiAction>) {
        match action {
            PageShortcutAction::CommandBar => {
                self.cmd_ui.initialized_for_open = false;
                actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                    initial_query: String::new(),
                }));
            }
            PageShortcutAction::EditUrl => {
                let url = self
                    .active_tab_id()
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                self.cmd_ui.initialized_for_open = false;
                actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                    initial_query: url,
                }));
            }
            PageShortcutAction::CloseTab => {
                if let Some(id) = self.active_tab_id() {
                    actions.push(UiAction::CloseTab(id));
                }
            }
            PageShortcutAction::ReopenTab => actions.push(UiAction::ReopenClosedTab),
            PageShortcutAction::PinTab => {
                if let Some(id) = self.active_tab_id() {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        let sec = if t.section == TabSection::Pinned {
                            TabSection::Today
                        } else {
                            TabSection::Pinned
                        };
                        actions.push(UiAction::SetTabSection {
                            tab_id: id,
                            section: sec,
                        });
                    }
                }
            }
            PageShortcutAction::ToggleSidebar => actions.push(UiAction::ToggleSidebar),
            PageShortcutAction::FindInPage => {
                actions.push(UiAction::SetOverlay(OverlayKind::FindBar))
            }
            PageShortcutAction::Reload => actions.push(UiAction::Reload { hard: false }),
            PageShortcutAction::HardReload => actions.push(UiAction::Reload { hard: true }),
            PageShortcutAction::CopyUrl => actions.push(UiAction::CopyCurrentUrl),
            PageShortcutAction::History => actions.push(UiAction::OpenInternalTab {
                url: "cranium://history".to_string(),
                title: "History".to_string(),
            }),
            PageShortcutAction::Downloads => actions.push(UiAction::OpenInternalTab {
                url: "cranium://downloads".to_string(),
                title: "Downloads".to_string(),
            }),
            PageShortcutAction::Settings => actions.push(UiAction::OpenInternalTab {
                url: "cranium://settings".to_string(),
                title: "Settings".to_string(),
            }),
            PageShortcutAction::SplitView => actions.push(UiAction::ToggleSplitView),
            PageShortcutAction::Back => actions.push(UiAction::GoBack),
            PageShortcutAction::Forward => actions.push(UiAction::GoForward),
            PageShortcutAction::DevTools => actions.push(UiAction::ToggleDevTools),
            PageShortcutAction::NextTab => self.cycle_tab(1),
            PageShortcutAction::PrevTab => self.cycle_tab(-1),
            PageShortcutAction::ZoomIn => actions.push(UiAction::SetZoomDelta(0.5)),
            PageShortcutAction::ZoomOut => actions.push(UiAction::SetZoomDelta(-0.5)),
            PageShortcutAction::ZoomReset => actions.push(UiAction::ResetZoom),
            PageShortcutAction::ToggleFullscreen => {
                actions.push(UiAction::ToggleFullscreenWindow)
            }
            PageShortcutAction::SwitchSpaceIndex(idx) => {
                if let Some(sp) = self.spaces.get(idx) {
                    actions.push(UiAction::SwitchSpace(sp.id.clone()));
                }
            }
            PageShortcutAction::Print => actions.push(UiAction::PrintPage),
            PageShortcutAction::ViewSource => {
                if let Some(id) = self.active_tab_id() {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        if !is_internal_page_url(&t.url) {
                            actions.push(UiAction::CreateTab {
                                url: format!("view-source:{}", t.url),
                                section: TabSection::Today,
                                activate: true,
                                in_split: false,
                            });
                        }
                    }
                }
            }
            PageShortcutAction::TogglePrivate => actions.push(UiAction::TogglePrivateMode),
        }
    }

    fn open_or_focus_internal_tab(&mut self, target_url: &str, default_title: &str) -> bool {
        let target_lower = target_url.to_ascii_lowercase();
        if let Some(existing_id) = self
            .tabs
            .iter()
            .find(|t| {
                t.space_id == self.active_space_id
                    && t.url.to_ascii_lowercase().starts_with(&target_lower)
            })
            .map(|t| t.id.clone())
        {
            if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                sp.active_tab_id = Some(existing_id.clone());
                if !sp.split_tab_ids.contains(&existing_id) {
                    sp.split_tab_ids.clear();
                }
            }
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == existing_id) {
                t.last_active_ms = now_ms();
                t.is_hibernated = false;
            }
            return true;
        }

        let id = Uuid::new_v4().to_string();
        let next_order = self
            .tabs
            .iter()
            .filter(|t| t.space_id == self.active_space_id)
            .map(|t| t.order)
            .max()
            .unwrap_or(-1)
            + 1;
        let url = target_url.to_string();
        self.tabs.push(Tab {
            id: id.clone(),
            space_id: self.active_space_id.clone(),
            folder_id: None,
            section: TabSection::Today,
            title: default_title.to_string(),
            url: url.clone(),
            origin_url: url.clone(),
            is_loading: false,
            progress: 1.0,
            can_go_back: false,
            can_go_forward: false,
            is_audible: false,
            is_muted: false,
            is_hibernated: false,
            is_reader_mode: false,
            zoom_level: 0.0,
            last_active_ms: now_ms(),
            order: next_order,
            ssl: SslStatus::from_url(&url, 0),
        });
        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
            sp.active_tab_id = Some(id);
            sp.split_tab_ids.clear();
        }
        true
    }

    fn cycle_tab(&mut self, delta: isize) {
        let mut space_tabs: Vec<(i32, u64, String)> = self
            .tabs
            .iter()
            .filter(|t| t.space_id == self.active_space_id)
            .map(|t| (t.order, t.last_active_ms, t.id.clone()))
            .collect();
        if space_tabs.is_empty() {
            return;
        }
        if self.settings.mru_tab_cycling {
            space_tabs.sort_by(|a, b| b.1.cmp(&a.1));
        } else {
            space_tabs.sort_by_key(|(ord, _, _)| *ord);
        }
        let ordered_ids: Vec<String> = space_tabs.into_iter().map(|(_, _, id)| id).collect();
        let cur = self
            .active_tab_id()
            .and_then(|id| ordered_ids.iter().position(|x| x == &id))
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(ordered_ids.len() as isize) as usize;
        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
            sp.active_tab_id = Some(ordered_ids[next].clone());
        }
    }

    fn handle_egui_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        // All Ctrl/Alt/Function browser shortcuts are unified at the raw Win32 WM_KEYDOWN level
        // in win32_chrome.rs (host_hwnd) and CraniumKeyboardHandler (CEF). Only Escape is handled here.
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) && self.overlay != OverlayKind::None {
                actions.push(UiAction::SetOverlay(OverlayKind::None));
            }
        });
    }

    fn run_hibernation_sweep(&mut self) {
        if self.settings.hibernation_minutes == 0 {
            return;
        }
        let cutoff = (self.settings.hibernation_minutes as u64) * 60_000;
        let now = now_ms();
        let visible = self.visible_pane_tab_ids();

        for tab in &mut self.tabs {
            if !tab.is_hibernated
                && !visible.contains(&tab.id)
                && !tab.is_audible
                && tab.section == TabSection::Today
                && now.saturating_sub(tab.last_active_ms) > cutoff
            {
                self.cef.close_tab_browser(&tab.id);
                tab.is_hibernated = true;
            }
        }
    }

    fn apply_actions(
        &mut self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        actions: Vec<UiAction>,
        now_sec: f64,
    ) {
        let mut settings_dirty = false;
        let mut workspace_dirty = false;

        for action in actions {
            match action {
                UiAction::CloseWindow => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                UiAction::MinimizeWindow => {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                UiAction::MaximizeToggleWindow => {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                }
                UiAction::ToggleFullscreenWindow => {
                    let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fs));
                }
                UiAction::StartWindowDrag => {
                    start_native_drag(self.host_hwnd);
                }
                UiAction::ToggleSidebar => {
                    if self.settings.tab_layout != TabLayoutMode::Sidebar {
                        self.settings.tab_layout = TabLayoutMode::Sidebar;
                        self.settings.sidebar_collapsed = false;
                    } else {
                        self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                    }
                    self.sidebar_spring.set_target(if self.settings.sidebar_collapsed {
                        0.0
                    } else {
                        self.settings.sidebar_width
                    });
                    settings_dirty = true;
                }
                UiAction::SetSidebarWidth(w) => {
                    let clamped = clamp_sidebar_width(w);
                    self.settings.sidebar_width = clamped;
                    if !self.settings.sidebar_collapsed && self.settings.tab_layout == TabLayoutMode::Sidebar {
                        self.sidebar_spring.snap(clamped);
                    }
                    settings_dirty = true;
                }
                UiAction::CreateTab {
                    url,
                    section,
                    activate,
                    in_split,
                } => {
                    let lower_u = url.trim().to_ascii_lowercase();
                    let url = match lower_u.as_str() {
                        "chrome://settings" | "about:settings" => "cranium://settings".to_string(),
                        "chrome://downloads" => "cranium://downloads".to_string(),
                        "chrome://history" => "cranium://history".to_string(),
                        "cranium://extensions" => "chrome://extensions".to_string(),
                        _ => url,
                    };
                    let res = resolve_navigation_input(&url, self.settings.search_engine);
                    // If focused split pane is currently an empty "about:blank" placeholder, load into it!
                    let empty_split_target = if !in_split {
                        self.active_space().and_then(|sp| {
                            if sp.split_tab_ids.len() >= 2 {
                                sp.active_tab_id.clone().filter(|aid| {
                                    sp.split_tab_ids.contains(aid)
                                        && self.tabs.iter().any(|t| {
                                            &t.id == aid && (t.url.is_empty() || t.url == "about:blank")
                                        })
                                })
                            } else {
                                None
                            }
                        })
                    } else {
                        None
                    };
                    if let Some(tid) = empty_split_target {
                        let internal = is_internal_page_url(&res.url);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tid) {
                            t.title = res.display_label;
                            t.url = res.url.clone();
                            t.origin_url = res.url.clone();
                            t.ssl = SslStatus::from_url(&res.url, 0);
                            t.is_loading = !internal;
                            t.progress = if internal { 1.0 } else { 0.1 };
                        }
                        if internal {
                            self.cef.close_tab_browser(&tid);
                        } else {
                            self.cef.navigate(&tid, &res.url);
                        }
                        workspace_dirty = true;
                        continue;
                    }
                    let id = Uuid::new_v4().to_string();
                    let internal = is_internal_page_url(&res.url);
                    let next_order = self
                        .tabs
                        .iter()
                        .filter(|t| t.space_id == self.active_space_id)
                        .map(|t| t.order)
                        .max()
                        .unwrap_or(-1)
                        + 1;
                    self.tabs.push(Tab {
                        id: id.clone(),
                        space_id: self.active_space_id.clone(),
                        folder_id: None,
                        section,
                        title: res.display_label,
                        url: res.url.clone(),
                        origin_url: res.url.clone(),
                        is_loading: !internal,
                        progress: if internal { 1.0 } else { 0.1 },
                        can_go_back: false,
                        can_go_forward: false,
                        is_audible: false,
                        is_muted: false,
                        is_hibernated: !internal,
                        is_reader_mode: false,
                        zoom_level: 0.0,
                        last_active_ms: now_ms(),
                        order: next_order,
                        ssl: SslStatus::from_url(&res.url, 0),
                    });
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        if in_split {
                            if let Some(act) = sp.active_tab_id.clone() {
                                sp.split_tab_ids = vec![act, id.clone()];
                            } else {
                                sp.split_tab_ids = vec![id.clone()];
                            }
                            sp.active_tab_id = Some(id);
                        } else if activate {
                            sp.active_tab_id = Some(id);
                        }
                    }
                    if section == TabSection::Favorite {
                        let sid = self.active_space_id.clone();
                        self.sync_shared_favorites(&sid, false);
                    }
                    workspace_dirty = true;
                }
                UiAction::CreateTabInFolder { folder_id } => {
                    let id = Uuid::new_v4().to_string();
                    let next_order = self
                        .tabs
                        .iter()
                        .filter(|t| t.space_id == self.active_space_id)
                        .map(|t| t.order)
                        .max()
                        .unwrap_or(-1)
                        + 1;
                    let url = self.settings.home_url.clone();
                    let res = resolve_navigation_input(&url, self.settings.search_engine);
                    self.tabs.push(Tab {
                        id: id.clone(),
                        space_id: self.active_space_id.clone(),
                        folder_id: Some(folder_id),
                        section: TabSection::Pinned,
                        title: res.display_label,
                        url: res.url.clone(),
                        origin_url: res.url.clone(),
                        is_loading: true,
                        progress: 0.1,
                        can_go_back: false,
                        can_go_forward: false,
                        is_audible: false,
                        is_muted: false,
                        is_hibernated: true,
                        is_reader_mode: false,
                        zoom_level: 0.0,
                        last_active_ms: now_ms(),
                        order: next_order,
                        ssl: SslStatus::from_url(&res.url, 0),
                    });
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        sp.active_tab_id = Some(id);
                    }
                    workspace_dirty = true;
                }
                UiAction::ActivateTab(tab_id) => {
                    if matches!(self.overlay, OverlayKind::Settings(_) | OverlayKind::Library(_)) {
                        self.overlay = OverlayKind::None;
                    }
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.last_active_ms = now_ms();
                        let sp_id = tab.space_id.clone();
                        if sp_id != self.active_space_id {
                            if let Some(prev) = self.active_space() {
                                self.prev_space_theme_id = Some(prev.theme_id.clone());
                            }
                            self.space_transition.snap(0.0);
                            self.space_transition.set_target(1.0);
                            self.active_space_id = sp_id.clone();
                        }
                        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == sp_id) {
                            sp.active_tab_id = Some(tab_id);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::CloseTab(tab_id) => {
                    // Cranium behavior: closing a Pinned or Favorite tab unloads/sleeps its
                    // live browser (stopping audio/video) and resets to origin URL while KEEPING the pin/favorite intact!
                    let tab_meta = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| (t.section, self.cef_key_for_tab_ref(t)));
                    let is_persistent = tab_meta
                        .as_ref()
                        .map(|(sec, _)| *sec == TabSection::Pinned || *sec == TabSection::Favorite)
                        .unwrap_or(false);

                    if is_persistent {
                        let (sec, cef_key) = tab_meta.unwrap();
                        if let Some(dead_hwnd) = self.cef.hwnd_for(&cef_key) {
                            self.last_layouts.retain(|l| l.hwnd != dead_hwnd);
                        }
                        if self.devtools_tab_key.as_deref() == Some(cef_key.as_str()) {
                            self.cef.close_devtools(&cef_key);
                            self.devtools_tab_key = None;
                        }
                        self.cef.close_tab_browser(&cef_key);

                        let is_shared_fav =
                            sec == TabSection::Favorite && self.settings.shared_favorites_across_spaces;
                        let mut affected_ids = Vec::new();
                        for t in &mut self.tabs {
                            let matches = t.id == tab_id
                                || (is_shared_fav
                                    && t.section == TabSection::Favorite
                                    && canonical_fav_key(t) == cef_key);
                            if matches {
                                affected_ids.push(t.id.clone());
                                t.is_hibernated = true;
                                t.is_loading = false;
                                t.is_audible = false;
                                if !t.origin_url.is_empty() {
                                    t.url = t.origin_url.clone();
                                    t.ssl = SslStatus::from_url(&t.url, 0);
                                }
                            }
                        }
                        for sp in &mut self.spaces {
                            sp.split_tab_ids.retain(|id| !affected_ids.contains(id));
                            if sp.split_tab_ids.len() < 2 {
                                sp.split_tab_ids.clear();
                            }
                            if sp
                                .active_tab_id
                                .as_ref()
                                .map(|aid| affected_ids.contains(aid))
                                .unwrap_or(false)
                            {
                                sp.active_tab_id = self
                                    .tabs
                                    .iter()
                                    .filter(|t| {
                                        t.space_id == sp.id
                                            && !affected_ids.contains(&t.id)
                                            && !t.is_hibernated
                                    })
                                    .max_by_key(|t| t.last_active_ms)
                                    .or_else(|| {
                                        self.tabs.iter().find(|t| {
                                            t.space_id == sp.id
                                                && !affected_ids.contains(&t.id)
                                                && t.section == TabSection::Today
                                        })
                                    })
                                    .map(|t| t.id.clone());
                            }
                        }
                        workspace_dirty = true;
                    } else if let Some(pos) = self.tabs.iter().position(|t| t.id == tab_id) {
                        let cef_key = self.cef_key_for_tab(&tab_id);
                        let removed = self.tabs.remove(pos);
                        self.closed_tabs.push(ClosedTabRecord {
                            space_id: removed.space_id.clone(),
                            section: removed.section,
                            url: removed.url.clone(),
                            title: removed.title.clone(),
                        });
                        if self.closed_tabs.len() > 30 {
                            self.closed_tabs.remove(0);
                        }
                        if let Some(dead_hwnd) = self.cef.hwnd_for(&cef_key) {
                            self.last_layouts.retain(|l| l.hwnd != dead_hwnd);
                        }
                        if self.devtools_tab_key.as_deref() == Some(cef_key.as_str()) {
                            self.cef.close_devtools(&cef_key);
                            self.devtools_tab_key = None;
                        }
                        self.cef.close_tab_browser(&cef_key);
                        for sp in &mut self.spaces {
                            sp.split_tab_ids.retain(|id| id != &tab_id);
                            if sp.split_tab_ids.len() < 2 {
                                sp.split_tab_ids.clear();
                            }
                            if sp.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                                sp.active_tab_id = self
                                    .tabs
                                    .iter()
                                    .filter(|t| t.space_id == sp.id)
                                    .max_by_key(|t| t.last_active_ms)
                                    .map(|t| t.id.clone());
                            }
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::DeleteTabPermanently(tab_id) => {
                    let cef_key = self.cef_key_for_tab(&tab_id);
                    if let Some(pos) = self.tabs.iter().position(|t| t.id == tab_id) {
                        let removed = self.tabs.remove(pos);
                        self.closed_tabs.push(ClosedTabRecord {
                            space_id: removed.space_id.clone(),
                            section: removed.section,
                            url: removed.url.clone(),
                            title: removed.title.clone(),
                        });
                        if self.closed_tabs.len() > 30 {
                            self.closed_tabs.remove(0);
                        }
                        if let Some(dead_hwnd) = self.cef.hwnd_for(&cef_key) {
                            self.last_layouts.retain(|l| l.hwnd != dead_hwnd);
                        }
                        if self.devtools_tab_key.as_deref() == Some(cef_key.as_str()) {
                            self.cef.close_devtools(&cef_key);
                            self.devtools_tab_key = None;
                        }
                        self.cef.close_tab_browser(&cef_key);
                        for sp in &mut self.spaces {
                            sp.split_tab_ids.retain(|id| id != &tab_id);
                            if sp.split_tab_ids.len() < 2 {
                                sp.split_tab_ids.clear();
                            }
                            if sp.active_tab_id.as_deref() == Some(tab_id.as_str()) {
                                sp.active_tab_id = self
                                    .tabs
                                    .iter()
                                    .filter(|t| t.space_id == sp.id)
                                    .max_by_key(|t| t.last_active_ms)
                                    .map(|t| t.id.clone());
                            }
                        }
                        if removed.section == TabSection::Favorite {
                            self.sync_shared_favorites(&removed.space_id, false);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::DuplicateTab(tab_id) => {
                    if let Some(orig) = self.tabs.iter().find(|t| t.id == tab_id).cloned() {
                        let id = Uuid::new_v4().to_string();
                        let mut dup = orig;
                        dup.id = id.clone();
                        dup.is_hibernated = true;
                        dup.last_active_ms = now_ms();
                        dup.order += 1;
                        let sp_id = dup.space_id.clone();
                        self.tabs.push(dup);
                        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == sp_id) {
                            sp.active_tab_id = Some(id);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::MoveTabToFolder { tab_id, folder_id } => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let prev_section = t.section;
                        t.folder_id = folder_id.clone();
                        if folder_id.is_some() {
                            t.section = TabSection::Pinned;
                            if prev_section != TabSection::Pinned || t.origin_url.is_empty() {
                                t.origin_url = t.url.clone();
                            }
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::MoveTabToSpace { tab_id, space_id } => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.space_id = space_id.clone();
                        t.folder_id = None;
                        workspace_dirty = true;
                    }
                }
                UiAction::MoveTabDrop {
                    tab_id,
                    section,
                    folder_id,
                    before_tab_id,
                } => {
                    let target_folder = if section == TabSection::Pinned {
                        folder_id
                    } else {
                        None
                    };
                    if let Some(fid) = &target_folder {
                        if let Some(f) = self.folders.iter_mut().find(|f| &f.id == fid) {
                            f.is_collapsed = false;
                        }
                    }
                    let old_cef_key = self.cef_key_for_tab(&tab_id);
                    let mut target_space_id = None;
                    let mut key_changed = false;
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let prev_section = t.section;
                        t.section = section;
                        t.folder_id = target_folder.clone();
                        if (section == TabSection::Pinned || section == TabSection::Favorite)
                            && (prev_section != section || t.origin_url.is_empty())
                        {
                            t.origin_url = t.url.clone();
                        }
                        key_changed = (prev_section == TabSection::Favorite)
                            != (section == TabSection::Favorite);
                        target_space_id = Some(t.space_id.clone());
                    }
                    if key_changed {
                        if let Some(dead_hwnd) = self.cef.hwnd_for(&old_cef_key) {
                            self.last_layouts.retain(|l| l.hwnd != dead_hwnd);
                        }
                        self.cef.close_tab_browser(&old_cef_key);
                    }
                    if let Some(sp_id) = target_space_id {
                        let mut siblings: Vec<(i32, String)> = self
                            .tabs
                            .iter()
                            .filter(|t| {
                                t.space_id == sp_id
                                    && t.section == section
                                    && t.folder_id == target_folder
                                    && t.id != tab_id
                            })
                            .map(|t| (t.order, t.id.clone()))
                            .collect();
                        siblings.sort_by_key(|(ord, _)| *ord);
                        let mut ordered_ids: Vec<String> =
                            siblings.into_iter().map(|(_, id)| id).collect();
                        let insert_pos = before_tab_id
                            .as_deref()
                            .and_then(|bid| ordered_ids.iter().position(|id| id == bid))
                            .unwrap_or(ordered_ids.len());
                        ordered_ids.insert(insert_pos, tab_id.clone());
                        for (idx, oid) in ordered_ids.iter().enumerate() {
                            if let Some(t) = self.tabs.iter_mut().find(|t| &t.id == oid) {
                                t.order = idx as i32;
                            }
                        }
                        self.sync_shared_favorites(&sp_id, false);
                        workspace_dirty = true;
                    }
                }
                UiAction::ReopenClosedTab => {
                    if let Some(rec) = self.closed_tabs.pop() {
                        let id = Uuid::new_v4().to_string();
                        self.tabs.push(Tab {
                            id: id.clone(),
                            space_id: rec.space_id.clone(),
                            folder_id: None,
                            section: rec.section,
                            title: rec.title,
                            url: rec.url.clone(),
                            origin_url: rec.url.clone(),
                            is_loading: true,
                            progress: 0.1,
                            can_go_back: false,
                            can_go_forward: false,
                            is_audible: false,
                            is_muted: false,
                            is_hibernated: true,
                            is_reader_mode: false,
                            zoom_level: 0.0,
                            last_active_ms: now_ms(),
                            order: 999,
                            ssl: SslStatus::from_url(&rec.url, 0),
                        });
                        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == rec.space_id) {
                            sp.active_tab_id = Some(id);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::SetTabSection { tab_id, section } => {
                    let old_cef_key = self.cef_key_for_tab(&tab_id);
                    let mut changed_sp = None;
                    let mut key_changed = false;
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let prev = t.section;
                        t.section = section;
                        if section == TabSection::Pinned || section == TabSection::Favorite {
                            t.origin_url = t.url.clone();
                        }
                        if prev == TabSection::Favorite || section == TabSection::Favorite {
                            changed_sp = Some(t.space_id.clone());
                            key_changed = prev != section;
                        }
                        workspace_dirty = true;
                    }
                    if key_changed {
                        if let Some(dead_hwnd) = self.cef.hwnd_for(&old_cef_key) {
                            self.last_layouts.retain(|l| l.hwnd != dead_hwnd);
                        }
                        self.cef.close_tab_browser(&old_cef_key);
                    }
                    if let Some(sid) = changed_sp {
                        self.sync_shared_favorites(&sid, false);
                    }
                }
                UiAction::ResetPinnedTab(tab_id) => {
                    let cef_key = self.cef_key_for_tab(&tab_id);
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        let orig = t.origin_url.clone();
                        t.url = orig.clone();
                        self.cef.navigate(&cef_key, &orig);
                        if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == t.space_id) {
                            sp.active_tab_id = Some(tab_id);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::ToggleMuteTab(tab_id) => {
                    let cef_key = self.cef_key_for_tab(&tab_id);
                    let mut next_muted = None;
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.is_muted = !t.is_muted;
                        next_muted = Some((t.is_muted, t.section == TabSection::Favorite));
                    }
                    if let Some((muted, is_fav)) = next_muted {
                        if is_fav && self.settings.shared_favorites_across_spaces {
                            for t in &mut self.tabs {
                                if t.section == TabSection::Favorite && canonical_fav_key(t) == cef_key {
                                    t.is_muted = muted;
                                }
                            }
                        }
                        self.cef.set_muted(&cef_key, muted);
                        workspace_dirty = true;
                    }
                }
                UiAction::HibernateTab(tab_id) => {
                    if !self.visible_pane_tab_ids().contains(&tab_id) {
                        let cef_key = self.cef_key_for_tab(&tab_id);
                        self.cef.close_tab_browser(&cef_key);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                            t.is_hibernated = true;
                        }
                        self.show_toast("Tab hibernated to save memory", now_sec);
                    }
                }
                UiAction::ReorderTab { src_id, dst_id } => {
                    if let (Some(si), Some(di)) = (
                        self.tabs.iter().position(|t| t.id == src_id),
                        self.tabs.iter().position(|t| t.id == dst_id),
                    ) {
                        let dst_order = self.tabs[di].order;
                        self.tabs[si].order = dst_order;
                        self.tabs[di].order = dst_order + 1;
                        workspace_dirty = true;
                    }
                }
                UiAction::ClearTodayTabs => {
                    let to_close: Vec<String> = self
                        .tabs
                        .iter()
                        .filter(|t| t.space_id == self.active_space_id && t.section == TabSection::Today)
                        .map(|t| t.id.clone())
                        .collect();
                    let count = to_close.len();
                    for id in to_close {
                        self.cef.close_tab_browser(&id);
                        self.tabs.retain(|t| t.id != id);
                    }
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        if let Some(act) = &sp.active_tab_id {
                            if !self.tabs.iter().any(|t| &t.id == act) {
                                sp.active_tab_id = self
                                    .tabs
                                    .iter()
                                    .find(|t| t.space_id == sp.id)
                                    .map(|t| t.id.clone());
                            }
                        }
                    }
                    self.show_toast(format!("Cleared {count} Today tabs"), now_sec);
                    workspace_dirty = true;
                }
                UiAction::Navigate { input, tab_id } => {
                    let lower_u = input.trim().to_ascii_lowercase();
                    let input = match lower_u.as_str() {
                        "chrome://settings" | "about:settings" => "cranium://settings".to_string(),
                        "chrome://downloads" => "cranium://downloads".to_string(),
                        "chrome://history" => "cranium://history".to_string(),
                        "cranium://extensions" => "chrome://extensions".to_string(),
                        _ => input,
                    };
                    let target_id = tab_id.or_else(|| self.active_tab_id());
                    if let Some(tid) = target_id {
                        let res = resolve_navigation_input(&input, self.settings.search_engine);
                        let internal = is_internal_page_url(&res.url);
                        let cef_key = self.cef_key_for_tab(&tid);
                        self.tab_errors.remove(&tid);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tid) {
                            t.url = res.url.clone();
                            t.ssl = SslStatus::from_url(&res.url, 0);
                            if internal {
                                t.is_loading = false;
                                t.progress = 1.0;
                                t.is_hibernated = false;
                            }
                        }
                        if internal {
                            // Close any previous CEF child browser so the native internal page renders cleanly
                            self.cef.close_tab_browser(&cef_key);
                        } else {
                            self.cef.navigate(&cef_key, &res.url);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::GoBack => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        self.cef.go_back(&key);
                    }
                }
                UiAction::GoForward => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        self.cef.go_forward(&key);
                    }
                }
                UiAction::Reload { hard } => {
                    if let Some(id) = self.active_tab_id() {
                        self.tab_errors.remove(&id);
                        let key = self.cef_key_for_tab(&id);
                        self.cef.reload(&key, hard);
                    }
                }
                UiAction::StopLoad => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        self.cef.stop_load(&key);
                    }
                }
                UiAction::GoBackPane(id) => {
                    let key = self.cef_key_for_tab(&id);
                    self.cef.go_back(&key);
                }
                UiAction::GoForwardPane(id) => {
                    let key = self.cef_key_for_tab(&id);
                    self.cef.go_forward(&key);
                }
                UiAction::ReloadPane { tab_id, hard } => {
                    self.tab_errors.remove(&tab_id);
                    let key = self.cef_key_for_tab(&tab_id);
                    self.cef.reload(&key, hard);
                }
                UiAction::CopyCurrentUrl => {
                    if let Some(id) = self.active_tab_id() {
                        if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                            copy_text_to_clipboard(&t.url);
                            self.show_toast("Copied URL to clipboard", now_sec);
                        }
                    }
                }
                UiAction::CopyTabUrl(url) => {
                    copy_text_to_clipboard(&url);
                    self.show_toast("Copied URL to clipboard", now_sec);
                }
                UiAction::ToggleBookmark => {
                    if let Some(id) = self.active_tab_id() {
                        if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                            let added = self.storage.toggle_bookmark(&t.url, &t.title);
                            self.bookmarks = self.storage.list_bookmarks();
                            self.show_toast(
                                if added { "Added Bookmark" } else { "Removed Bookmark" },
                                now_sec,
                            );
                        }
                    }
                }
                UiAction::RemoveBookmark(id) => {
                    self.storage.remove_bookmark(&id);
                    self.bookmarks = self.storage.list_bookmarks();
                }
                UiAction::ClearHistoryRange(cutoff) => {
                    self.storage.clear_history_since(cutoff);
                    self.history = self.storage.list_history(500);
                    self.show_toast("Cleared Browsing History", now_sec);
                }
                UiAction::ToggleSplitView => {
                    let mut created_empty_tab: Option<Tab> = None;
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        if sp.split_tab_ids.len() >= 2 {
                            sp.split_tab_ids.clear();
                        } else if let Some(act) = sp.active_tab_id.clone() {
                            if let Some(other) = self
                                .tabs
                                .iter()
                                .find(|t| t.space_id == sp.id && t.id != act)
                            {
                                sp.split_tab_ids = vec![act, other.id.clone()];
                            } else {
                                // Create an empty Split Pane ("Click to Search or Enter URL...") so Split View ALWAYS opens cleanly
                                let eid = Uuid::new_v4().to_string();
                                created_empty_tab = Some(Tab {
                                    id: eid.clone(),
                                    space_id: sp.id.clone(),
                                    folder_id: None,
                                    section: TabSection::Today,
                                    title: "New Split Pane".to_string(),
                                    url: "about:blank".to_string(),
                                    origin_url: "about:blank".to_string(),
                                    is_loading: false,
                                    progress: 1.0,
                                    can_go_back: false,
                                    can_go_forward: false,
                                    is_audible: false,
                                    is_muted: false,
                                    is_hibernated: true,
                                    is_reader_mode: false,
                                    zoom_level: 0.0,
                                    last_active_ms: now_ms(),
                                    order: 999,
                                    ssl: SslStatus::from_url("about:blank", 0),
                                });
                                sp.split_tab_ids = vec![act, eid.clone()];
                                sp.active_tab_id = Some(eid);
                            }
                        }
                        workspace_dirty = true;
                    }
                    if let Some(t) = created_empty_tab {
                        self.tabs.push(t);
                    }
                }
                UiAction::SplitWithTab(tab_id) => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        let first = sp
                            .active_tab_id
                            .clone()
                            .filter(|id| id != &tab_id)
                            .unwrap_or_else(|| tab_id.clone());
                        if first != tab_id {
                            sp.split_tab_ids = vec![first, tab_id.clone()];
                            sp.active_tab_id = Some(tab_id);
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::SplitPair {
                    left_tab_id,
                    right_tab_id,
                } => {
                    if left_tab_id != right_tab_id {
                        if let Some(sp) =
                            self.spaces.iter_mut().find(|s| s.id == self.active_space_id)
                        {
                            sp.split_tab_ids = vec![left_tab_id, right_tab_id.clone()];
                            sp.active_tab_id = Some(right_tab_id);
                            workspace_dirty = true;
                        }
                    }
                }
                UiAction::CloseSplitPane(tab_id) => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        sp.split_tab_ids.retain(|id| id != &tab_id);
                        if sp.split_tab_ids.len() == 1 {
                            sp.active_tab_id = Some(sp.split_tab_ids[0].clone());
                            sp.split_tab_ids.clear();
                        } else if sp.split_tab_ids.is_empty() {
                            sp.active_tab_id = self
                                .tabs
                                .iter()
                                .find(|t| t.space_id == sp.id && t.id != tab_id)
                                .map(|t| t.id.clone());
                        }
                        workspace_dirty = true;
                    }
                }
                UiAction::SwapSplitPanes => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        if sp.split_tab_ids.len() >= 2 {
                            sp.split_tab_ids.swap(0, 1);
                            workspace_dirty = true;
                        }
                    }
                }
                UiAction::ExitSplitView => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        sp.split_tab_ids.clear();
                        workspace_dirty = true;
                    }
                }
                UiAction::SetSplitRatio(r) => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        sp.split_ratio = clamp_split_ratio(r);
                        workspace_dirty = true;
                    }
                }
                UiAction::SetSplitOrientation(o) => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == self.active_space_id) {
                        sp.split_orientation = o;
                        workspace_dirty = true;
                    }
                }
                UiAction::CreateFolder(title) => {
                    let order = self
                        .folders
                        .iter()
                        .filter(|f| f.space_id == self.active_space_id)
                        .count() as i32;
                    self.folders.push(Folder {
                        id: Uuid::new_v4().to_string(),
                        space_id: self.active_space_id.clone(),
                        title,
                        is_collapsed: false,
                        order,
                        color: None,
                    });
                    workspace_dirty = true;
                }
                UiAction::ToggleFolder(fid) => {
                    if let Some(f) = self.folders.iter_mut().find(|f| f.id == fid) {
                        f.is_collapsed = !f.is_collapsed;
                        workspace_dirty = true;
                    }
                }
                UiAction::RenameFolder { folder_id, title } => {
                    if let Some(f) = self.folders.iter_mut().find(|f| f.id == folder_id) {
                        f.title = title;
                        workspace_dirty = true;
                    }
                }
                UiAction::SetFolderColor { folder_id, color } => {
                    if let Some(f) = self.folders.iter_mut().find(|f| f.id == folder_id) {
                        f.color = Some(color);
                        workspace_dirty = true;
                    }
                }
                UiAction::DeleteFolder(folder_id) => {
                    self.folders.retain(|f| f.id != folder_id);
                    for t in &mut self.tabs {
                        if t.folder_id.as_deref() == Some(folder_id.as_str()) {
                            t.folder_id = None;
                        }
                    }
                    workspace_dirty = true;
                }
                UiAction::SwitchSpace(sid) => {
                    if matches!(self.overlay, OverlayKind::Settings(_) | OverlayKind::Library(_)) {
                        self.overlay = OverlayKind::None;
                    }
                    if sid != self.active_space_id {
                        if let (Some(old_idx), Some(new_idx)) = (
                            self.spaces.iter().position(|s| s.id == self.active_space_id),
                            self.spaces.iter().position(|s| s.id == sid),
                        ) {
                            self.prev_space_theme_id = Some(self.spaces[old_idx].theme_id.clone());
                            self.space_transition.snap(0.0);
                            self.space_transition.set_target(1.0);
                            self.sidebar_ui.space_pager_target = new_idx as f32;
                            self.sidebar_ui.space_swipe_active = false;
                            self.active_space_id = sid;
                            workspace_dirty = true;
                        }
                    }
                }
                UiAction::ToggleSpacePinnedCollapsed(sid) => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == sid) {
                        sp.pinned_collapsed = !sp.pinned_collapsed;
                        workspace_dirty = true;
                    }
                }
                UiAction::RenameSpace { space_id, name } => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                        sp.name = name;
                        workspace_dirty = true;
                    }
                }
                UiAction::ReorderSpace { src_id, dst_id } => {
                    if let (Some(si), Some(di)) = (
                        self.spaces.iter().position(|s| s.id == src_id),
                        self.spaces.iter().position(|s| s.id == dst_id),
                    ) {
                        let item = self.spaces.remove(si);
                        self.spaces.insert(di, item);
                        workspace_dirty = true;
                    }
                }
                UiAction::CreateSpace {
                    name,
                    theme_id,
                    icon,
                    profile_id,
                } => {
                    if let Some(prev) = self.active_space() {
                        self.prev_space_theme_id = Some(prev.theme_id.clone());
                    }
                    self.space_transition.snap(0.0);
                    self.space_transition.set_target(1.0);
                    let id = Uuid::new_v4().to_string();
                    self.spaces.push(Space {
                        id: id.clone(),
                        name,
                        icon,
                        theme_id,
                        profile_id,
                        active_tab_id: None,
                        split_tab_ids: Vec::new(),
                        split_ratio: 0.5,
                        split_orientation: SplitOrientation::Horizontal,
                        pinned_collapsed: false,
                    });
                    self.active_space_id = id;
                    self.sidebar_ui.space_pager_target = (self.spaces.len().saturating_sub(1)) as f32;
                    self.sidebar_ui.space_swipe_active = false;
                    self.sidebar_ui.space_swipe_anchor_idx = None;
                    let tpl_sid = self.spaces.first().map(|s| s.id.clone()).unwrap_or_default();
                    self.sync_shared_favorites(&tpl_sid, false);
                    workspace_dirty = true;
                }
                UiAction::UpdateSpace {
                    space_id,
                    name,
                    theme_id,
                    icon,
                    profile_id,
                } => {
                    if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                        sp.name = name;
                        sp.theme_id = theme_id;
                        sp.icon = icon;
                        sp.profile_id = profile_id;
                        workspace_dirty = true;
                    }
                }
                UiAction::DeleteSpace(space_id) => {
                    if self.spaces.len() > 1 {
                        self.spaces.retain(|s| s.id != space_id);
                        let removed_tabs: Vec<String> = self
                            .tabs
                            .iter()
                            .filter(|t| t.space_id == space_id)
                            .map(|t| t.id.clone())
                            .collect();
                        for tid in removed_tabs {
                            self.cef.close_tab_browser(&tid);
                        }
                        self.tabs.retain(|t| t.space_id != space_id);
                        self.folders.retain(|f| f.space_id != space_id);
                        if self.active_space_id == space_id {
                            self.active_space_id = self.spaces[0].id.clone();
                        }
                        let new_idx = self
                            .spaces
                            .iter()
                            .position(|s| s.id == self.active_space_id)
                            .unwrap_or(0);
                        self.sidebar_ui.space_pager_target = new_idx as f32;
                        self.sidebar_ui.space_swipe_active = false;
                        self.sidebar_ui.space_swipe_anchor_idx = None;
                        workspace_dirty = true;
                    }
                }
                UiAction::ToggleReaderMode => {
                    if let Some(id) = self.active_tab_id() {
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                            t.is_reader_mode = !t.is_reader_mode;
                            let js = if t.is_reader_mode {
                                "document.documentElement.style.background='#fbfaf7';document.body.style.maxWidth='740px';document.body.style.margin='0 auto';document.body.style.fontSize='19px';document.body.style.lineHeight='1.7';"
                            } else {
                                "document.documentElement.style.background='';document.body.style.maxWidth='';document.body.style.margin='';document.body.style.fontSize='';document.body.style.lineHeight='';"
                            };
                            self.cef.execute_js(&id, js);
                        }
                    }
                }
                UiAction::TogglePictureInPicture => {
                    if let Some(id) = self.active_tab_id() {
                        self.cef.execute_js(
                            &id,
                            "if(document.pictureInPictureElement){document.exitPictureInPicture();}else{const v=document.querySelector('video');if(v)v.requestPictureInPicture();}",
                        );
                        self.show_toast("Toggled Picture-in-Picture", now_sec);
                    }
                }
                UiAction::ToggleDevTools => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        if self.devtools_tab_key.as_deref() == Some(key.as_str()) {
                            crate::logger::info(&format!("Closing docked DevTools for {key}"));
                            self.cef.close_devtools(&key);
                            self.devtools_tab_key = None;
                        } else {
                            if let Some(old_key) = self.devtools_tab_key.take() {
                                self.cef.close_devtools(&old_key);
                            }
                            let dev_phys = self.devtools_phys_rect(ctx);
                            crate::logger::info(&format!("Opening docked DevTools for {key}"));
                            self.cef.open_devtools(&key, self.host_hwnd, dev_phys);
                            self.devtools_tab_key = Some(key);
                        }
                    }
                }
                UiAction::SetZoomDelta(delta) => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                            t.zoom_level = (t.zoom_level + delta).clamp(-3.0, 4.0);
                            self.cef.set_zoom_level(&key, t.zoom_level);
                        }
                    }
                }
                UiAction::ResetZoom => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                            t.zoom_level = 0.0;
                            self.cef.set_zoom_level(&key, 0.0);
                        }
                    }
                }
                UiAction::FindQuery {
                    query,
                    forward,
                    find_next,
                } => {
                    self.find.query = query.clone();
                    if let Some(id) = self.active_tab_id() {
                        self.cef.find(&id, &query, forward, find_next);
                    }
                }
                UiAction::StopFind => {
                    if let Some(id) = self.active_tab_id() {
                        self.cef.stop_finding(&id);
                    }
                    self.find = FindState::default();
                    self.overlay = OverlayKind::None;
                }
                UiAction::ControlDownload { cef_id, action } => {
                    self.cef.control_download(cef_id, &action);
                }
                UiAction::ShowInExplorer(path) => {
                    show_in_explorer(&path);
                }
                UiAction::ClearCompletedDownloads => {
                    self.downloads
                        .retain(|d| d.state == DownloadState::Progressing);
                    self.storage.save_downloads(&self.downloads);
                }
                UiAction::OpenInternalTab { url, title } => {
                    self.overlay = OverlayKind::None;
                    self.cmd_ui.initialized_for_open = false;
                    self.find_focus_requested = false;
                    self.space_ui.initialized = false;
                    if self.open_or_focus_internal_tab(&url, &title) {
                        workspace_dirty = true;
                    }
                    focus_hwnd(self.host_hwnd);
                }
                UiAction::SetOverlay(ov) => {
                    // Open native full-tab pages for Settings and History; keep Downloads as quick floating pill with "Show all" full-tab button
                    match ov {
                        OverlayKind::Settings(set_tab) => {
                            self.settings_ui.active_tab = set_tab;
                            self.overlay = OverlayKind::None;
                            self.cmd_ui.initialized_for_open = false;
                            self.find_focus_requested = false;
                            self.space_ui.initialized = false;
                            if self.open_or_focus_internal_tab("cranium://settings", "Settings") {
                                workspace_dirty = true;
                            }
                            focus_hwnd(self.host_hwnd);
                            continue;
                        }
                        OverlayKind::Library(LibraryTab::History) => {
                            self.overlay = OverlayKind::None;
                            self.cmd_ui.initialized_for_open = false;
                            self.find_focus_requested = false;
                            self.space_ui.initialized = false;
                            if self.open_or_focus_internal_tab("cranium://history", "History") {
                                workspace_dirty = true;
                            }
                            focus_hwnd(self.host_hwnd);
                            continue;
                        }
                        _ => {}
                    }
                    let next_ov = if ov == self.overlay
                        && matches!(
                            ov,
                            OverlayKind::Downloads
                                | OverlayKind::Extensions
                                | OverlayKind::SslPopover
                        )
                    {
                        OverlayKind::None
                    } else {
                        ov
                    };
                    if matches!(next_ov, OverlayKind::Extensions) {
                        self.installed_extensions =
                            discover_installed_extensions(self.storage.data_dir());
                    }
                    let was_none = self.overlay == OverlayKind::None;
                    if matches!(next_ov, OverlayKind::CommandBar { .. }) {
                        self.cmd_ui.initialized_for_open = false;
                    }
                    if next_ov == OverlayKind::None {
                        self.cmd_ui.initialized_for_open = false;
                        self.find_focus_requested = false;
                        self.space_ui.initialized = false;
                        if !was_none {
                            let visible_cef = self.active_tab_id().and_then(|tid| {
                                let t = self.tabs.iter().find(|tab| tab.id == tid)?;
                                (!is_internal_page_url(&t.url))
                                    .then(|| self.cef.hwnd_for(&tid))
                                    .flatten()
                            });
                            if let Some(hwnd) = visible_cef {
                                focus_hwnd(hwnd);
                            } else {
                                focus_hwnd(self.host_hwnd);
                            }
                        }
                    } else {
                        self.find_focus_requested = false;
                        focus_hwnd(self.host_hwnd);
                    }
                    self.overlay = next_ov;
                }
                UiAction::UpdateTheme(t) => {
                    self.settings.theme = t;
                    let is_dark = match t {
                        cranium_core::ThemeMode::Dark => true,
                        cranium_core::ThemeMode::Light => false,
                        cranium_core::ThemeMode::System => self.os_dark,
                    };
                    apply_vibrancy(frame, self.settings.vibrancy_material, is_dark);
                    settings_dirty = true;
                }
                UiAction::UpdateVibrancy(v) => {
                    self.settings.vibrancy_material = v;
                    let is_dark = match self.settings.theme {
                        cranium_core::ThemeMode::Dark => true,
                        cranium_core::ThemeMode::Light => false,
                        cranium_core::ThemeMode::System => self.os_dark,
                    };
                    apply_vibrancy(frame, v, is_dark);
                    settings_dirty = true;
                }
                UiAction::UpdateTabLayout(l) => {
                    self.settings.tab_layout = l;
                    let target = if l == TabLayoutMode::Sidebar && !self.settings.sidebar_collapsed {
                        self.settings.sidebar_width
                    } else {
                        0.0
                    };
                    self.sidebar_spring.set_target(target);
                    settings_dirty = true;
                }
                UiAction::UpdateAddressBarPlacement(p) => {
                    self.settings.address_bar_placement = p;
                    settings_dirty = true;
                }
                UiAction::UpdateTranslucentSidebar(enabled) => {
                    self.settings.translucent_sidebar = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateSharedFavorites(enabled) => {
                    self.settings.shared_favorites_across_spaces = enabled;
                    if enabled {
                        let sid = self.active_space_id.clone();
                        self.sync_shared_favorites(&sid, true);
                        workspace_dirty = true;
                    }
                    settings_dirty = true;
                }
                UiAction::UpdateRoundedWebFrame(enabled) => {
                    self.settings.rounded_web_frame = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateSidebarSide(side) => {
                    self.settings.sidebar_side = side;
                    settings_dirty = true;
                }
                UiAction::UpdateHibernation(mins) => {
                    self.settings.hibernation_minutes = mins;
                    settings_dirty = true;
                }
                UiAction::UpdateHomeUrl(u) => {
                    self.settings.home_url = u;
                    settings_dirty = true;
                }
                UiAction::UpdateSearchEngine(e) => {
                    self.settings.search_engine = e;
                    settings_dirty = true;
                }
                UiAction::UpdateAdBlock(enabled) => {
                    self.settings.ad_block_enabled = enabled;
                    self.cef.set_ad_block_enabled(enabled);
                    settings_dirty = true;
                }
                UiAction::UpdateSearchSuggestions(enabled) => {
                    self.settings.search_suggestions_enabled = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateDoNotTrack(enabled) => {
                    self.settings.do_not_track = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateGlobalPrivacyControl(enabled) => {
                    self.settings.global_privacy_control = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateMruTabCycling(enabled) => {
                    self.settings.mru_tab_cycling = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateOpenNewTabNext(enabled) => {
                    self.settings.open_new_tab_next_to_active = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateAskDownloadLocation(enabled) => {
                    self.settings.ask_download_location = enabled;
                    settings_dirty = true;
                }
                UiAction::UpdateStartupMode(mode) => {
                    self.settings.startup_mode = mode;
                    settings_dirty = true;
                }
                UiAction::ResetAllSettings => {
                    let prev_collapsed = self.settings.sidebar_collapsed;
                    self.settings = StorageService::default_app_settings();
                    self.settings.sidebar_collapsed = prev_collapsed;
                    self.cef.set_ad_block_enabled(self.settings.ad_block_enabled);
                    let is_dark = match self.settings.theme {
                        cranium_core::ThemeMode::Dark => true,
                        cranium_core::ThemeMode::Light => false,
                        cranium_core::ThemeMode::System => self.os_dark,
                    };
                    apply_vibrancy(frame, self.settings.vibrancy_material, is_dark);
                    self.sidebar_spring.set_target(if self.settings.sidebar_collapsed {
                        0.0
                    } else {
                        self.settings.sidebar_width
                    });
                    self.show_toast("Settings reset to defaults", now_sec);
                    settings_dirty = true;
                }
                UiAction::OpenDownloadFolder => {
                    let dl_dir = directories::UserDirs::new()
                        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
                        .unwrap_or_else(|| self.storage.data_dir().join("downloads"));
                    let _ = std::process::Command::new("explorer").arg(dl_dir).spawn();
                }
                UiAction::OpenDefaultAppsSettings => {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "ms-settings:defaultapps"])
                        .spawn();
                }
                UiAction::CreateProfile { name, color } => {
                    let pname = name.clone();
                    self.profiles.push(Profile {
                        id: Uuid::new_v4().to_string(),
                        name,
                        color,
                        is_default: false,
                    });
                    self.show_toast(format!("Created profile \"{pname}\""), now_sec);
                    workspace_dirty = true;
                }
                UiAction::UpdateProfileColor { id, color } => {
                    if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
                        p.color = color;
                        workspace_dirty = true;
                    }
                }
                UiAction::DeleteProfile(pid) => {
                    if self.profiles.len() > 1 {
                        let def_id = self.profiles[0].id.clone();
                        for sp in &mut self.spaces {
                            if sp.profile_id == pid {
                                sp.profile_id = def_id.clone();
                            }
                        }
                        self.profiles.retain(|p| p.id != pid);
                        workspace_dirty = true;
                    }
                }
                UiAction::PrintPage => {
                    if let Some(id) = self.active_tab_id() {
                        let key = self.cef_key_for_tab(&id);
                        self.cef.print_page(&key);
                    }
                }
                UiAction::TogglePrivateMode => {
                    self.is_private_mode = !self.is_private_mode;
                    self.show_toast(
                        if self.is_private_mode {
                            "Private mode active (new tabs isolate cookies)"
                        } else {
                            "Private mode off"
                        },
                        now_sec,
                    );
                }
                UiAction::RespondJsDialog { id, success, input } => {
                    if let Some(pos) = self.js_dialog_queue.iter().position(|d| d.id == id) {
                        self.js_dialog_queue.remove(pos);
                    }
                    self.cef.respond_js_dialog(id, success, &input);
                }
                UiAction::RespondPermission {
                    id,
                    allow,
                    is_media,
                    permissions_mask,
                    origin,
                    remember,
                } => {
                    if let Some(pos) = self.permission_queue.iter().position(|p| p.id == id) {
                        self.permission_queue.remove(pos);
                    }
                    self.cef
                        .respond_permission_prompt(id, allow, is_media, permissions_mask);
                    if remember {
                        let label = permission_label(permissions_mask, is_media);
                        self.storage.set_site_permission(&origin, label, allow);
                        self.site_permissions = self.storage.list_site_permissions();
                    }
                }
                UiAction::RevokeSitePermission { origin, permission } => {
                    self.storage.remove_site_permission(&origin, &permission);
                    self.site_permissions = self.storage.list_site_permissions();
                    self.show_toast(format!("Reset {permission} for {origin}"), now_sec);
                }
            }
        }

        if settings_dirty {
            self.storage.save_settings(&self.settings);
        }
        if workspace_dirty {
            self.save_workspace();
        }
    }

    fn sync_cef_child_windows(
        &mut self,
        ctx: &egui::Context,
        pane_rects: &[CoreRect],
        stage_rect: CoreRect,
    ) {
        let screen = ctx.viewport_rect();
        let (scale_x, scale_y) = if let Some((cw, ch)) = get_client_size(self.host_hwnd) {
            if screen.width() > 1.0 && screen.height() > 1.0 && cw > 0 && ch > 0 {
                (cw as f32 / screen.width(), ch as f32 / screen.height())
            } else {
                let ppp = ctx.pixels_per_point();
                (ppp, ppp)
            }
        } else {
            let ppp = ctx.pixels_per_point();
            (ppp, ppp)
        };
        let visible_ids = self.visible_pane_tab_ids();
        let in_split = visible_ids.len() >= 2;
        let split_bar_h = if in_split { SPLIT_PANE_TOOLBAR_HEIGHT } else { 0.0 };

        // Determine if docked DevTools is active on one of the currently visible tabs
        let visible_keys: Vec<String> = visible_ids
            .iter()
            .map(|id| self.cef_key_for_tab(id))
            .collect();
        let devtools_visible_here = self
            .devtools_tab_key
            .as_ref()
            .map(|dk| visible_keys.iter().any(|vk| vk == dk))
            .unwrap_or(false)
            && stage_rect.width > 420.0;
        let dev_gap = 6.0_f32;
        let dev_w = if devtools_visible_here {
            self.devtools_width
                .clamp(260.0, (stage_rect.width * 0.55).max(260.0))
        } else {
            0.0
        };

        // Ensure visible non-internal web tabs have live CefBrowsers created lazily (supports shared Favorites & hibernation wake)
        for (idx, tab_id) in visible_ids.iter().enumerate() {
            let cef_key = visible_keys[idx].clone();
            if !self.cef.has_browser(&cef_key) {
                if let Some(tab) = self.tabs.iter().find(|t| &t.id == tab_id) {
                    if is_internal_page_url(&tab.url) {
                        continue;
                    }
                    let profile_id = if self.is_private_mode {
                        "incognito".to_string()
                    } else {
                        self.spaces
                            .iter()
                            .find(|s| s.id == tab.space_id)
                            .map(|s| s.profile_id.clone())
                            .unwrap_or_else(|| "default".to_string())
                    };
                    let mut rect = pane_rects.get(idx).copied().unwrap_or(CoreRect {
                        x: 260.0,
                        y: 34.0,
                        width: 900.0,
                        height: 700.0,
                    });
                    if devtools_visible_here && idx + 1 == visible_ids.len() {
                        rect.width = (rect.width - dev_w - dev_gap).max(160.0);
                    }
                    let phys_rect = CoreRect {
                        x: rect.x * scale_x,
                        y: (rect.y + split_bar_h) * scale_y,
                        width: rect.width * scale_x,
                        height: (rect.height - split_bar_h).max(1.0) * scale_y,
                    };
                    self.cef.create_tab_browser(
                        &cef_key,
                        &profile_id,
                        self.host_hwnd,
                        &tab.url,
                        phys_rect,
                    );
                }
            }
        }

        // Keep live webpages visible beneath floating overlays; carve rounded cutouts around overlays
        let cutouts = take_overlay_cutouts(ctx);
        let find_top_inset = if matches!(self.overlay, OverlayKind::FindBar) {
            46.0
        } else {
            0.0
        };
        let swipe_shift_x = match self.edge_swipe.direction {
            Some(SwipeDirection::Back) => 48.0 * self.edge_swipe.progress,
            Some(SwipeDirection::Forward) => -48.0 * self.edge_swipe.progress,
            None => 0.0,
        };
        let pane_r = if self.settings.rounded_web_frame {
            cranium_core::PANE_RADIUS
        } else {
            0.0
        };

        let mut layouts = Vec::new();
        for (cef_key, hwnd) in self.cef.all_hwnds() {
            if cef_key.ends_with("-devtools") {
                continue;
            }
            if let Some(idx) = visible_keys.iter().position(|k| k == &cef_key) {
                let is_blank = visible_ids
                    .get(idx)
                    .and_then(|tid| self.tabs.iter().find(|t| &t.id == tid))
                    .map(|t| is_internal_page_url(&t.url) || self.tab_errors.contains_key(&t.id))
                    .unwrap_or(true);
                if !is_blank {
                    if let Some(r_orig) = pane_rects.get(idx) {
                        let mut r = *r_orig;
                        if devtools_visible_here && idx + 1 == visible_ids.len() {
                            r.width = (r.width - dev_w - dev_gap).max(160.0);
                        }
                        let top_pad = split_bar_h + find_top_inset;
                        let hx0 = ((r.x + swipe_shift_x) * scale_x).round();
                        let hy0 = ((r.y + top_pad) * scale_y).round();
                        let hw = ((r.width - swipe_shift_x.abs()) * scale_x).max(0.0).round();
                        let hh = ((r.height - top_pad) * scale_y).max(0.0).round();
                        let hx1 = hx0 + hw;
                        let hy1 = hy0 + hh;

                        let mut exclude_rects = Vec::new();
                        for (cr, rad) in &cutouts {
                            let cx0 = (cr.left() * scale_x).floor();
                            let cy0 = (cr.top() * scale_y).floor();
                            let cx1 = (cr.right() * scale_x).ceil();
                            let cy1 = (cr.bottom() * scale_y).ceil();
                            if cx1 > hx0 && cx0 < hx1 && cy1 > hy0 && cy0 < hy1 {
                                exclude_rects.push([
                                    (cx0 - hx0).round() as i32,
                                    (cy0 - hy0).round() as i32,
                                    (cx1 - hx0).round() as i32,
                                    (cy1 - hy0).round() as i32,
                                    (*rad * scale_x).round() as i32,
                                ]);
                            }
                        }

                        layouts.push(ChildHwndLayout {
                            hwnd,
                            x: hx0 as i32,
                            y: hy0 as i32,
                            width: hw as i32,
                            height: hh as i32,
                            visible: true,
                            corner_radius_px: (pane_r * scale_x).round() as i32,
                            round_top: pane_r > 0.5,
                            exclude_rects,
                        });
                        continue;
                    }
                }
            }
            // Any live browser not in visible_keys (including orphaned/demoted/closed keys) is ALWAYS hidden!
            layouts.push(ChildHwndLayout {
                hwnd,
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                visible: false,
                corner_radius_px: 0,
                round_top: true,
                exclude_rects: Vec::new(),
            });
        }

        // Docked Right-Side DevTools child HWND layout
        if let Some(dev_key) = self.devtools_tab_key.as_deref() {
            if let Some(dev_hwnd) = self.cef.devtools_hwnd_for(dev_key) {
                if devtools_visible_here {
                    let dx0 = ((stage_rect.x + stage_rect.width - dev_w) * scale_x).round();
                    let dy0 = (stage_rect.y * scale_y).round();
                    let dw = (dev_w * scale_x).max(0.0).round();
                    let dh = (stage_rect.height * scale_y).max(0.0).round();
                    let dx1 = dx0 + dw;
                    let dy1 = dy0 + dh;
                    let mut exclude_rects = Vec::new();
                    for (cr, rad) in &cutouts {
                        let cx0 = (cr.left() * scale_x).floor();
                        let cy0 = (cr.top() * scale_y).floor();
                        let cx1 = (cr.right() * scale_x).ceil();
                        let cy1 = (cr.bottom() * scale_y).ceil();
                        if cx1 > dx0 && cx0 < dx1 && cy1 > dy0 && cy0 < dy1 {
                            exclude_rects.push([
                                (cx0 - dx0).round() as i32,
                                (cy0 - dy0).round() as i32,
                                (cx1 - dx0).round() as i32,
                                (cy1 - dy0).round() as i32,
                                (*rad * scale_x).round() as i32,
                            ]);
                        }
                    }
                    layouts.push(ChildHwndLayout {
                        hwnd: dev_hwnd,
                        x: dx0 as i32,
                        y: dy0 as i32,
                        width: dw as i32,
                        height: dh as i32,
                        visible: true,
                        corner_radius_px: (pane_r * scale_x).round() as i32,
                        round_top: pane_r > 0.5,
                        exclude_rects,
                    });
                } else {
                    layouts.push(ChildHwndLayout {
                        hwnd: dev_hwnd,
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                        visible: false,
                        corner_radius_px: 0,
                        round_top: true,
                        exclude_rects: Vec::new(),
                    });
                }
            }
        }

        if layouts != self.last_layouts {
            apply_child_layouts(&layouts);
            self.last_layouts = layouts;
        }
    }
}

impl eframe::App for CraniumApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self) {
        self.cef.close_all();
        self.save_workspace();
        self.storage.save_settings(&self.settings);
        std::thread::sleep(Duration::from_millis(120));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let active_visible_cef_hwnd = self.active_tab_id().and_then(|tid| {
            let tab = self.tabs.iter().find(|t| t.id == tid)?;
            let key = self.cef_key_for_tab_ref(tab);
            (!is_internal_page_url(&tab.url))
                .then(|| self.cef.hwnd_for(&key))
                .flatten()
        });
        ensure_focus_for_mode(
            self.host_hwnd,
            active_visible_cef_hwnd,
            self.overlay != OverlayKind::None,
        );
        clear_overlay_cutouts(&ctx);
        clear_caption_drag_rects();
        pump_cef_events();

        let now_inst = Instant::now();
        let dt = now_inst.duration_since(self.last_frame_time).as_secs_f32();
        self.last_frame_time = now_inst;
        let now_sec = ctx.input(|i| i.time);

        if let Some(t) = &self.toast {
            if now_sec >= t.expires_at_sec {
                self.toast = None;
            }
        }

        if now_inst.duration_since(self.last_hibernation_check) > Duration::from_secs(60) {
            self.last_hibernation_check = now_inst;
            self.run_hibernation_sweep();
        }
        // Live Windows Light/Dark detection every ~1.5s when ThemeMode::System is active
        if self.settings.theme == cranium_core::ThemeMode::System {
            static LAST_OS_POLL_SEC: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(0);
            let bucket = (now_sec * 0.67) as u64;
            let prev = LAST_OS_POLL_SEC.swap(bucket, std::sync::atomic::Ordering::Relaxed);
            if prev != bucket {
                let dark_now = is_os_dark_mode();
                if dark_now != self.os_dark {
                    self.os_dark = dark_now;
                    apply_vibrancy(frame, self.settings.vibrancy_material, dark_now);
                }
            }
        }

        let mut actions = Vec::new();
        if take_child_hwnd_clicked() {
            crate::ui::context_menu::close_context_menu(&ctx);
            if self.overlay != OverlayKind::None {
                actions.push(UiAction::SetOverlay(OverlayKind::None));
            }
        }
        self.process_cef_events(&ctx, now_sec, &mut actions);
        for host_act in take_host_shortcuts() {
            self.dispatch_page_shortcut(host_act, &mut actions);
        }
        self.handle_egui_shortcuts(&ctx, &mut actions);

        #[cfg(debug_assertions)]
        if std::env::var("CRANIUM_UI_TOUR").as_deref() == Ok("1") {
            let phase = (now_sec * 10.0) as i32;
            static LAST_PHASE: std::sync::atomic::AtomicI32 =
                std::sync::atomic::AtomicI32::new(-1);
            let prev = LAST_PHASE.load(std::sync::atomic::Ordering::Relaxed);
            let next_step = match phase {
                22..=36 if prev < 1 => Some((1, "downloads")),
                42..=56 if prev < 2 => Some((2, "cmdbar_minimal")),
                62..=76 if prev < 3 => Some((3, "cmdbar_typing")),
                82..=96 if prev < 4 => Some((4, "split_view")),
                102..=118 if prev < 5 => Some((5, "collapse_downloads")),
                _ => None,
            };
            if let Some((step_id, name)) = next_step {
                LAST_PHASE.store(step_id, std::sync::atomic::Ordering::Relaxed);
                match name {
                    "downloads" => {
                        actions.push(UiAction::SetOverlay(OverlayKind::Downloads));
                    }
                    "cmdbar_minimal" => {
                        self.cmd_ui.initialized_for_open = false;
                        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                            initial_query: String::new(),
                        }));
                    }
                    "cmdbar_typing" => {
                        self.cmd_ui.initialized_for_open = false;
                        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                            initial_query: "github".to_string(),
                        }));
                    }
                    "split_view" => {
                        actions.push(UiAction::SetOverlay(OverlayKind::None));
                        actions.push(UiAction::ToggleSplitView);
                    }
                    "collapse_downloads" => {
                        actions.push(UiAction::ExitSplitView);
                        actions.push(UiAction::ToggleSidebar);
                        actions.push(UiAction::SetOverlay(OverlayKind::Downloads));
                    }
                    _ => {}
                }
            }
        } else if std::env::var("CRANIUM_UI_TOUR").as_deref() == Ok("settings") {
            static OPENED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !OPENED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                actions.push(UiAction::SetOverlay(OverlayKind::Settings(
                    cranium_core::SettingsTab::Appearance,
                )));
            }
        }

        // Poll touchpad horizontal swipe gesture across host chrome & Chromium child HWNDs:
        // - Over Sidebar: two-finger horizontal swipe switches Spaces
        // - Over Webpage: two-finger horizontal swipe triggers Back/Forward with Edge Peek
        let sb_w_cur = self.sidebar_spring.value;
        let ptr_pos = ctx.pointer_latest_pos();
        let screen_w = ctx.viewport_rect().width();
        let over_sidebar = self.settings.tab_layout == TabLayoutMode::Sidebar
            && sb_w_cur > 10.0
            && ptr_pos
                .map(|p| {
                    if self.settings.sidebar_side == cranium_core::SidebarSide::Left {
                        p.x <= sb_w_cur + 8.0
                    } else {
                        p.x >= screen_w - sb_w_cur - 8.0
                    }
                })
                .unwrap_or(false);

        let cur_space_idx = self
            .spaces
            .iter()
            .position(|s| s.id == self.active_space_id)
            .unwrap_or(0);
        if !self.sidebar_ui.space_pager_initialized {
            self.sidebar_ui.space_pager_pos = cur_space_idx as f32;
            self.sidebar_ui.space_pager_target = cur_space_idx as f32;
            self.sidebar_ui.space_pager_initialized = true;
        }

        let sidebar_hdelta = take_sidebar_hwheel_delta();
        if over_sidebar && self.spaces.len() > 1 {
            clear_hwheel_accum();
            self.edge_swipe = EdgeSwipeState::default();
            if sidebar_hdelta != 0 {
                // Absorb trailing OS trackpad momentum after a committed switch so one flick never chains Spaces
                if self.sidebar_ui.space_swipe_active
                    || now_sec >= self.sidebar_ui.space_swipe_cooldown_until
                {
                    let anchor = *self
                        .sidebar_ui
                        .space_swipe_anchor_idx
                        .get_or_insert(cur_space_idx);
                    self.sidebar_ui.space_swipe_active = true;
                    self.sidebar_ui.last_space_swipe_sec = now_sec;
                    self.sidebar_ui.space_pager_pos = step_space_swipe_pos(
                        self.sidebar_ui.space_pager_pos,
                        anchor,
                        self.spaces.len(),
                        sidebar_hdelta,
                    );
                }
            }
            if self.sidebar_ui.space_swipe_active
                && now_sec - self.sidebar_ui.last_space_swipe_sec > 0.065
            {
                let anchor = self
                    .sidebar_ui
                    .space_swipe_anchor_idx
                    .take()
                    .unwrap_or(cur_space_idx);
                let target_idx = resolve_space_swipe_target(
                    self.sidebar_ui.space_pager_pos,
                    anchor,
                    self.spaces.len(),
                );
                self.sidebar_ui.space_swipe_active = false;
                self.sidebar_ui.space_pager_target = target_idx as f32;
                if target_idx != cur_space_idx {
                    self.sidebar_ui.space_swipe_cooldown_until = now_sec + 0.30;
                    actions.push(UiAction::SwitchSpace(self.spaces[target_idx].id.clone()));
                }
            }
        } else {
            if self.sidebar_ui.space_swipe_active {
                let anchor = self
                    .sidebar_ui
                    .space_swipe_anchor_idx
                    .take()
                    .unwrap_or(cur_space_idx);
                let target_idx = resolve_space_swipe_target(
                    self.sidebar_ui.space_pager_pos,
                    anchor,
                    self.spaces.len(),
                );
                self.sidebar_ui.space_swipe_active = false;
                self.sidebar_ui.space_pager_target = target_idx as f32;
                if target_idx != cur_space_idx {
                    self.sidebar_ui.space_swipe_cooldown_until = now_sec + 0.30;
                    actions.push(UiAction::SwitchSpace(self.spaces[target_idx].id.clone()));
                }
            }

            let (swipe_dir, swipe_prog, swipe_commit) = poll_horizontal_swipe(now_inst);
            if let Some(dir) = swipe_dir {
                let active_tab = self
                    .active_tab_id()
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id));
                let allowed = active_tab
                    .map(|t| {
                        if dir == SwipeDirection::Back {
                            t.can_go_back
                        } else {
                            t.can_go_forward
                        }
                    })
                    .unwrap_or(false);
                if swipe_commit && allowed {
                    match dir {
                        SwipeDirection::Back => actions.push(UiAction::GoBack),
                        SwipeDirection::Forward => actions.push(UiAction::GoForward),
                    }
                    self.edge_swipe = EdgeSwipeState::default();
                } else {
                    self.edge_swipe = EdgeSwipeState {
                        direction: Some(dir),
                        progress: swipe_prog,
                        can_trigger: allowed && swipe_prog >= 1.0,
                    };
                }
            } else {
                self.edge_swipe = EdgeSwipeState::default();
            }
        }

        // Poll async favicons & step spring physics for smooth 60/120fps animations
        if self.favicons.poll(&ctx) {
            ctx.request_repaint();
        }
        let spring_active = self.sidebar_spring.step(dt);
        let space_anim = self.space_transition.step(dt);
        let pager_anim = if !self.sidebar_ui.space_swipe_active {
            let diff = self.sidebar_ui.space_pager_target - self.sidebar_ui.space_pager_pos;
            if diff.abs() > 0.0015 {
                let speed = if now_sec - self.sidebar_ui.last_space_swipe_sec > 0.25 {
                    15.5 // Snappy click-switch transition on Space dock icons
                } else {
                    9.5 // Smooth trackpad momentum settle
                };
                let factor = 1.0 - (-speed * dt.clamp(0.001, 0.05)).exp();
                self.sidebar_ui.space_pager_pos += diff * factor;
                true
            } else {
                self.sidebar_ui.space_pager_pos = self.sidebar_ui.space_pager_target;
                false
            }
        } else {
            true
        };
        let dl_anim = now_sec - self.sidebar_ui.last_download_complete_sec < 1.5
            || self
                .downloads
                .iter()
                .any(|d| d.state == DownloadState::Progressing);
        if spring_active
            || space_anim
            || pager_anim
            || dl_anim
            || self.edge_swipe.direction.is_some()
            || self.toast.is_some()
        {
            ctx.request_repaint();
        }

        // Resolve Space palette seamlessly from live pager offset (halfway swipe blends both Spaces!)
        let pal = if !self.spaces.is_empty() {
            let max_i = self.spaces.len() - 1;
            let p = self.sidebar_ui.space_pager_pos.clamp(0.0, max_i as f32);
            let li = (p.floor() as usize).min(max_i);
            let ri = (li + 1).min(max_i);
            let frac = p - li as f32;
            let pal_a = CraniumPalette::resolve(self.settings.theme, self.os_dark, &self.spaces[li].theme_id);
            if frac > 0.002 && ri != li {
                let pal_b =
                    CraniumPalette::resolve(self.settings.theme, self.os_dark, &self.spaces[ri].theme_id);
                pal_a.lerp(&pal_b, frac)
            } else {
                pal_a
            }
        } else {
            CraniumPalette::resolve(self.settings.theme, self.os_dark, "cobalt")
        };
        apply_egui_visuals(&ctx, &pal);

        let screen = ctx.viewport_rect();
        let is_focused = ctx.input(|i| i.focused);
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let is_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let visible_ids = self.visible_pane_tab_ids();
        let visible_count = visible_ids.len();
        let split_ratio = self.active_space().map(|s| s.split_ratio).unwrap_or(0.5);
        let split_ori = self
            .active_space()
            .map(|s| s.split_orientation)
            .unwrap_or(SplitOrientation::Horizontal);

        let layout = compute_viewport_bounds(&ViewportLayoutInput {
            window_width: screen.width(),
            window_height: screen.height(),
            tab_layout: self.settings.tab_layout,
            sidebar_side: self.settings.sidebar_side,
            sidebar_width_animated: self.sidebar_spring.value,
            sidebar_collapsed: self.settings.sidebar_collapsed,
            pane_count: visible_count,
            split_ratio,
            split_orientation: split_ori,
            is_fullscreen,
            rounded_frame: self.settings.rounded_web_frame,
        });

        self.last_stage_rect = layout.stage_rect;

        // Draggable splitter between webpage and right-docked DevTools when open on an active tab
        if let Some(dev_key) = self.devtools_tab_key.as_deref() {
            let active_has_dev = visible_ids
                .iter()
                .any(|id| self.cef_key_for_tab(id) == dev_key);
            if active_has_dev && layout.stage_rect.width > 420.0 {
                let st = layout.stage_rect;
                let dev_w = self
                    .devtools_width
                    .clamp(260.0, (st.width * 0.55).max(260.0));
                let div_x = st.x + st.width - dev_w - 6.0;
                let div_r = egui::Rect::from_min_size(
                    egui::Pos2::new(div_x, st.y),
                    egui::vec2(6.0, st.height),
                );
                let resp = ui.interact(
                    div_r,
                    ui.scope_id().with("devtools_splitter"),
                    egui::Sense::drag(),
                );
                if resp.hovered() || resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(div_r.center(), egui::vec2(2.0, st.height)),
                        egui::CornerRadius::ZERO,
                        pal.accent,
                    );
                } else {
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(div_r.center(), egui::vec2(1.0, st.height)),
                        egui::CornerRadius::ZERO,
                        pal.border_variant,
                    );
                }
                if resp.dragged() {
                    if let Some(pos) = ctx.pointer_latest_pos() {
                        self.devtools_width = (st.x + st.width - pos.x)
                            .clamp(260.0, (st.width * 0.55).max(260.0));
                    }
                }
            }
        }

        let active_space_cloned = self.active_space().cloned();
        let active_tab_cloned = self
            .active_tab_id()
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
            .cloned();
        let visible_pane_tabs: Vec<Tab> = visible_ids
            .iter()
            .filter_map(|id| self.tabs.iter().find(|t| &t.id == id).cloned())
            .collect();
        let visible_pane_refs: Vec<&Tab> = visible_pane_tabs.iter().collect();

        // Always keep live webview holes open unless showing an internal page or load error
        let hide_web_holes = false;
        let error_tab_ids: Vec<String> = self.tab_errors.keys().cloned().collect();
        // Draw Stage, Sidebar / Top Bar
        draw_viewport_stage(
            ui,
            &pal,
            &layout,
            self.settings.translucent_sidebar,
            self.settings.address_bar_placement,
            self.settings.tab_layout == TabLayoutMode::Sidebar && self.settings.sidebar_collapsed,
            self.settings.rounded_web_frame,
            hide_web_holes,
            active_space_cloned.as_ref(),
            active_tab_cloned.as_ref(),
            &visible_pane_refs,
            &error_tab_ids,
            &self.bookmarks,
            is_maximized,
            is_fullscreen,
            is_focused,
            now_sec,
            self.wgpu_format,
            &mut actions,
        );

        let command_bar_open = matches!(self.overlay, OverlayKind::CommandBar { .. });
        if layout.sidebar_rect.width > 2.0 && self.settings.tab_layout == TabLayoutMode::Sidebar {
            self.compact_peek_open = false;
            draw_sidebar(
                ui,
                &pal,
                layout.sidebar_rect,
                self.settings.sidebar_width,
                self.settings.sidebar_side,
                self.settings.address_bar_placement,
                self.is_private_mode,
                command_bar_open,
                &self.spaces,
                &self.active_space_id,
                &self.profiles,
                &self.folders,
                &self.tabs,
                &self.bookmarks,
                &self.downloads,
                now_sec,
                &mut self.favicons,
                &mut self.sidebar_ui,
                &mut actions,
            );
        } else if self.settings.tab_layout == TabLayoutMode::Sidebar && self.settings.sidebar_collapsed {
            // Zen Compact Mode: edge-peek floating sidebar drawer when collapsed
            let sb_w = self.settings.sidebar_width.clamp(190.0, 340.0);
            let is_left = self.settings.sidebar_side == cranium_core::SidebarSide::Left;
            let ptr = ctx.pointer_latest_pos();
            let trigger_hit = ptr
                .map(|p| {
                    if is_left {
                        p.x <= 6.0 && p.y >= 34.0
                    } else {
                        p.x >= screen.width() - 6.0 && p.y >= 34.0
                    }
                })
                .unwrap_or(false);
            let keep_open = ptr
                .map(|p| {
                    if is_left {
                        p.x <= sb_w + 18.0
                    } else {
                        p.x >= screen.width() - sb_w - 18.0
                    }
                })
                .unwrap_or(false)
                || command_bar_open
                || egui::Popup::is_any_open(&ctx);

            if trigger_hit {
                self.compact_peek_open = true;
            } else if !keep_open {
                self.compact_peek_open = false;
            }

            let compact_t = ctx.animate_bool_responsive(
                egui::Id::unique("zen_compact_peek"),
                self.compact_peek_open,
            );
            if compact_t > 0.02 {
                let inset = cranium_core::OUTER_INSET;
                let slide_x = if is_left {
                    inset - (1.0 - compact_t) * (sb_w + inset)
                } else {
                    screen.width() - sb_w - inset + (1.0 - compact_t) * (sb_w + inset)
                };
                let drawer_rect = CoreRect {
                    x: slide_x.round(),
                    y: (inset + 34.0).round(),
                    width: sb_w.round(),
                    height: (screen.height() - inset * 2.0 - 34.0).max(200.0).round(),
                };
                let egui_drawer = egui::Rect::from_min_size(
                    egui::Pos2::new(drawer_rect.x, drawer_rect.y),
                    egui::vec2(drawer_rect.width, drawer_rect.height),
                );
                egui::Area::new(egui::Id::unique("zen_compact_drawer"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui_drawer.min)
                    .show(&ctx, |drawer_ui| {
                        let _ = drawer_ui.allocate_exact_size(
                            egui_drawer.size(),
                            egui::Sense::hover(),
                        );
                        drawer_ui.painter().rect_filled(
                            egui_drawer,
                            egui::CornerRadius::same(12),
                            pal.bg_sidebar,
                        );
                        drawer_ui.painter().rect_stroke(
                            egui_drawer,
                            egui::CornerRadius::same(12),
                            egui::Stroke::new(1.0, pal.hairline),
                            egui::StrokeKind::Inside,
                        );
                        draw_sidebar(
                            drawer_ui,
                            &pal,
                            drawer_rect,
                            sb_w,
                            self.settings.sidebar_side,
                            self.settings.address_bar_placement,
                            self.is_private_mode,
                            command_bar_open,
                            &self.spaces,
                            &self.active_space_id,
                            &self.profiles,
                            &self.folders,
                            &self.tabs,
                            &self.bookmarks,
                            &self.downloads,
                            now_sec,
                            &mut self.favicons,
                            &mut self.sidebar_ui,
                            &mut actions,
                        );
                    });
                crate::ui::record_overlay_cutout(&ctx, egui_drawer, 12.0);
            }
        } else {
            self.compact_peek_open = false;
        }
        if layout.top_bar_rect.height > 2.0 {
            draw_top_bar(
                ui,
                &pal,
                layout.top_bar_rect,
                is_focused,
                is_maximized,
                self.settings.tab_layout == TabLayoutMode::Sidebar && self.settings.sidebar_collapsed,
                active_space_cloned.as_ref(),
                &self.tabs,
                active_tab_cloned.as_ref(),
                &mut self.favicons,
                &mut actions,
            );
        }

        // Render native crash-free Cranium internal pages directly inside stage_rect (Order::Middle)
        if let Some(tab) = active_tab_cloned.as_ref() {
            let lower = tab.url.trim().to_ascii_lowercase();
            if lower.starts_with("cranium://settings") || lower.starts_with("chrome://settings") {
                draw_settings_modal(
                    &ctx,
                    &pal,
                    layout.stage_rect,
                    self.settings_ui.active_tab,
                    Some(&tab.id),
                    &mut self.settings,
                    &self.profiles,
                    self.history.len(),
                    &mut self.settings_ui,
                    &mut actions,
                );
            } else if lower.starts_with("cranium://downloads")
                || lower.starts_with("chrome://downloads")
            {
                draw_downloads_full_page(
                    &ctx,
                    &pal,
                    layout.stage_rect,
                    self.settings.rounded_web_frame,
                    &self.downloads,
                    &mut self.downloads_search,
                    &mut actions,
                );
            } else if lower.starts_with("cranium://history") || lower.starts_with("chrome://history") {
                draw_history_full_page(
                    &ctx,
                    &pal,
                    layout.stage_rect,
                    self.settings.rounded_web_frame,
                    &self.history,
                    &mut self.favicons,
                    &mut self.lib_ui,
                    &mut actions,
                );
            } else if let Some(err) = self.tab_errors.get(&tab.id) {
                draw_load_error_page(
                    &ctx,
                    &pal,
                    layout.stage_rect,
                    self.settings.rounded_web_frame,
                    tab,
                    err,
                    &mut actions,
                );
            }
        }

        // Synchronize overlay entrance curves & draw active Overlays
        let is_cmd_bar = matches!(self.overlay, OverlayKind::CommandBar { .. });
        set_command_bar_open(is_cmd_bar);
        if !is_cmd_bar {
            let _ = take_host_edit_shortcuts();
        }
        crate::ui::theme::sync_box_animations(&ctx, &self.overlay);
        match self.overlay.clone() {
            OverlayKind::None => {
                crate::ui::clear_popover_open_passes(&ctx);
            }
            OverlayKind::CommandBar { initial_query } => draw_command_bar(
                &ctx,
                &pal,
                &initial_query,
                self.settings.search_engine,
                self.settings.search_suggestions_enabled,
                active_space_cloned.as_ref(),
                &self.tabs,
                &self.bookmarks,
                &self.history,
                &self.suggest,
                &mut self.favicons,
                &mut self.cmd_ui,
                &mut actions,
            ),
            OverlayKind::FindBar => draw_find_bar(
                &ctx,
                &pal,
                layout.stage_rect,
                &mut self.find,
                &mut self.find_focus_requested,
                &mut actions,
            ),
            OverlayKind::Downloads => draw_downloads_popover(
                &ctx,
                &pal,
                &self.downloads,
                self.settings.tab_layout == TabLayoutMode::Top || self.settings.sidebar_collapsed,
                self.settings.sidebar_side,
                &mut actions,
            ),
            OverlayKind::Extensions => draw_extensions_popover(
                &ctx,
                &pal,
                &self.installed_extensions,
                self.settings.tab_layout == TabLayoutMode::Top || self.settings.sidebar_collapsed,
                self.settings.sidebar_side,
                &mut actions,
            ),
            OverlayKind::SslPopover => draw_ssl_popover(
                &ctx,
                &pal,
                active_space_cloned.as_ref(),
                active_tab_cloned.as_ref(),
                &self.site_permissions,
                self.settings.tab_layout == TabLayoutMode::Top || self.settings.sidebar_collapsed,
                self.settings.sidebar_side,
                &mut actions,
            ),
            OverlayKind::Library(lib_tab) => draw_library_overlay(
                &ctx,
                &pal,
                lib_tab,
                &self.bookmarks,
                &self.history,
                &mut self.favicons,
                &mut self.lib_ui,
                &mut actions,
            ),
            OverlayKind::Settings(set_tab) => draw_settings_modal(
                &ctx,
                &pal,
                layout.stage_rect,
                set_tab,
                None,
                &mut self.settings,
                &self.profiles,
                self.history.len(),
                &mut self.settings_ui,
                &mut actions,
            ),
            OverlayKind::SpaceEditor { create_new } => draw_space_editor(
                &ctx,
                &pal,
                create_new,
                active_space_cloned.as_ref(),
                self.spaces.len(),
                &self.profiles,
                now_sec,
                self.wgpu_format,
                &mut self.space_ui,
                &mut actions,
            ),
        }

        if let Some(status) = self.hover_status.as_deref() {
            draw_hover_status_pill(
                &ctx,
                &pal,
                layout.stage_rect,
                self.settings.rounded_web_frame,
                status,
            );
        }
        if let Some(perm) = self.permission_queue.front_mut() {
            draw_permission_prompt(&ctx, &pal, layout.stage_rect, perm, &mut actions);
        }
        if let Some(dlg) = self.js_dialog_queue.front_mut() {
            draw_js_dialog_modal(&ctx, &pal, layout.stage_rect, dlg, &mut actions);
        }

        draw_edge_peek(&ctx, &pal, layout.stage_rect, &self.edge_swipe);
        draw_toast(&ctx, &pal, self.toast.as_ref());

        // Execute UI actions and recompute layout so CEF child HWNDs immediately match any Space/Split change
        let mut pane_rects_for_cef = layout.pane_rects;
        let mut stage_rect_for_cef = layout.stage_rect;
        if !actions.is_empty() {
            self.apply_actions(&ctx, frame, actions, now_sec);
            let updated_count = self.visible_pane_tab_ids().len();
            let updated_ratio = self.active_space().map(|s| s.split_ratio).unwrap_or(0.5);
            let updated_ori = self
                .active_space()
                .map(|s| s.split_orientation)
                .unwrap_or(SplitOrientation::Horizontal);
            let updated_layout = compute_viewport_bounds(&ViewportLayoutInput {
                window_width: screen.width(),
                window_height: screen.height(),
                tab_layout: self.settings.tab_layout,
                sidebar_side: self.settings.sidebar_side,
                sidebar_width_animated: self.sidebar_spring.value,
                sidebar_collapsed: self.settings.sidebar_collapsed,
                pane_count: updated_count,
                split_ratio: updated_ratio,
                split_orientation: updated_ori,
                is_fullscreen,
                rounded_frame: self.settings.rounded_web_frame,
            });
            pane_rects_for_cef = updated_layout.pane_rects;
            stage_rect_for_cef = updated_layout.stage_rect;
            ctx.request_repaint();
        }
        set_command_bar_open(matches!(self.overlay, OverlayKind::CommandBar { .. }));

        self.sync_cef_child_windows(&ctx, &pane_rects_for_cef, stage_rect_for_cef);
        let post_cef_hwnd = self.active_tab_id().and_then(|tid| {
            let tab = self.tabs.iter().find(|t| t.id == tid)?;
            let key = self.cef_key_for_tab_ref(tab);
            (!is_internal_page_url(&tab.url))
                .then(|| self.cef.hwnd_for(&key))
                .flatten()
        });
        ensure_focus_for_mode(
            self.host_hwnd,
            post_cef_hwnd,
            self.overlay != OverlayKind::None,
        );
        // Keep UI responsive for async CEF callbacks and animations
        ctx.request_repaint_after(Duration::from_millis(24));
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_space_swipe_target, step_space_swipe_pos};

    #[test]
    fn trackpad_space_swipe_clamps_to_at_most_one_space_per_gesture() {
        // 4 Spaces [0, 1, 2, 3], starting at Space 0 with an extreme positive trackpad flick
        let mut pos = 0.0_f32;
        for _ in 0..20 {
            pos = step_space_swipe_pos(pos, 0, 4, 2400);
        }
        assert!(
            pos <= 1.0 + 1e-4,
            "Swipe from Space 0 exceeded +1 boundary: pos={pos}"
        );
        let settled = resolve_space_swipe_target(pos, 0, 4);
        assert_eq!(settled, 1, "Must land on Space 1, never skip to Space 2 or 3");

        // Starting from Space 2 with extreme negative flick (-2400) -> max Space 1
        let mut pos_back = 2.0_f32;
        for _ in 0..20 {
            pos_back = step_space_swipe_pos(pos_back, 2, 4, -2400);
        }
        assert!(pos_back >= 1.0 - 1e-4);
        assert_eq!(resolve_space_swipe_target(pos_back, 2, 4), 1);

        // Micro nudge < 0.26 snaps back cleanly to anchor Space
        let small = step_space_swipe_pos(1.0, 1, 4, 40);
        assert_eq!(resolve_space_swipe_target(small, 1, 4), 1);
    }

    #[test]
    fn shared_favorites_across_spaces_resolve_to_single_cef_key() {
        use cranium_core::{SslStatus, Tab, TabSection};
        let mk_fav = |id: &str, space: &str, url: &str, origin: &str| Tab {
            id: id.to_string(),
            space_id: space.to_string(),
            folder_id: None,
            section: TabSection::Favorite,
            title: "Pinterest".to_string(),
            url: url.to_string(),
            origin_url: origin.to_string(),
            is_loading: false,
            progress: 1.0,
            can_go_back: false,
            can_go_forward: false,
            is_audible: false,
            is_muted: false,
            is_hibernated: false,
            is_reader_mode: false,
            zoom_level: 0.0,
            last_active_ms: 0,
            order: 0,
            ssl: SslStatus::from_url(url, 0),
        };
        let fav_a = mk_fav("t1", "space-1", "https://www.pinterest.com/ideas/", "https://www.pinterest.com/");
        let fav_b = mk_fav("t2", "space-2", "https://www.pinterest.com/", "https://www.pinterest.com");
        assert_eq!(super::canonical_fav_key(&fav_a), super::canonical_fav_key(&fav_b));
        assert!(cranium_core::is_internal_page_url("cranium://settings"));
        assert!(cranium_core::is_internal_page_url("cranium://downloads"));
        assert!(cranium_core::is_internal_page_url("cranium://history"));
        assert!(cranium_core::is_internal_page_url("chrome://settings"));
        assert!(!cranium_core::is_internal_page_url("https://www.pinterest.com"));
    }
}
