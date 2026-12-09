pub mod layout;
pub mod models;
pub mod omnibox;
pub mod shortcuts;
pub mod spring;
pub mod storage;
pub mod themes;

pub use layout::*;
pub use models::*;
pub use omnibox::*;
pub use shortcuts::*;
pub use spring::*;
pub use storage::*;
pub use themes::*;

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn viewport_layout_single_and_split() {
        let single = compute_viewport_bounds(&ViewportLayoutInput {
            window_width: 1400.0,
            window_height: 900.0,
            tab_layout: TabLayoutMode::Sidebar,
            sidebar_side: SidebarSide::Left,
            sidebar_width_animated: 256.0,
            sidebar_collapsed: false,
            pane_count: 1,
            split_ratio: 0.5,
            split_orientation: SplitOrientation::Horizontal,
            is_fullscreen: false,
            rounded_frame: true,
        });
        assert_eq!(single.sidebar_rect.width, 256.0);
        assert_eq!(single.caption_strip_rect.height, WINDOW_CAPTION_HEIGHT);
        assert_eq!(single.pane_rects.len(), 1);
        assert_eq!(single.pane_rects[0].x, 256.0 + OUTER_INSET);
        assert_eq!(single.pane_rects[0].y, WINDOW_CAPTION_HEIGHT);
        assert_eq!(single.pane_rects[0].width, 1400.0 - 256.0 - OUTER_INSET * 2.0);
        assert_eq!(
            single.pane_rects[0].height,
            900.0 - WINDOW_CAPTION_HEIGHT - OUTER_INSET
        );
        assert!(single.divider_rect.is_none());

        let split = compute_viewport_bounds(&ViewportLayoutInput {
            window_width: 1200.0,
            window_height: 800.0,
            tab_layout: TabLayoutMode::Sidebar,
            sidebar_side: SidebarSide::Left,
            sidebar_width_animated: 0.0,
            sidebar_collapsed: true,
            pane_count: 2,
            split_ratio: 0.5,
            split_orientation: SplitOrientation::Horizontal,
            is_fullscreen: false,
            rounded_frame: true,
        });
        assert_eq!(split.pane_rects.len(), 2);
        assert!(split.divider_rect.is_some());
        let div_w = split.divider_rect.unwrap().width;
        assert_eq!(
            split.pane_rects[0].width + split.pane_rects[1].width + div_w,
            split.stage_rect.width
        );
    }

    #[test]
    fn omnibox_url_and_search_resolution() {
        let gh = resolve_navigation_input("github.com/cranium/browser", SearchEngineId::Google);
        assert_eq!(gh.kind, NavigationKind::Url);
        assert_eq!(gh.url, "https://github.com/cranium/browser");

        let cr = resolve_navigation_input("cranium://settings", SearchEngineId::Google);
        assert_eq!(cr.kind, NavigationKind::Url);
        assert_eq!(cr.url, "cranium://settings");

        let lh = resolve_navigation_input("localhost:3000/app", SearchEngineId::Google);
        assert_eq!(lh.kind, NavigationKind::Url);
        assert_eq!(lh.url, "http://localhost:3000/app");

        let q = resolve_navigation_input("rust cef browser", SearchEngineId::DuckDuckGo);
        assert_eq!(q.kind, NavigationKind::Search);
        assert_eq!(q.url, "https://duckduckgo.com/?q=rust%20cef%20browser");
    }

    #[test]
    fn spring_converges_to_target() {
        let mut spring = Spring::mac_ui(256.0);
        spring.set_target(0.0);
        let mut steps = 0;
        while spring.step(1.0 / 60.0) && steps < 300 {
            assert!(spring.value >= -0.001, "spring overshot below zero: {}", spring.value);
            steps += 1;
        }
        assert!(steps > 5 && steps < 300);
        assert_eq!(spring.value, 0.0);
    }

    #[test]
    fn favorites_and_space_dock_layout() {
        let f8 = compute_favorites_grid(8, 248.0);
        assert_eq!(f8.columns, 4);
        assert_eq!(f8.rows, 2);
        assert_eq!(f8.tile_height, 40.0);

        let f5 = compute_favorites_grid(5, 248.0);
        assert_eq!(f5.columns, 3);
        assert_eq!(f5.rows, 2);

        let (ws, squeezed) = compute_space_dock_widths(12, Some(2), 217.0);
        assert!(squeezed);
        assert_eq!(ws.len(), 12);
        assert_eq!(ws[2], 22.0);
    }

    #[test]
    fn sqlite_storage_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("cranium_core_test_{}", Uuid::new_v4()));
        let svc = StorageService::open_at(&tmp).unwrap();
        svc.record_history("https://example.com", "Example");
        let hist = svc.list_history(10);
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].url, "https://example.com");

        let added = svc.toggle_bookmark("https://example.com", "Example");
        assert!(added);
        assert!(svc.list_bookmarks().iter().any(|b| b.url == "https://example.com"));

        assert_eq!(svc.get_site_permission("meet.google.com", "Camera"), None);
        svc.set_site_permission("meet.google.com", "Camera", true);
        assert_eq!(svc.get_site_permission("meet.google.com", "Camera"), Some(true));
        let perms = svc.list_site_permissions();
        assert_eq!(perms.len(), 1);
        assert_eq!(perms[0].origin, "meet.google.com");
        assert!(perms[0].allow);
        svc.remove_site_permission("meet.google.com", "Camera");
        assert_eq!(svc.get_site_permission("meet.google.com", "Camera"), None);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cranium_settings_roundtrip_and_narrow_layout() {
        let tmp = std::env::temp_dir().join(format!("cranium_core_set_{}", Uuid::new_v4()));
        let svc = StorageService::open_at(&tmp).unwrap();
        let mut s = svc.load_settings();
        assert!(s.rounded_web_frame);
        assert!(s.search_suggestions_enabled);
        assert!(s.global_privacy_control);
        s.mru_tab_cycling = true;
        s.startup_mode = StartupMode::SpecificPage;
        svc.save_settings(&s);
        let loaded = svc.load_settings();
        assert!(loaded.mru_tab_cycling);
        assert_eq!(loaded.startup_mode, StartupMode::SpecificPage);
        let _ = std::fs::remove_dir_all(&tmp);

        // Small window collapsed layout & fullscreen collapsed chrome check
        let small = compute_viewport_bounds(&ViewportLayoutInput {
            window_width: 520.0,
            window_height: 380.0,
            tab_layout: TabLayoutMode::Sidebar,
            sidebar_side: SidebarSide::Left,
            sidebar_width_animated: 0.0,
            sidebar_collapsed: true,
            pane_count: 1,
            split_ratio: 0.5,
            split_orientation: SplitOrientation::Horizontal,
            is_fullscreen: false,
            rounded_frame: true,
        });
        assert_eq!(small.top_bar_rect.height, COLLAPSED_TOP_BAR_HEIGHT);
        assert!(small.stage_rect.width > 500.0 && small.stage_rect.height > 320.0);

        let fs = compute_viewport_bounds(&ViewportLayoutInput {
            window_width: 1920.0,
            window_height: 1080.0,
            tab_layout: TabLayoutMode::Sidebar,
            sidebar_side: SidebarSide::Left,
            sidebar_width_animated: 0.0,
            sidebar_collapsed: true,
            pane_count: 1,
            split_ratio: 0.5,
            split_orientation: SplitOrientation::Horizontal,
            is_fullscreen: true,
            rounded_frame: true,
        });
        assert_eq!(fs.top_bar_rect.height, 0.0);
        assert_eq!(fs.caption_strip_rect.height, 0.0);
        assert_eq!(fs.stage_rect.width, 1920.0);
        assert_eq!(fs.stage_rect.height, 1080.0);
    }
}
