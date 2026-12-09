use cranium_core::{AddressBarPlacement, BookmarkEntry, OverlayKind, Space, Tab};
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Sense, Ui};

use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_icon, icon_button, IconKind};
use crate::ui::theme::{font_url, snap_px, CraniumPalette};
use crate::ui::window_controls::{draw_windows_caption_controls, WindowButtonAction};

fn friendly_host_label(url: &str) -> String {
    if url.is_empty() || url == "about:blank" {
        return "Search or Enter URL…".to_string();
    }
    let after = url.split("://").nth(1).unwrap_or(url);
    let host = after.split('/').next().unwrap_or(after);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// Renders Cranium's top toolbar strip directly above the Web Pane Card,
/// plus Windows 11 top-right `[ — ] [ □ ] [ × ]` caption buttons.
#[allow(clippy::too_many_arguments)]
pub fn draw_window_pane_toolbar(
    ui: &mut Ui,
    pal: &CraniumPalette,
    cap_rect: Rect,
    address_placement: AddressBarPlacement,
    sidebar_collapsed: bool,
    in_split: bool,
    active_space: Option<&Space>,
    active_tab: Option<&Tab>,
    bookmarks: &[BookmarkEntry],
    is_maximized: bool,
    is_focused: bool,
    time_sec: f64,
    actions: &mut Vec<UiAction>,
) {
    let controls_w = 138.0_f32.min(cap_rect.width());
    let pointer = ui.ctx().pointer_latest_pos();
    let bar_hovered = pointer.map(|p| cap_rect.contains(p)).unwrap_or(false);

    let bar_inner = Rect::from_min_max(
        Pos2::new(cap_rect.left() + 4.0, cap_rect.top()),
        Pos2::new((cap_rect.right() - controls_w - 4.0).max(cap_rect.left() + 40.0), cap_rect.bottom()),
    );

    if in_split {
        // Each split pane card renders its own per-pane toolbar, so the top window strip
        // only holds Sidebar Toggle (if collapsed), clean drag area, and Exit Split.
        let mut tb = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar_inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        tb.spacing_mut().item_spacing.x = 4.0;
        if sidebar_collapsed
            && icon_button(
                &mut tb,
                "pt_expand_sb_split",
                IconKind::SidebarToggle,
                28.0,
                pal.toolbar_fg_dim,
                pal.toolbar_hover,
                true,
                "Show Sidebar (Ctrl+S)",
            )
            .clicked()
        {
            actions.push(UiAction::ToggleSidebar);
        }
        let drag_w = tb.available_width().max(20.0);
        let (drag_r, drag_resp) = tb.allocate_exact_size(egui::vec2(drag_w, 28.0), Sense::click_and_drag());
        crate::win32_chrome::register_caption_drag_rect(drag_r, ui.ctx().pixels_per_point());
        if drag_resp.drag_started() {
            actions.push(UiAction::StartWindowDrag);
        } else if drag_resp.double_clicked() {
            actions.push(UiAction::MaximizeToggleWindow);
        }
        if let Some(sp) = active_space {
            tb.painter().with_clip_rect(drag_r).text(
                drag_r.center(),
                Align2::CENTER_CENTER,
                format!("{} — Split View", sp.name),
                FontId::proportional(12.0),
                pal.toolbar_fg_dim,
            );
        }
    } else if address_placement == AddressBarPlacement::Toolbar {
        let mut tb = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar_inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        tb.spacing_mut().item_spacing.x = 2.0;

        if sidebar_collapsed
            && icon_button(
                &mut tb,
                "pt_expand_sb",
                IconKind::SidebarToggle,
                28.0,
                pal.toolbar_fg_dim,
                pal.toolbar_hover,
                true,
                "Show Sidebar (Ctrl+S)",
            )
            .clicked()
        {
            actions.push(UiAction::ToggleSidebar);
        }

        let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
        let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
        let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

        if icon_button(
            &mut tb,
            "pt_back",
            IconKind::Back,
            28.0,
            pal.toolbar_fg_dim,
            pal.toolbar_hover,
            can_back,
            "Go Back (Alt+Left)",
        )
        .clicked()
        {
            actions.push(UiAction::GoBack);
        }

        if icon_button(
            &mut tb,
            "pt_fwd",
            IconKind::Forward,
            28.0,
            pal.toolbar_fg_dim,
            pal.toolbar_hover,
            can_fwd,
            "Go Forward (Alt+Right)",
        )
        .clicked()
        {
            actions.push(UiAction::GoForward);
        }

        if icon_button(
            &mut tb,
            "pt_reload",
            if is_loading { IconKind::Stop } else { IconKind::Reload },
            28.0,
            pal.toolbar_fg_dim,
            pal.toolbar_hover,
            active_tab.is_some(),
            if is_loading { "Stop Loading" } else { "Refresh (Ctrl+R)" },
        )
        .clicked()
        {
            if is_loading {
                actions.push(UiAction::StopLoad);
            } else {
                actions.push(UiAction::Reload { hard: false });
            }
        }

        // Right tool slot width (Reader, Bookmark, Copy, Sliders)
        let right_tools_w = if active_tab.is_some() { 116.0 } else { 8.0 };
        let center_w = (tb.available_width() - right_tools_w).max(80.0);

        let (center_slot, _) = tb.allocate_exact_size(egui::vec2(center_w, 28.0), Sense::hover());

        // Drag on non-pill portion of center_slot
        let label = active_tab
            .map(|t| friendly_host_label(&t.url))
            .unwrap_or_else(|| "Search or Enter URL…".to_string());
        let pill_w = (label.len() as f32 * 7.6 + 44.0).clamp(150.0, (center_w - 16.0).max(150.0));
        let url_pill = Rect::from_center_size(center_slot.center(), egui::vec2(pill_w, 25.0));

        // Left & right drag zones beside centered URL pill (native HTCAPTION + egui fallback)
        let ppp = ui.ctx().pixels_per_point();
        if url_pill.left() - center_slot.left() > 8.0 {
            let ld = Rect::from_min_max(center_slot.left_top(), Pos2::new(url_pill.left(), center_slot.bottom()));
            crate::win32_chrome::register_caption_drag_rect(ld, ppp);
            let resp = tb.interact(ld, tb.scope_id().with("pt_drag_l"), Sense::click_and_drag());
            if resp.drag_started() {
                actions.push(UiAction::StartWindowDrag);
            } else if resp.double_clicked() {
                actions.push(UiAction::MaximizeToggleWindow);
            }
        }
        if center_slot.right() - url_pill.right() > 8.0 {
            let rd = Rect::from_min_max(Pos2::new(url_pill.right(), center_slot.top()), center_slot.right_bottom());
            crate::win32_chrome::register_caption_drag_rect(rd, ppp);
            let resp = tb.interact(rd, tb.scope_id().with("pt_drag_r"), Sense::click_and_drag());
            if resp.drag_started() {
                actions.push(UiAction::StartWindowDrag);
            } else if resp.double_clicked() {
                actions.push(UiAction::MaximizeToggleWindow);
            }
        }

        // Centered friendly URL button
        let url_resp = tb.interact(url_pill, tb.scope_id().with("pt_url_pill"), Sense::click());
        if url_resp.hovered() {
            tb.painter()
                .rect_filled(url_pill, CornerRadius::same(7), pal.toolbar_hover);
        }
        let icon_x = url_pill.center().x - (label.len() as f32 * 3.5).min(url_pill.width() * 0.36) - 10.0;
        let is_secure = active_tab.map(|t| t.ssl.secure).unwrap_or(true);
        draw_icon(
            tb.painter(),
            Pos2::new(icon_x.max(url_pill.left() + 12.0), url_pill.center().y),
            11.5,
            if is_secure { IconKind::Link } else { IconKind::Warning },
            if is_secure { pal.toolbar_fg_dim } else { Color32::from_rgb(245, 190, 72) },
        );
        tb.painter().with_clip_rect(url_pill).text(
            Pos2::new(icon_x.max(url_pill.left() + 12.0) + 12.0, url_pill.center().y),
            Align2::LEFT_CENTER,
            label,
            font_url(14.0),
            if active_tab.is_some() {
                pal.toolbar_fg
            } else {
                pal.toolbar_fg_dim
            },
        );
        if url_resp.clicked() {
            actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                initial_query: active_tab.map(|t| t.url.clone()).unwrap_or_default(),
            }));
        }
        url_resp.on_hover_text("Edit URL or Search (Ctrl+L)");

        // Right toolbar actions
        if let Some(tab) = active_tab {
            let is_bm = bookmarks.iter().any(|b| b.url == tab.url);
            if icon_button(
                &mut tb,
                "pt_reader",
                IconKind::Reader,
                26.0,
                if tab.is_reader_mode { pal.accent } else { pal.toolbar_fg_dim },
                pal.toolbar_hover,
                true,
                "Reader Mode",
            )
            .clicked()
            {
                actions.push(UiAction::ToggleReaderMode);
            }
            if icon_button(
                &mut tb,
                "pt_bm",
                if is_bm { IconKind::StarFilled } else { IconKind::StarOutline },
                26.0,
                if is_bm { Color32::from_rgb(248, 198, 72) } else { pal.toolbar_fg_dim },
                pal.toolbar_hover,
                true,
                if is_bm { "Remove Bookmark" } else { "Bookmark Page" },
            )
            .clicked()
            {
                actions.push(UiAction::ToggleBookmark);
            }
            if icon_button(
                &mut tb,
                "pt_copy",
                IconKind::Copy,
                26.0,
                pal.toolbar_fg_dim,
                pal.toolbar_hover,
                true,
                "Copy URL (Ctrl+Shift+C)",
            )
            .clicked()
            {
                actions.push(UiAction::CopyCurrentUrl);
            }
            if icon_button(
                &mut tb,
                "pt_ssl",
                IconKind::Sliders,
                26.0,
                pal.toolbar_fg_dim,
                pal.toolbar_hover,
                true,
                "Site Controls & Security",
            )
            .clicked()
            {
                actions.push(UiAction::SetOverlay(OverlayKind::SslPopover));
            }
        }
    } else {
        // Slim Unified Window Titlebar (`[ Title   110% ] ... [ —  □  × ]`)
        let left_x = cap_rect.left() + 14.0;
        let title_r = Rect::from_min_max(
            Pos2::new(left_x.min(bar_inner.right()), bar_inner.top()),
            bar_inner.right_bottom(),
        );
        crate::win32_chrome::register_caption_drag_rect(title_r, ui.ctx().pixels_per_point());
        let drag_resp = ui.interact(title_r, ui.scope_id().with("cap_drag"), Sense::click_and_drag());
        if drag_resp.drag_started() {
            actions.push(UiAction::StartWindowDrag);
        } else if drag_resp.double_clicked() {
            actions.push(UiAction::MaximizeToggleWindow);
        }

        let mut cursor_x = snap_px(ui.ctx(), title_r.left());

        let tab_label = active_tab
            .map(|t| {
                if !t.title.is_empty() {
                    t.title.as_str()
                } else if !t.url.is_empty() && t.url != "about:blank" {
                    t.url.as_str()
                } else {
                    "New Tab"
                }
            })
            .unwrap_or("New Tab");

        let title_galley = ui.painter().layout_no_wrap(
            tab_label.to_string(),
            FontId::proportional(12.2),
            pal.text_secondary,
        );
        let max_title_w = (title_r.right() - cursor_x - 84.0).max(60.0);
        let shown_w = title_galley.rect.width().min(max_title_w);
        let title_clip = Rect::from_min_max(
            Pos2::new(cursor_x, cap_rect.top()),
            Pos2::new(cursor_x + shown_w + 2.0, cap_rect.bottom()),
        );
        let title_y = snap_px(ui.ctx(), cap_rect.center().y - title_galley.rect.height() * 0.5);
        ui.painter().with_clip_rect(title_clip).galley(
            Pos2::new(cursor_x, title_y),
            title_galley,
            pal.text_secondary,
        );
        cursor_x += shown_w + 10.0;

        if let Some(tab) = active_tab {
            if tab.zoom_level.abs() > 0.01 && cursor_x + 54.0 < bar_inner.right() {
                let pct = (100.0 * 1.2_f64.powf(tab.zoom_level)).round() as i32;
                let zoom_r = Rect::from_center_size(
                    Pos2::new(cursor_x + 22.0, cap_rect.center().y),
                    egui::vec2(44.0, 20.0),
                );
                let z_resp = ui.interact(zoom_r, ui.scope_id().with("cap_zoom_reset"), Sense::click());
                ui.painter().rect_filled(
                    zoom_r,
                    CornerRadius::same(6),
                    if z_resp.hovered() { pal.bg_container_high } else { pal.bg_container },
                );
                ui.painter().text(
                    zoom_r.center(),
                    Align2::CENTER_CENTER,
                    format!("{pct}%"),
                    FontId::proportional(11.0),
                    pal.text_secondary,
                );
                if z_resp.clicked() {
                    actions.push(UiAction::ResetZoom);
                }
                z_resp.on_hover_text("Reset Page Zoom (Ctrl+0)");
            }
        }
        let _ = active_space;
    }

    // Top-center subtle loading bar when active tab is loading
    if let Some(tab) = active_tab {
        if tab.is_loading {
            let bar_w = 112.0;
            let bar_rect = Rect::from_center_size(
                Pos2::new(cap_rect.center().x, cap_rect.top() + 3.0),
                egui::vec2(bar_w, 2.5),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), pal.hairline);
            let t = ((time_sec * 1.15) % 1.0) as f32;
            let fill_x = bar_rect.left() + t * (bar_w * 0.55);
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(fill_x, bar_rect.top()), egui::vec2(bar_w * 0.45, 2.5)),
                CornerRadius::same(2),
                pal.accent,
            );
        }
    }

    // Native Windows 11 Caption Controls pinned flush top-right (`y = 0, x = right`) for Fitts's Law corner hits
    let controls_rect = Rect::from_min_max(
        Pos2::new((cap_rect.right() - controls_w).max(cap_rect.left()), cap_rect.top()),
        Pos2::new(cap_rect.right(), cap_rect.bottom()),
    );
    let mut cap_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(controls_rect)
            .layout(Layout::right_to_left(Align::Min)),
    );
    match draw_windows_caption_controls(&mut cap_ui, pal, is_maximized, is_focused) {
        WindowButtonAction::Close => actions.push(UiAction::CloseWindow),
        WindowButtonAction::Minimize => actions.push(UiAction::MinimizeWindow),
        WindowButtonAction::MaximizeToggle => actions.push(UiAction::MaximizeToggleWindow),
        WindowButtonAction::None => {}
    }

    let _ = bar_hovered;
}

/// Renders an individual Split Pane's compact 32px toolbar inside its card (`PaneToolbarView` inSplit=true).
pub fn draw_split_pane_header(
    ui: &mut Ui,
    pal: &CraniumPalette,
    header_rect: Rect,
    tab: &Tab,
    is_focused_pane: bool,
    split_orientation: cranium_core::SplitOrientation,
    actions: &mut Vec<UiAction>,
) {
    let header_bg = if pal.is_dark {
        Color32::from_rgb(28, 30, 38)
    } else {
        Color32::from_rgb(246, 247, 251)
    };
    ui.painter().rect_filled(
        header_rect,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        header_bg,
    );
    ui.painter().line_segment(
        [header_rect.left_bottom(), header_rect.right_bottom()],
        egui::Stroke::new(1.0, pal.hairline),
    );

    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header_rect.shrink2(egui::vec2(6.0, 2.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 2.0;

    let fg = if is_focused_pane {
        pal.text_primary
    } else {
        pal.text_secondary
    };

    if icon_button(
        &mut row,
        ("sp_back", &tab.id),
        IconKind::Back,
        24.0,
        fg,
        pal.hover_bg,
        tab.can_go_back,
        "Pane Back",
    )
    .clicked()
    {
        actions.push(UiAction::ActivateTab(tab.id.clone()));
        actions.push(UiAction::GoBackPane(tab.id.clone()));
    }
    if icon_button(
        &mut row,
        ("sp_fwd", &tab.id),
        IconKind::Forward,
        24.0,
        fg,
        pal.hover_bg,
        tab.can_go_forward,
        "Pane Forward",
    )
    .clicked()
    {
        actions.push(UiAction::ActivateTab(tab.id.clone()));
        actions.push(UiAction::GoForwardPane(tab.id.clone()));
    }
    if icon_button(
        &mut row,
        ("sp_reload", &tab.id),
        if tab.is_loading { IconKind::Stop } else { IconKind::Reload },
        24.0,
        fg,
        pal.hover_bg,
        true,
        "Pane Reload",
    )
    .clicked()
    {
        actions.push(UiAction::ActivateTab(tab.id.clone()));
        actions.push(UiAction::ReloadPane {
            tab_id: tab.id.clone(),
            hard: false,
        });
    }

    let url_w = (row.available_width() - 56.0).max(40.0);
    let (url_r, url_resp) = row.allocate_exact_size(egui::vec2(url_w, 22.0), Sense::click());
    if url_resp.hovered() {
        row.painter()
            .rect_filled(url_r, CornerRadius::same(6), pal.hover_bg);
    }
    row.painter().with_clip_rect(url_r).text(
        Pos2::new(url_r.left() + 8.0, url_r.center().y),
        Align2::LEFT_CENTER,
        friendly_host_label(&tab.url),
        FontId::proportional(12.0),
        fg,
    );
    if url_resp.clicked() {
        actions.push(UiAction::ActivateTab(tab.id.clone()));
        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
            initial_query: tab.url.clone(),
        }));
    }

    if icon_button(
        &mut row,
        ("sp_orient", &tab.id),
        IconKind::SplitView,
        24.0,
        fg,
        pal.hover_bg,
        true,
        "Toggle Horizontal / Vertical Split",
    )
    .clicked()
    {
        let next = match split_orientation {
            cranium_core::SplitOrientation::Horizontal => cranium_core::SplitOrientation::Vertical,
            cranium_core::SplitOrientation::Vertical => cranium_core::SplitOrientation::Horizontal,
        };
        actions.push(UiAction::SetSplitOrientation(next));
    }

    if icon_button(
        &mut row,
        ("sp_close", &tab.id),
        IconKind::Close,
        24.0,
        fg,
        pal.hover_bg,
        true,
        "Close Split Pane",
    )
    .clicked()
    {
        actions.push(UiAction::CloseSplitPane(tab.id.clone()));
    }
}
