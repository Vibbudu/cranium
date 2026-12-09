use cranium_core::{
    clamp_sidebar_width, AddressBarPlacement, BookmarkEntry, DownloadItem, DownloadState, Folder,
    OverlayKind, Profile, SidebarSide, Space, Tab, TabSection,
};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Id, IdSalt, Layout, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui,
};

use crate::favicons::FaviconCache;
use crate::ui::actions::UiAction;
use crate::ui::favorites_grid::draw_favorites_grid;
use crate::ui::icons::{
    draw_favicon_or_fallback, draw_icon, draw_icon_rotated, icon_button, IconKind,
};
use crate::ui::sidebar_rows::{draw_divider_row, draw_folder_row, draw_split_row, draw_tab_row};
use crate::ui::space_dock::{draw_active_space_header, draw_space_dock};
use crate::ui::theme::{font_medium, font_url, snap_px, snap_rect, CraniumPalette};

fn hostname_label(url: &str) -> String {
    if url.is_empty() || url == "about:blank" {
        return "Search or Enter URL...".to_string();
    }
    let after = url.split("://").nth(1).unwrap_or(url);
    let host = after.split('/').next().unwrap_or(after);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

pub struct SidebarUiState {
    pub creating_folder: bool,
    pub new_folder_name: String,
    pub renaming_folder_id: Option<String>,
    pub rename_folder_buf: String,
    pub dragging_tab_id: Option<String>,
    pub resizing_edge: bool,
    pub copied_until_sec: f64,
    pub refresh_spin_until: f64,
    pub space_pager_pos: f32,
    pub space_pager_target: f32,
    pub space_pager_initialized: bool,
    pub space_swipe_active: bool,
    pub last_space_swipe_sec: f64,
    pub space_swipe_anchor_idx: Option<usize>,
    pub space_swipe_cooldown_until: f64,
    pub last_download_complete_sec: f64,
}

impl Default for SidebarUiState {
    fn default() -> Self {
        Self {
            creating_folder: false,
            new_folder_name: String::new(),
            renaming_folder_id: None,
            rename_folder_buf: String::new(),
            dragging_tab_id: None,
            resizing_edge: false,
            copied_until_sec: 0.0,
            refresh_spin_until: -100.0,
            space_pager_pos: 0.0,
            space_pager_target: 0.0,
            space_pager_initialized: false,
            space_swipe_active: false,
            last_space_swipe_sec: 0.0,
            space_swipe_anchor_idx: None,
            space_swipe_cooldown_until: 0.0,
            last_download_complete_sec: -100.0,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar(
    ui: &mut Ui,
    pal: &CraniumPalette,
    rect: cranium_core::Rect,
    full_sidebar_width: f32,
    side: SidebarSide,
    _address_placement: AddressBarPlacement,
    is_incognito: bool,
    command_bar_open: bool,
    spaces: &[Space],
    active_space_id: &str,
    _profiles: &[Profile],
    folders: &[Folder],
    tabs: &[Tab],
    _bookmarks: &[BookmarkEntry],
    downloads: &[DownloadItem],
    now_sec: f64,
    favicons: &mut FaviconCache,
    state: &mut SidebarUiState,
    actions: &mut Vec<UiAction>,
) {
    if rect.width < 28.0 {
        return;
    }
    let area_rect = Rect::from_min_size(
        Pos2::new(rect.x.round(), rect.y.round()),
        egui::vec2(rect.width.round(), rect.height.round()),
    );
    let pointer = ui.ctx().pointer_latest_pos();

    // Sidebar background + 1px divider border
    ui.painter()
        .rect_filled(area_rect, CornerRadius::ZERO, pal.bg_sidebar);
    let border_x = if side == SidebarSide::Left {
        area_rect.right() - 0.5
    } else {
        area_rect.left() + 0.5
    };
    ui.painter().line_segment(
        [
            Pos2::new(border_x, area_rect.top()),
            Pos2::new(border_x, area_rect.bottom()),
        ],
        Stroke::new(1.0, pal.border_variant),
    );

    let active_space = spaces
        .iter()
        .find(|s| s.id == active_space_id)
        .or_else(|| spaces.first());
    let active_tab = active_space
        .and_then(|s| s.active_tab_id.as_deref())
        .and_then(|tid| tabs.iter().find(|t| t.id == tid));
    let sidebar_hovered = pointer.map(|p| area_rect.contains(p)).unwrap_or(false);

    // Slide full-width drawer behind `area_rect` clip during Ctrl+S collapse
    let drawer_w = full_sidebar_width.max(area_rect.width()).round();
    let drawer_left = if side == SidebarSide::Left {
        (area_rect.right() - drawer_w).round()
    } else {
        area_rect.left().round()
    };
    let drawer_rect = Rect::from_min_size(
        Pos2::new(drawer_left, area_rect.top()),
        egui::vec2(drawer_w, area_rect.height()),
    );

    let outer_ui = ui;
    let mut child = outer_ui.new_child(
        egui::UiBuilder::new()
            .max_rect(drawer_rect.shrink2(egui::vec2(12.0, 10.0)))
            .layout(Layout::top_down(Align::LEFT)),
    );
    child.set_clip_rect(area_rect);
    let ui = &mut child;
    ui.spacing_mut().item_spacing = egui::vec2(4.0, 8.0);

    // 1. Clean Borderless Top Navigation Bar (zero redundant box wrapper)
    let cap_w = ui.available_width();
    let (cap_r, _) = ui.allocate_exact_size(egui::vec2(cap_w, 30.0), Sense::hover());
    let mut cap_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(cap_r)
            .layout(Layout::left_to_right(Align::Center)),
    );
    cap_ui.spacing_mut().item_spacing.x = 2.0;

    if icon_button(
        &mut cap_ui,
        "sb_collapse",
        IconKind::SidebarToggle,
        28.0,
        pal.text_secondary,
        pal.bg_container_high,
        true,
        "Collapse Sidebar (Ctrl+S)",
    )
    .clicked()
    {
        actions.push(UiAction::ToggleSidebar);
    }
    if icon_button(
        &mut cap_ui,
        "sb_more",
        IconKind::Ellipsis,
        28.0,
        pal.text_secondary,
        pal.bg_container_high,
        true,
        "Settings & Browser Menu (Ctrl+,)",
    )
    .clicked()
    {
        actions.push(UiAction::SetOverlay(OverlayKind::Settings(
            cranium_core::SettingsTab::Appearance,
        )));
    }

    let drag_w = (cap_ui.available_width() - 94.0).max(8.0);
    let (sb_drag_r, drag_resp) =
        cap_ui.allocate_exact_size(egui::vec2(drag_w, 28.0), Sense::click_and_drag());
    crate::win32_chrome::register_caption_drag_rect(sb_drag_r, cap_ui.ctx().pixels_per_point());
    if drag_resp.drag_started() {
        actions.push(UiAction::StartWindowDrag);
    } else if drag_resp.double_clicked() {
        actions.push(UiAction::MaximizeToggleWindow);
    }

    let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);
    let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
    let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);

    if icon_button(
        &mut cap_ui,
        "sb_back",
        IconKind::Back,
        28.0,
        pal.text_secondary,
        pal.bg_container_high,
        can_back,
        "Back (Alt+Left)",
    )
    .clicked()
    {
        actions.push(UiAction::GoBack);
    }
    if icon_button(
        &mut cap_ui,
        "sb_fwd",
        IconKind::Forward,
        28.0,
        pal.text_secondary,
        pal.bg_container_high,
        can_fwd,
        "Forward (Alt+Right)",
    )
    .clicked()
    {
        actions.push(UiAction::GoForward);
    }

    // Animated Refresh button (`.animate-spin-once` 360deg rotation)
    let (ref_r, ref_resp) = cap_ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::click());
    if ref_resp.hovered() {
        cap_ui
            .painter()
            .rect_filled(ref_r, CornerRadius::same(7), pal.bg_container_high);
        cap_ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let spinning = !is_loading && now_sec < state.refresh_spin_until;
    let spin_angle = if spinning {
        let p = 1.0 - ((state.refresh_spin_until - now_sec) / 0.42).clamp(0.0, 1.0) as f32;
        let inv = 1.0 - p;
        (1.0 - inv * inv * inv) * std::f32::consts::TAU
    } else {
        0.0
    };
    if spinning {
        cap_ui.ctx().request_repaint();
    }
    draw_icon_rotated(
        cap_ui.painter(),
        ref_r.center(),
        15.0,
        if is_loading {
            IconKind::Stop
        } else {
            IconKind::Reload
        },
        if ref_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
        spin_angle,
    );
    if ref_resp.clicked() {
        if is_loading {
            actions.push(UiAction::StopLoad);
        } else {
            state.refresh_spin_until = now_sec + 0.42;
            actions.push(UiAction::Reload { hard: false });
        }
    }
    ref_resp.on_hover_text(if is_loading { "Stop" } else { "Reload (Ctrl+R)" });

    // 2. Clean Recessed URL Address Bar (`9px` radius, tonal fill, focus border on hover/active, subtle load bar)
    let pill_w = ui.available_width();
    let (raw_pill_rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, 34.0), Sense::hover());
    let pill_rect = snap_rect(ui.ctx(), raw_pill_rect);
    let pill_hovered = pointer.map(|p| pill_rect.contains(p)).unwrap_or(false);
    let border_stroke = if command_bar_open {
        Stroke::new(1.2, pal.focus_ring)
    } else if pill_hovered || !pal.is_dark {
        Stroke::new(1.0, pal.hairline)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(
        pill_rect,
        CornerRadius::same(9),
        if pill_hovered { pal.bg_container_high } else { pal.bg_container },
        border_stroke,
        StrokeKind::Inside,
    );
    if active_tab.map(|t| t.is_loading).unwrap_or(false) {
        let prog = active_tab.map(|t| t.progress.clamp(0.08, 0.96)).unwrap_or(0.35);
        let bar_w = (pill_rect.width() - 16.0).max(8.0) * prog;
        let bar_r = Rect::from_min_size(
            Pos2::new(pill_rect.left() + 8.0, pill_rect.bottom() - 2.0),
            egui::vec2(bar_w, 2.0),
        );
        ui.painter()
            .rect_filled(bar_r, CornerRadius::same(1), pal.accent);
    }
    let mut pill_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(pill_rect.shrink2(egui::vec2(10.0, 4.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    pill_ui.spacing_mut().item_spacing.x = 6.0;
    let is_secure = active_tab.map(|t| t.ssl.secure).unwrap_or(true);
    let lock_r = pill_ui.allocate_exact_size(egui::vec2(16.0, 24.0), Sense::click());
    draw_icon(
        pill_ui.painter(),
        lock_r.0.center(),
        14.0,
        if is_secure {
            IconKind::Lock
        } else {
            IconKind::Warning
        },
        if is_secure {
            pal.text_secondary
        } else {
            Color32::from_rgb(245, 175, 50)
        },
    );
    if lock_r.1.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::SslPopover));
    }
    lock_r.1.on_hover_text("Connection & Site Controls");

    let url_label = active_tab
        .map(|t| hostname_label(&t.url))
        .unwrap_or_else(|| "Search or Enter URL...".to_string());
    let addr_w = (pill_ui.available_width() - 48.0).max(40.0);
    let (addr_r, addr_resp) = pill_ui.allocate_exact_size(egui::vec2(addr_w, 24.0), Sense::click());
    pill_ui.painter().with_clip_rect(addr_r).text(
        Pos2::new(snap_px(pill_ui.ctx(), addr_r.left()), snap_px(pill_ui.ctx(), addr_r.center().y)),
        Align2::LEFT_CENTER,
        url_label,
        font_url(13.5),
        if active_tab.is_some() {
            pal.text_primary
        } else {
            pal.text_tertiary
        },
    );
    if addr_resp.hovered() {
        pill_ui
            .ctx()
            .set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if addr_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
            initial_query: active_tab.map(|t| t.url.clone()).unwrap_or_default(),
        }));
    }
    crate::ui::context_menu::bind_context_menu(
        &addr_resp,
        crate::ui::context_menu::SidebarCtxTarget::AddressBar,
    );

    let copied = now_sec < state.copied_until_sec;
    let (cp_r, cp_resp) = pill_ui.allocate_exact_size(egui::vec2(20.0, 22.0), Sense::click());
    if cp_resp.hovered() {
        pill_ui
            .ctx()
            .set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    draw_icon(
        pill_ui.painter(),
        cp_r.center(),
        14.0,
        if copied {
            IconKind::Check
        } else {
            IconKind::Copy
        },
        if copied {
            Color32::from_rgb(101, 163, 13)
        } else if cp_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
    );
    if cp_resp.clicked() {
        state.copied_until_sec = now_sec + 1.4;
        actions.push(UiAction::CopyCurrentUrl);
    }
    cp_resp.on_hover_text("Copy URL (Ctrl+Shift+C)");

    let (ext_r, ext_resp) = pill_ui.allocate_exact_size(egui::vec2(20.0, 22.0), Sense::click());
    if ext_resp.hovered() {
        pill_ui
            .ctx()
            .set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    draw_icon(
        pill_ui.painter(),
        ext_r.center(),
        14.0,
        IconKind::Puzzle,
        if ext_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
    );
    if ext_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::Extensions));
    }
    ext_resp.on_hover_text("Installed Extensions");

    if is_incognito {
        let badge = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 22.0));
        ui.allocate_space(egui::vec2(ui.available_width(), 22.0));
        ui.painter().rect_filled(
            badge,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(150, 90, 240, 48),
        );
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            "Private Window",
            FontId::proportional(11.5),
            pal.text_primary,
        );
    }

    // 3. Stationary Favorites Grid (stays anchored during Space slide so only Context panel slides)
    if let Some(sp) = active_space {
        let mut fav_tabs: Vec<&Tab> = tabs
            .iter()
            .filter(|t| t.space_id == sp.id && t.section == TabSection::Favorite)
            .collect();
        fav_tabs.sort_by_key(|t| t.order);
        draw_favorites_grid(
            ui,
            pal,
            Some(sp),
            &fav_tabs,
            favicons,
            &mut state.dragging_tab_id,
            actions,
        );
    }

    // 4. Space Pager Area (Slides ONLY the bounded Space / Tabs area, never Favorites or bottom Space Dock)
    let dock_h = 50.0;
    let pager_h = (ui.available_height() - dock_h).max(110.0);
    let pager_rect = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), pager_h));
    ui.allocate_space(egui::vec2(ui.available_width(), pager_h));
    let pager_clip = pager_rect.intersect(area_rect);

    if !spaces.is_empty() {
        let max_idx = spaces.len() - 1;
        let pager = state.space_pager_pos.clamp(0.0, max_idx as f32);
        let left_idx = (pager.floor() as usize).min(max_idx);
        let right_idx = (left_idx + 1).min(max_idx);
        let frac = (pager - left_idx as f32).clamp(0.0, 1.0);
        let tile_gap = 12.0;
        let stride = pager_rect.width() + tile_gap;

        let render_indices: Vec<(usize, f32)> = if frac > 0.002 && right_idx != left_idx {
            vec![
                (left_idx, -(frac * stride).round()),
                (right_idx, ((1.0 - frac) * stride).round()),
            ]
        } else {
            vec![(left_idx, 0.0)]
        };

        for (s_idx, dx) in render_indices {
            let sp = &spaces[s_idx];
            let tile_rect = pager_rect.translate(egui::vec2(dx, 0.0));
            let mut tile_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("space_tile_pane", sp.id.as_str()))
                    .max_rect(tile_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            tile_ui.set_clip_rect(pager_clip);
            let tui = &mut tile_ui;
            tui.spacing_mut().item_spacing = egui::vec2(4.0, 10.0);

            let space_id = sp.id.as_str();
            let mut space_tabs: Vec<&Tab> = tabs.iter().filter(|t| t.space_id == space_id).collect();
            space_tabs.sort_by_key(|t| t.order);

            // 4. Clean Context & Tabs Region (directly on Graphite sidebar surface — zero nested outer card box)
            let ctx_avail_h = (tile_rect.bottom() - tui.cursor().min.y).max(76.0);
            let (ctx_box_r, _) = tui.allocate_exact_size(
                egui::vec2(tui.available_width(), ctx_avail_h),
                Sense::hover(),
            );

            let mut cui = tui.new_child(
                egui::UiBuilder::new()
                    .max_rect(ctx_box_r)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            cui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);

            // Active Space Header (`[Icon  Space Name  ▾  ···]` — click name to collapse Pinned tabs)
            draw_active_space_header(&mut cui, pal, sp, actions);

            let pinned: Vec<&Tab> = space_tabs
                .iter()
                .copied()
                .filter(|t| t.section == TabSection::Pinned)
                .collect();
            let mut space_folders: Vec<&Folder> = folders
                .iter()
                .filter(|f| f.space_id == space_id)
                .collect();
            space_folders.sort_by_key(|f| f.order);

            let list_avail_h = (ctx_box_r.bottom() - 8.0 - cui.cursor().min.y).max(40.0);
            egui::ScrollArea::vertical()
                .id_salt(("space_tile_scroll", sp.id.as_str()))
                .max_height(list_avail_h)
                .show(&mut cui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;

                    let split_ids = &sp.split_tab_ids;
                    let active_tid = sp.active_tab_id.as_deref();
                    let mut rendered_split = false;

                    let is_tab_in_split =
                        |tid: &str| split_ids.len() >= 2 && split_ids.iter().any(|x| x == tid);

                    // 1. Pinned Tabs & Folders (ABOVE `+ New Tab` & `New Folder`)
                    let pin_open_t = ui.ctx().animate_bool_responsive(
                        Id::unique(("space_pinned_anim", sp.id.as_str())),
                        !sp.pinned_collapsed,
                    );
                    if pin_open_t > 0.02 {
                        ui.scope(|ui| {
                            ui.multiply_opacity(pin_open_t.clamp(0.05, 1.0));
                            for tab in pinned.iter().copied().filter(|t| t.folder_id.is_none()) {
                                if is_tab_in_split(&tab.id) {
                                    if !rendered_split {
                                        let s_tabs: Vec<&Tab> = split_ids
                                            .iter()
                                            .filter_map(|sid| tabs.iter().find(|t| &t.id == sid))
                                            .collect();
                                        draw_split_row(ui, pal, &s_tabs, active_tid, favicons, actions);
                                        rendered_split = true;
                                    }
                                    continue;
                                }
                                let is_act = active_tid == Some(tab.id.as_str());
                                draw_tab_row(
                                    ui,
                                    pal,
                                    tab,
                                    is_act,
                                    0,
                                    spaces,
                                    folders,
                                    favicons,
                                    &mut state.dragging_tab_id,
                                    actions,
                                );
                            }

                            for folder in &space_folders {
                                draw_folder_row(
                                    ui,
                                    pal,
                                    folder,
                                    &mut state.renaming_folder_id,
                                    &mut state.rename_folder_buf,
                                    &mut state.dragging_tab_id,
                                    actions,
                                );
                                let folder_tabs: Vec<&Tab> = pinned
                                    .iter()
                                    .copied()
                                    .filter(|t| t.folder_id.as_deref() == Some(folder.id.as_str()))
                                    .collect();
                                let open_t = ui.ctx().animate_bool_responsive(
                                    Id::unique(("folder_anim", folder.id.as_str())),
                                    !folder.is_collapsed,
                                );
                                if open_t > 0.01 && !folder_tabs.is_empty() {
                                    let full_h = folder_tabs.len() as f32 * 35.0;
                                    let rail_x = ui.cursor().min.x + 14.0;
                                    let rail_top = ui.cursor().min.y;
                                    if open_t >= 0.995 {
                                        for tab in folder_tabs {
                                            let is_act = active_tid == Some(tab.id.as_str());
                                            draw_tab_row(
                                                ui,
                                                pal,
                                                tab,
                                                is_act,
                                                1,
                                                spaces,
                                                folders,
                                                favicons,
                                                &mut state.dragging_tab_id,
                                                actions,
                                            );
                                        }
                                        let rail_bot = ui.cursor().min.y - 4.0;
                                        if rail_bot > rail_top {
                                            ui.painter().line_segment(
                                                [Pos2::new(rail_x, rail_top), Pos2::new(rail_x, rail_bot)],
                                                Stroke::new(1.0, pal.border_variant),
                                            );
                                        }
                                    } else {
                                        let shown_h = (full_h * open_t).max(1.0);
                                        let (anim_r, _) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), shown_h),
                                            Sense::hover(),
                                        );
                                        let shifted_r =
                                            anim_r.translate(egui::vec2(0.0, -(1.0 - open_t) * 6.0));
                                        let mut child_ui = ui.new_child(
                                            egui::UiBuilder::new()
                                                .max_rect(Rect::from_min_size(
                                                    shifted_r.min,
                                                    egui::vec2(ui.available_width(), full_h),
                                                ))
                                                .layout(Layout::top_down(Align::LEFT)),
                                        );
                                        child_ui.set_clip_rect(anim_r.intersect(ui.clip_rect()));
                                        child_ui.multiply_opacity(open_t);
                                        child_ui.spacing_mut().item_spacing.y = 3.0;
                                        for tab in folder_tabs {
                                            let is_act = active_tid == Some(tab.id.as_str());
                                            draw_tab_row(
                                                &mut child_ui,
                                                pal,
                                                tab,
                                                is_act,
                                                1,
                                                spaces,
                                                folders,
                                                favicons,
                                                &mut state.dragging_tab_id,
                                                actions,
                                            );
                                        }
                                        ui.painter().line_segment(
                                            [
                                                Pos2::new(rail_x, anim_r.top()),
                                                Pos2::new(rail_x, anim_r.bottom()),
                                            ],
                                            Stroke::new(
                                                1.0,
                                                pal.border_variant.gamma_multiply(open_t),
                                            ),
                                        );
                                    }
                                }
                            }
                        });
                    }

                    // Pinned Section Drop Zone: ONLY show when dragging a tab that is NOT already pinned here!
                    if sp.id == active_space_id {
                        if let Some(src) = state.dragging_tab_id.clone() {
                            let already_pinned_here = tabs.iter().any(|t| {
                                t.id == src
                                    && t.space_id == sp.id
                                    && t.section == TabSection::Pinned
                                    && t.folder_id.is_none()
                            });
                            if !already_pinned_here {
                                let (pin_drop_r, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 34.0),
                                    Sense::hover(),
                                );
                                let pin_hov = pointer
                                    .map(|p| pin_drop_r.contains(p))
                                    .unwrap_or(false);
                                ui.painter().rect(
                                    pin_drop_r,
                                    CornerRadius::same(8),
                                    if pin_hov {
                                        pal.accent.gamma_multiply(0.18)
                                    } else {
                                        pal.bg_container
                                    },
                                    Stroke::new(
                                        if pin_hov { 1.5 } else { 1.0 },
                                        if pin_hov { pal.accent } else { pal.border_variant },
                                    ),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    pin_drop_r.center(),
                                    Align2::CENTER_CENTER,
                                    format!("Pin to {}", sp.name),
                                    font_medium(12.0),
                                    if pin_hov { pal.text_primary } else { pal.text_secondary },
                                );
                                if pin_hov && ui.input(|i| i.pointer.any_released()) {
                                    actions.push(UiAction::MoveTabDrop {
                                        tab_id: src,
                                        section: TabSection::Pinned,
                                        folder_id: None,
                                        before_tab_id: None,
                                    });
                                    state.dragging_tab_id = None;
                                }
                            }
                        }
                    }

                    // 2. Divider (`Clear` Today tabs) separating Pinned section from Today section
                    let today: Vec<&Tab> = space_tabs
                        .iter()
                        .copied()
                        .filter(|t| t.section == TabSection::Today)
                        .collect();
                    draw_divider_row(ui, pal, !today.is_empty(), sidebar_hovered, actions);

                    // 3. New Tab + New Folder row (below Pinned & divider, directly above Today tabs)
                    let act_w = ui.available_width();
                    let (act_r, _) = ui.allocate_exact_size(egui::vec2(act_w, 32.0), Sense::hover());
                    let new_tab_r = Rect::from_min_max(
                        act_r.left_top(),
                        Pos2::new(act_r.right() - 36.0, act_r.bottom()),
                    );
                    let nt_resp = ui.interact(
                        new_tab_r,
                        ui.scope_id().with(("cranium_new_tab", sp.id.as_str())),
                        Sense::click(),
                    );
                    if nt_resp.hovered() {
                        ui.painter()
                            .rect_filled(new_tab_r, CornerRadius::same(8), pal.bg_container_high);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    draw_icon(
                        ui.painter(),
                        Pos2::new(new_tab_r.left() + 14.0, new_tab_r.center().y),
                        14.5,
                        IconKind::Plus,
                        if nt_resp.hovered() {
                            pal.text_primary
                        } else {
                            pal.text_secondary
                        },
                    );
                    ui.painter().text(
                        Pos2::new(new_tab_r.left() + 28.0, new_tab_r.center().y),
                        Align2::LEFT_CENTER,
                        "New Tab",
                        font_medium(13.0),
                        if nt_resp.hovered() {
                            pal.text_primary
                        } else {
                            pal.text_secondary
                        },
                    );
                    if nt_resp.clicked() {
                        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                            initial_query: String::new(),
                        }));
                    }

                    let nf_btn_r = Rect::from_center_size(
                        Pos2::new(act_r.right() - 16.0, act_r.center().y),
                        egui::vec2(32.0, 32.0),
                    );
                    let nf_btn_resp = ui.interact(
                        nf_btn_r,
                        ui.scope_id().with(("cranium_nf_btn", sp.id.as_str())),
                        Sense::click(),
                    );
                    if nf_btn_resp.hovered() || state.creating_folder {
                        ui.painter().rect_filled(
                            nf_btn_r,
                            CornerRadius::same(8),
                            pal.bg_container_high,
                        );
                    }
                    if nf_btn_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    draw_icon(
                        ui.painter(),
                        nf_btn_r.center(),
                        15.0,
                        IconKind::FolderPlus,
                        if state.creating_folder || nf_btn_resp.hovered() {
                            pal.text_primary
                        } else {
                            pal.text_secondary
                        },
                    );
                    if nf_btn_resp.clicked() {
                        state.creating_folder = !state.creating_folder;
                    }
                    nf_btn_resp.on_hover_text("New Folder");

                    // Inline Folder Creator
                    if sp.id == active_space_id && state.creating_folder {
                        let anim_t = ui.ctx().animate_bool_with_time(
                            Id::unique(("new_folder_open", sp.id.as_str())),
                            true,
                            0.14,
                        );
                        let row_h = (32.0 * anim_t).max(20.0);
                        let (nf_r, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), row_h),
                            Sense::hover(),
                        );
                        ui.painter().rect(
                            nf_r,
                            CornerRadius::same(8),
                            pal.bg_container_high,
                            Stroke::new(1.0, pal.border_variant),
                            StrokeKind::Inside,
                        );
                        crate::ui::icons::draw_animated_folder(
                            ui.painter(),
                            Pos2::new(nf_r.left() + 14.0, nf_r.center().y),
                            14.5,
                            Color32::from_rgb(0xEA, 0xB3, 0x08),
                            Color32::from_rgba_unmultiplied(0xEA, 0xB3, 0x08, 70),
                            Color32::from_rgba_unmultiplied(0xEA, 0xB3, 0x08, 40),
                            0.55 * anim_t,
                        );
                        let add_r = Rect::from_center_size(
                            Pos2::new(nf_r.right() - 14.0, nf_r.center().y),
                            egui::vec2(22.0, 22.0),
                        );
                        let add_resp = ui.interact(
                            add_r,
                            Id::unique(("new_folder_add_btn", sp.id.as_str())),
                            Sense::click(),
                        );
                        let can_add = !state.new_folder_name.trim().is_empty();
                        if add_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        draw_icon(
                            ui.painter(),
                            add_r.center(),
                            14.0,
                            IconKind::Check,
                            if can_add { pal.accent } else { pal.text_tertiary },
                        );
                        let edit_r = Rect::from_min_max(
                            Pos2::new(nf_r.left() + 26.0, nf_r.top() + 3.0),
                            Pos2::new(add_r.left() - 4.0, nf_r.bottom() - 3.0),
                        );
                        let mut edit_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(edit_r)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        let te = edit_ui.add(
                            egui::TextEdit::singleline(&mut state.new_folder_name)
                                .id(Id::unique("new_folder_input"))
                                .frame(egui::Frame::NONE)
                                .font(font_medium(12.0))
                                .text_color(pal.text_primary)
                                .desired_width(edit_r.width().max(40.0))
                                .hint_text(
                                    egui::RichText::new("Folder name...")
                                        .font(font_medium(12.0))
                                        .color(pal.text_tertiary),
                                ),
                        );
                        te.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            state.new_folder_name.clear();
                            state.creating_folder = false;
                        } else if (add_resp.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            && can_add
                        {
                            actions.push(UiAction::CreateFolder(
                                state.new_folder_name.trim().to_string(),
                            ));
                            state.new_folder_name.clear();
                            state.creating_folder = false;
                        }
                    }

                    // 4. Today Tabs
                    let today_start_y = ui.cursor().min.y;
                    for tab in &today {
                        if is_tab_in_split(&tab.id) {
                            if !rendered_split {
                                let s_tabs: Vec<&Tab> = split_ids
                                    .iter()
                                    .filter_map(|sid| tabs.iter().find(|t| &t.id == sid))
                                    .collect();
                                draw_split_row(ui, pal, &s_tabs, active_tid, favicons, actions);
                                rendered_split = true;
                            }
                            continue;
                        }
                        let is_act = active_tid == Some(tab.id.as_str());
                        draw_tab_row(
                            ui,
                            pal,
                            tab,
                            is_act,
                            0,
                            spaces,
                            folders,
                            favicons,
                            &mut state.dragging_tab_id,
                            actions,
                        );
                    }

                    if sp.id == active_space_id {
                        if let Some(src) = state.dragging_tab_id.as_ref() {
                            let rem_h = (ctx_box_r.bottom() - today_start_y).max(40.0);
                            let today_drop_r = Rect::from_min_size(
                                Pos2::new(ui.cursor().min.x, ui.cursor().min.y),
                                egui::vec2(ui.available_width(), rem_h),
                            );
                            if pointer.map(|p| today_drop_r.contains(p)).unwrap_or(false)
                                && ui.input(|i| i.pointer.any_released())
                            {
                                actions.push(UiAction::MoveTabDrop {
                                    tab_id: src.clone(),
                                    section: TabSection::Today,
                                    folder_id: None,
                                    before_tab_id: None,
                                });
                                state.dragging_tab_id = None;
                            }
                        }
                    }
                });
        }
    }

    // Floating Drag Ghost Pill following cursor while dragging a tab
    if let Some(drag_id) = state.dragging_tab_id.clone() {
        let any_down = ui.input(|i| i.pointer.any_down());
        if let Some(pos) = pointer {
            if let Some(dtab) = tabs.iter().find(|t| t.id == drag_id) {
                let ghost_layer = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    Id::unique("sidebar_drag_ghost"),
                ));
                let ghost_r =
                    Rect::from_min_size(pos + egui::vec2(12.0, 10.0), egui::vec2(180.0, 32.0));
                ghost_layer.rect(
                    ghost_r,
                    CornerRadius::same(10),
                    pal.bg_container_high,
                    Stroke::new(1.2, pal.accent),
                    StrokeKind::Inside,
                );
                let g_tex = favicons.texture_for_url_at(ui.ctx(), &dtab.url, 15.0);
                draw_favicon_or_fallback(
                    &ghost_layer,
                    Pos2::new(ghost_r.left() + 16.0, ghost_r.center().y),
                    15.0,
                    g_tex.as_ref(),
                    pal.text_primary,
                );
                let g_clip = Rect::from_min_max(
                    Pos2::new(ghost_r.left() + 30.0, ghost_r.top()),
                    Pos2::new(ghost_r.right() - 8.0, ghost_r.bottom()),
                );
                ghost_layer.with_clip_rect(g_clip).text(
                    Pos2::new(g_clip.left(), ghost_r.center().y),
                    Align2::LEFT_CENTER,
                    if dtab.title.is_empty() {
                        &dtab.url
                    } else {
                        &dtab.title
                    },
                    font_medium(12.5),
                    pal.text_primary,
                );
            }
        }
        if !any_down {
            state.dragging_tab_id = None;
        }
    }

    // 5. Bottom Space Dock (`[Downloads]  [Space Icons...]  [+]`)
    let dock_area = Rect::from_min_max(
        Pos2::new(drawer_rect.left() + 12.0, area_rect.bottom() - 52.0),
        Pos2::new(drawer_rect.right() - 12.0, area_rect.bottom() - 6.0),
    );
    let mut dock_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(dock_area)
            .layout(Layout::left_to_right(Align::Center)),
    );
    dock_ui.set_clip_rect(area_rect);
    let active_dls: Vec<&DownloadItem> = downloads
        .iter()
        .filter(|d| d.state == DownloadState::Progressing)
        .collect();
    let dl_progress = if active_dls.is_empty() {
        None
    } else {
        let mut got = 0.0_f64;
        let mut tot = 0.0_f64;
        for d in &active_dls {
            got += d.received_bytes.max(0) as f64;
            tot += d.total_bytes.max(1) as f64;
        }
        Some((got / tot.max(1.0)) as f32)
    };
    let dl_complete_pulse =
        ((1.4 - (now_sec - state.last_download_complete_sec)) / 1.4).clamp(0.0, 1.0) as f32;
    draw_space_dock(
        &mut dock_ui,
        pal,
        spaces,
        active_space_id,
        !downloads.is_empty(),
        dl_progress,
        dl_complete_pulse,
        now_sec,
        actions,
    );

    // 6. Draggable Sidebar Resize Edge (8px interior zone + outer_ui priority so Chromium HWND never steals hover/drag)
    let edge_x = if side == SidebarSide::Left {
        area_rect.right() - 8.0
    } else {
        area_rect.left()
    };
    let edge_rect = Rect::from_min_size(
        Pos2::new(edge_x, area_rect.top()),
        egui::vec2(8.0, area_rect.height()),
    );
    let edge_resp = outer_ui.interact(
        edge_rect,
        outer_ui.scope_id().with(IdSalt::new("sidebar_resize_edge")),
        Sense::click_and_drag(),
    );
    let edge_active = edge_resp.hovered() || edge_resp.dragged() || state.resizing_edge;
    if edge_active {
        outer_ui
            .ctx()
            .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let seam_x = if side == SidebarSide::Left {
            area_rect.right() - 1.0
        } else {
            area_rect.left() + 1.0
        };
        outer_ui.painter().line_segment(
            [
                Pos2::new(seam_x, area_rect.top()),
                Pos2::new(seam_x, area_rect.bottom()),
            ],
            Stroke::new(2.0, pal.accent),
        );
    }
    if edge_resp.drag_started() {
        state.resizing_edge = true;
    }
    let pointer_down = outer_ui.input(|i| i.pointer.any_down());
    if (edge_resp.dragged() || state.resizing_edge) && pointer_down {
        state.resizing_edge = true;
        if let Some(pos) = outer_ui.ctx().pointer_latest_pos() {
            let new_w = if side == SidebarSide::Left {
                pos.x
            } else {
                outer_ui.ctx().viewport_rect().width() - pos.x
            };
            actions.push(UiAction::SetSidebarWidth(clamp_sidebar_width(new_w)));
        }
    } else if !pointer_down || edge_resp.drag_stopped() {
        state.resizing_edge = false;
    }

    // 7. Clamped Sidebar Context Menu
    crate::ui::context_menu::draw_sidebar_context_menu(
        ui.ctx(),
        pal,
        area_rect,
        spaces,
        active_space_id,
        folders,
        tabs,
        state,
        actions,
    );
}
