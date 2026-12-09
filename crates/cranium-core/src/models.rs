use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VibrancyMaterial {
    Acrylic,
    Mica,
    Tabbed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabLayoutMode {
    Sidebar,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngineId {
    Google,
    DuckDuckGo,
    Bing,
    Brave,
    Perplexity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitOrientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AddressBarPlacement {
    #[default]
    Toolbar,
    Sidebar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabSection {
    Favorite,
    Pinned,
    Today,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub theme_id: String,
    pub profile_id: String,
    pub active_tab_id: Option<String>,
    pub split_tab_ids: Vec<String>,
    pub split_ratio: f32,
    pub split_orientation: SplitOrientation,
    #[serde(default)]
    pub pinned_collapsed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub space_id: String,
    pub title: String,
    pub is_collapsed: bool,
    pub order: i32,
    #[serde(default)]
    pub color: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SslStatus {
    pub secure: bool,
    pub host: String,
    pub protocol: String,
    pub blocked_trackers: u32,
}

impl SslStatus {
    pub fn from_url(url: &str, blocked_trackers: u32) -> Self {
        let lower = url.to_ascii_lowercase();
        let secure = lower.starts_with("https://")
            || lower.starts_with("cranium://")
            || lower.starts_with("chrome://")
            || lower.starts_with("about:");
        let protocol = if let Some(idx) = url.find("://") {
            format!("{}:", &url[..idx])
        } else {
            "about:".to_string()
        };
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or(url)
            .to_string();
        Self {
            secure,
            host,
            protocol,
            blocked_trackers,
        }
    }
}

pub fn is_internal_page_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.is_empty()
        || u == "about:blank"
        || u.starts_with("cranium://settings")
        || u.starts_with("cranium://downloads")
        || u.starts_with("cranium://history")
        || u.starts_with("chrome://settings")
        || u.starts_with("chrome://downloads")
        || u.starts_with("chrome://history")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tab {
    pub id: String,
    pub space_id: String,
    pub folder_id: Option<String>,
    pub section: TabSection,
    pub title: String,
    pub url: String,
    pub origin_url: String,
    pub is_loading: bool,
    pub progress: f32,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_audible: bool,
    pub is_muted: bool,
    pub is_hibernated: bool,
    pub is_reader_mode: bool,
    pub zoom_level: f64,
    pub last_active_ms: u64,
    pub order: i32,
    pub ssl: SslStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadState {
    Progressing,
    Completed,
    Cancelled,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub cef_id: u32,
    pub filename: String,
    pub url: String,
    pub save_path: String,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub state: DownloadState,
    pub is_paused: bool,
    pub started_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub visited_ms: i64,
    pub visit_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub folder: String,
    pub created_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub id: String,
    pub label: String,
    pub accelerator: String,
    pub category: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartupMode {
    #[default]
    Continue,
    NewTab,
    SpecificPage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub vibrancy_material: VibrancyMaterial,
    pub tab_layout: TabLayoutMode,
    pub sidebar_side: SidebarSide,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub search_engine: SearchEngineId,
    pub ad_block_enabled: bool,
    pub hibernation_minutes: u32,
    pub home_url: String,
    pub shortcuts: Vec<ShortcutBinding>,
    #[serde(default)]
    pub address_bar_placement: AddressBarPlacement,
    #[serde(default = "default_true")]
    pub translucent_sidebar: bool,
    #[serde(default = "default_true")]
    pub cranium_layout_v1: bool,
    #[serde(default)]
    pub shared_favorites_across_spaces: bool,
    #[serde(default = "default_true")]
    pub rounded_web_frame: bool,
    #[serde(default = "default_true")]
    pub open_new_tab_next_to_active: bool,
    #[serde(default)]
    pub mru_tab_cycling: bool,
    #[serde(default = "default_true")]
    pub search_suggestions_enabled: bool,
    #[serde(default = "default_true")]
    pub do_not_track: bool,
    #[serde(default = "default_true")]
    pub global_privacy_control: bool,
    #[serde(default)]
    pub ask_download_location: bool,
    #[serde(default)]
    pub startup_mode: StartupMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Profiles,
    Appearance,
    Privacy,
    Performance,
    Search,
    DefaultBrowser,
    General,
    Downloads,
    System,
    Reset,
    About,
    Shortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryTab {
    Bookmarks,
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayKind {
    None,
    CommandBar { initial_query: String },
    FindBar,
    Downloads,
    Extensions,
    SslPopover,
    Library(LibraryTab),
    Settings(SettingsTab),
    SpaceEditor { create_new: bool },
}

#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub query: String,
    pub active_match_ordinal: i32,
    pub matches: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    Back,
    Forward,
}

#[derive(Debug, Clone, Default)]
pub struct EdgeSwipeState {
    pub direction: Option<SwipeDirection>,
    pub progress: f32,
    pub can_trigger: bool,
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub expires_at_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SitePermissionRule {
    pub origin: String,
    pub permission: String,
    pub allow: bool,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedWorkspace {
    pub spaces: Vec<Space>,
    pub active_space_id: String,
    pub folders: Vec<Folder>,
    pub tabs: Vec<Tab>,
    pub profiles: Vec<Profile>,
}
