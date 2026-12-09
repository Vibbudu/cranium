use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::models::{
    AddressBarPlacement, AppSettings, BookmarkEntry, DownloadItem, DownloadState, Folder,
    HistoryEntry, PersistedWorkspace, Profile, SearchEngineId, SidebarSide, SitePermissionRule,
    Space, SplitOrientation, SslStatus, StartupMode, Tab, TabLayoutMode, TabSection, ThemeMode,
    VibrancyMaterial,
};
use crate::shortcuts::default_shortcuts;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct StorageService {
    data_dir: PathBuf,
    conn: Connection,
}

impl StorageService {
    pub fn open_default() -> Result<Self, String> {
        let dir = if let Some(proj) = ProjectDirs::from("dev", "cranium", "Cranium") {
            proj.data_local_dir().to_path_buf()
        } else {
            PathBuf::from("cranium-data")
        };
        Self::open_at(&dir)
    }

    pub fn open_at(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
        let db_path = dir.join("cranium.db");
        let conn = Connection::open(&db_path).map_err(|e| format!("sqlite open failed: {e}"))?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS history (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                visited_ms INTEGER NOT NULL,
                visit_count INTEGER NOT NULL DEFAULT 1
            );
            CREATE INDEX IF NOT EXISTS idx_history_visited ON history(visited_ms DESC);

            CREATE TABLE IF NOT EXISTS bookmarks (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                folder TEXT NOT NULL,
                created_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS site_permissions (
                origin TEXT NOT NULL,
                permission TEXT NOT NULL,
                allow INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL,
                PRIMARY KEY (origin, permission)
            );
            ",
        )
        .map_err(|e| format!("sqlite schema init failed: {e}"))?;

        let svc = Self {
            data_dir: dir.to_path_buf(),
            conn,
        };
        svc.seed_default_bookmarks();
        Ok(svc)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn seed_default_bookmarks(&self) {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM bookmarks", [], |r| r.get(0))
            .unwrap_or(0);
        if count == 0 {
            let now = now_ms() as i64;
            let _ = self.conn.execute(
                "INSERT OR IGNORE INTO bookmarks (id, url, title, folder, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    "https://www.google.com",
                    "Google",
                    "Favorites",
                    now
                ],
            );
            let _ = self.conn.execute(
                "INSERT OR IGNORE INTO bookmarks (id, url, title, folder, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    "https://developer.mozilla.org",
                    "MDN Web Docs",
                    "Dev",
                    now
                ],
            );
        }
    }

    fn read_json<T: for<'de> serde::Deserialize<'de>>(&self, filename: &str) -> Option<T> {
        let path = self.data_dir.join(filename);
        let raw = fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }

    fn write_json_atomic<T: serde::Serialize>(&self, filename: &str, value: &T) {
        let path = self.data_dir.join(filename);
        let tmp = self.data_dir.join(format!("{filename}.tmp"));
        if let Ok(json) = serde_json::to_string_pretty(value) {
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn default_app_settings() -> AppSettings {
        AppSettings {
            theme: ThemeMode::System,
            vibrancy_material: VibrancyMaterial::Acrylic,
            tab_layout: TabLayoutMode::Sidebar,
            sidebar_side: SidebarSide::Left,
            sidebar_collapsed: false,
            sidebar_width: 264.0,
            search_engine: SearchEngineId::Google,
            ad_block_enabled: true,
            hibernation_minutes: 20,
            home_url: "https://www.google.com".to_string(),
            shortcuts: default_shortcuts(),
            address_bar_placement: AddressBarPlacement::Sidebar,
            translucent_sidebar: true,
            cranium_layout_v1: true,
            shared_favorites_across_spaces: false,
            rounded_web_frame: true,
            open_new_tab_next_to_active: true,
            mru_tab_cycling: false,
            search_suggestions_enabled: true,
            do_not_track: true,
            global_privacy_control: true,
            ask_download_location: false,
            startup_mode: StartupMode::Continue,
        }
    }

    pub fn load_settings(&self) -> AppSettings {
        let mut settings: AppSettings = self
            .read_json("settings.json")
            .unwrap_or_else(Self::default_app_settings);
        if !settings.cranium_layout_v1 {
            settings.address_bar_placement = AddressBarPlacement::Sidebar;
            settings.sidebar_width = 264.0;
            settings.cranium_layout_v1 = true;
            self.write_json_atomic("settings.json", &settings);
        }
        if settings.shortcuts.is_empty() {
            settings.shortcuts = default_shortcuts();
        }
        settings
    }

    pub fn save_settings(&self, settings: &AppSettings) {
        self.write_json_atomic("settings.json", settings);
    }

    pub fn load_workspace(&self) -> PersistedWorkspace {
        if let Some(mut ws) = self.read_json::<PersistedWorkspace>("workspace.json") {
            if !ws.spaces.is_empty() {
                for tab in &mut ws.tabs {
                    tab.is_loading = false;
                    tab.is_hibernated = true;
                }
                if ws.profiles.is_empty() {
                    ws.profiles.push(Profile {
                        id: "default".to_string(),
                        name: "Personal".to_string(),
                        color: [46, 102, 245],
                        is_default: true,
                    });
                }
                return ws;
            }
        }

        let now = now_ms();
        let make_tab = |id: &str,
                        space_id: &str,
                        folder_id: Option<&str>,
                        section: TabSection,
                        title: &str,
                        url: &str,
                        order: i32| Tab {
            id: id.to_string(),
            space_id: space_id.to_string(),
            folder_id: folder_id.map(str::to_string),
            section,
            title: title.to_string(),
            url: url.to_string(),
            origin_url: url.to_string(),
            is_loading: false,
            progress: 1.0,
            can_go_back: false,
            can_go_forward: false,
            is_audible: false,
            is_muted: false,
            is_hibernated: true,
            is_reader_mode: false,
            zoom_level: 0.0,
            last_active_ms: now,
            order,
            ssl: SslStatus::from_url(url, 0),
        };

        PersistedWorkspace {
            spaces: vec![
                Space {
                    id: "space-studio".to_string(),
                    name: "Studio".to_string(),
                    icon: "palette".to_string(),
                    theme_id: "cobalt".to_string(),
                    profile_id: "default".to_string(),
                    active_tab_id: Some("tab-cranium-home".to_string()),
                    split_tab_ids: Vec::new(),
                    split_ratio: 0.5,
                    split_orientation: SplitOrientation::Horizontal,
                    pinned_collapsed: false,
                },
                Space {
                    id: "space-work".to_string(),
                    name: "Work".to_string(),
                    icon: "briefcase".to_string(),
                    theme_id: "sage".to_string(),
                    profile_id: "default".to_string(),
                    active_tab_id: Some("tab-work-rust".to_string()),
                    split_tab_ids: Vec::new(),
                    split_ratio: 0.5,
                    split_orientation: SplitOrientation::Horizontal,
                    pinned_collapsed: false,
                },
                Space {
                    id: "space-play".to_string(),
                    name: "Play".to_string(),
                    icon: "sparkles".to_string(),
                    theme_id: "dusk".to_string(),
                    profile_id: "default".to_string(),
                    active_tab_id: Some("tab-play-hn".to_string()),
                    split_tab_ids: Vec::new(),
                    split_ratio: 0.5,
                    split_orientation: SplitOrientation::Horizontal,
                    pinned_collapsed: false,
                },
            ],
            active_space_id: "space-studio".to_string(),
            folders: vec![Folder {
                id: "folder-launch".to_string(),
                space_id: "space-studio".to_string(),
                title: "Launch".to_string(),
                is_collapsed: false,
                order: 0,
                color: Some([108, 186, 217]),
            }],
            tabs: vec![
                make_tab("tab-fav-github", "space-studio", None, TabSection::Favorite, "GitHub", "https://github.com", 0),
                make_tab("tab-fav-figma", "space-studio", None, TabSection::Favorite, "Figma", "https://www.figma.com", 1),
                make_tab("tab-fav-linear", "space-studio", None, TabSection::Favorite, "Linear", "https://linear.app", 2),
                make_tab("tab-fav-notion", "space-studio", None, TabSection::Favorite, "Notion", "https://www.notion.so", 3),
                make_tab("tab-fav-vercel", "space-studio", None, TabSection::Favorite, "Vercel", "https://vercel.com", 4),
                make_tab("tab-fav-spotify", "space-studio", None, TabSection::Favorite, "Spotify", "https://open.spotify.com", 5),
                make_tab("tab-fav-wiki", "space-studio", None, TabSection::Favorite, "Wikipedia", "https://en.wikipedia.org", 6),
                make_tab("tab-fav-rust", "space-studio", None, TabSection::Favorite, "Rust", "https://www.rust-lang.org", 7),
                make_tab("tab-cranium-home", "space-studio", None, TabSection::Pinned, "Cranium Browser", "https://www.google.com", 0),
                make_tab("tab-cranium-settings", "space-studio", Some("folder-launch"), TabSection::Pinned, "Cranium Settings", "cranium://settings", 1),
                make_tab("tab-launch-mdn", "space-studio", Some("folder-launch"), TabSection::Pinned, "MDN Web Docs", "https://developer.mozilla.org", 2),
                make_tab("tab-pin-hn", "space-studio", None, TabSection::Pinned, "Hacker News", "https://news.ycombinator.com", 3),
                make_tab("tab-today-google", "space-studio", None, TabSection::Today, "Google", "https://www.google.com", 0),
                make_tab("tab-work-rust", "space-work", None, TabSection::Today, "Rust Documentation", "https://doc.rust-lang.org", 0),
                make_tab("tab-play-hn", "space-play", None, TabSection::Today, "Hacker News", "https://news.ycombinator.com", 0),
            ],
            profiles: vec![Profile {
                id: "default".to_string(),
                name: "Personal".to_string(),
                color: [46, 102, 245],
                is_default: true,
            }],
        }
    }

    pub fn save_workspace(&self, ws: &PersistedWorkspace) {
        self.write_json_atomic("workspace.json", ws);
    }

    pub fn load_downloads(&self) -> Vec<DownloadItem> {
        let mut list: Vec<DownloadItem> = self.read_json("downloads.json").unwrap_or_default();
        for d in &mut list {
            if d.state == DownloadState::Progressing {
                d.state = DownloadState::Interrupted;
                d.is_paused = false;
            }
        }
        list
    }

    pub fn save_downloads(&self, downloads: &[DownloadItem]) {
        let slice = if downloads.len() > 200 {
            &downloads[..200]
        } else {
            downloads
        };
        self.write_json_atomic("downloads.json", &slice);
    }

    pub fn record_history(&self, url: &str, title: &str) {
        if url.is_empty() || url.starts_with("about:") {
            return;
        }
        let now = now_ms() as i64;
        let _ = self.conn.execute(
            "INSERT INTO history (id, url, title, visited_ms, visit_count)
             VALUES (?1, ?2, ?3, ?4, 1)
             ON CONFLICT(url) DO UPDATE SET
                title = excluded.title,
                visited_ms = excluded.visited_ms,
                visit_count = history.visit_count + 1",
            params![Uuid::new_v4().to_string(), url, title, now],
        );
    }

    pub fn list_history(&self, limit: usize) -> Vec<HistoryEntry> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, url, title, visited_ms, visit_count FROM history ORDER BY visited_ms DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                visited_ms: r.get(3)?,
                visit_count: r.get(4)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn clear_history_since(&self, min_visited_ms: i64) {
        if min_visited_ms <= 0 {
            let _ = self.conn.execute("DELETE FROM history", []);
        } else {
            let _ = self
                .conn
                .execute("DELETE FROM history WHERE visited_ms >= ?1", params![min_visited_ms]);
        }
    }

    pub fn list_bookmarks(&self) -> Vec<BookmarkEntry> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, url, title, folder, created_ms FROM bookmarks ORDER BY created_ms DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(BookmarkEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                folder: r.get(3)?,
                created_ms: r.get(4)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn toggle_bookmark(&self, url: &str, title: &str) -> bool {
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM bookmarks WHERE url = ?1",
                params![url],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists > 0 {
            let _ = self
                .conn
                .execute("DELETE FROM bookmarks WHERE url = ?1", params![url]);
            false
        } else {
            let _ = self.conn.execute(
                "INSERT INTO bookmarks (id, url, title, folder, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    url,
                    if title.is_empty() { url } else { title },
                    "Bookmarks",
                    now_ms() as i64
                ],
            );
            true
        }
    }

    pub fn remove_bookmark(&self, id: &str) {
        let _ = self
            .conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id]);
    }

    pub fn get_site_permission(&self, origin: &str, permission: &str) -> Option<bool> {
        self.conn
            .query_row(
                "SELECT allow FROM site_permissions WHERE origin = ?1 AND permission = ?2",
                params![origin, permission],
                |r| r.get::<_, i64>(0),
            )
            .ok()
            .map(|v| v != 0)
    }

    pub fn set_site_permission(&self, origin: &str, permission: &str, allow: bool) {
        let _ = self.conn.execute(
            "INSERT INTO site_permissions (origin, permission, allow, updated_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(origin, permission) DO UPDATE SET allow = excluded.allow, updated_ms = excluded.updated_ms",
            params![origin, permission, if allow { 1 } else { 0 }, now_ms() as i64],
        );
    }

    pub fn list_site_permissions(&self) -> Vec<SitePermissionRule> {
        let mut stmt = match self.conn.prepare(
            "SELECT origin, permission, allow, updated_ms FROM site_permissions ORDER BY updated_ms DESC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(SitePermissionRule {
                origin: r.get(0)?,
                permission: r.get(1)?,
                allow: r.get::<_, i64>(2)? != 0,
                updated_ms: r.get::<_, i64>(3)? as u64,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn remove_site_permission(&self, origin: &str, permission: &str) {
        let _ = self.conn.execute(
            "DELETE FROM site_permissions WHERE origin = ?1 AND permission = ?2",
            params![origin, permission],
        );
    }

    pub fn clear_site_permissions(&self) {
        let _ = self.conn.execute("DELETE FROM site_permissions", []);
    }
}
