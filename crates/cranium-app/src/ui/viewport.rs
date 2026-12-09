use cranium_core::{
    clamp_split_ratio, AddressBarPlacement, BookmarkEntry, OverlayKind, Space, SplitOrientation,
    Tab, ViewportLayoutResult, SPLIT_PANE_TOOLBAR_HEIGHT,
};
use eframe::wgpu;
use egui::{
    Align2, Color32, CornerRadius, FontId, IdSalt, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
};

use crate::ui::actions::UiAction;
use crate::ui::controls::draw_key_chip;
use crate::ui::pane_toolbar::{draw_split_pane_header, draw_window_pane_toolbar};
use crate::ui::theme::{draw_space_gradient_backdrop, CraniumPalette};

pub fn to_egui_rect(r: cranium_core::Rect) -> Rect {
    Rect::from_min_size(Pos2::new(r.x, r.y), egui::vec2(r.width, r.height))
}

#[allow(clippy::too_many_arguments)]
pub fn draw_viewport_stage(
    ui: &mut Ui,
    pal: &CraniumPalette,
    layout: &ViewportLayoutResult,
    translucent_sidebar: bool,
    address_placement: AddressBarPlacement,
    sidebar_collapsed: bool,
    rounded_web_frame: bool,
    hide_web_holes: bool,
    active_space: Option<&Space>,
    active_tab: Option<&Tab>,
    visible_pane_tabs: &[&Tab],
    error_tab_ids: &[String],
    bookmarks: &[BookmarkEntry],
    is_maximized: bool,
    is_fullscreen: bool,
    is_focused: bool,
    time_sec: f64,
    wgpu_format: Option<wgpu::TextureFormat>,
    actions: &mut Vec<UiAction>,
) {
    let in_split = visible_pane_tabs.len() >= 2;
    let split_bar_h = if in_split { SPLIT_PANE_TOOLBAR_HEIGHT } else { 0.0 };
    let pane_cr_u8 = if rounded_web_frame {
        cranium_core::PANE_RADIUS as u8
    } else {
        0
    };
    let pane_cr = CornerRadius::same(pane_cr_u8);

    // Collect live CEF web viewport holes excluding rounded corner triangles so corners paint solid `bg_shell`
    let mut holes = Vec::new();
    if !hide_web_holes {
        for (idx, r) in layout.pane_rects.iter().enumerate() {
            let is_blank = visible_pane_tabs
                .get(idx)
                .map(|t| cranium_core::is_internal_page_url(&t.url) || error_tab_ids.contains(&t.id))
                .unwrap_or(true);
            if !is_blank {
                let card = to_egui_rect(*r);
                let web_r = Rect::from_min_max(
                    Pos2::new(card.left(), (card.top() + split_bar_h).min(card.bottom())),
                    card.right_bottom(),
                );
                if web_r.width() > 2.0 && web_r.height() > 2.0 {
                    if pane_cr_u8 > 0 {
                        // Keep the transparent hole tucked slightly inside the CEF rounded corner
                        // so solid `bg_shell` backs the entire corner curve with zero 1-4px transparent corner squares.
                        let rad = (pane_cr_u8 as f32 + 2.5)
                            .min(web_r.width() * 0.4)
                            .min(web_r.height() * 0.4);
                        holes.push(Rect::from_min_max(
                            Pos2::new(web_r.left() + rad, web_r.top()),
                            Pos2::new(web_r.right() - rad, web_r.bottom()),
                        ));
                        holes.push(Rect::from_min_max(
                            Pos2::new(web_r.left(), web_r.top() + rad),
                            Pos2::new(web_r.right(), web_r.bottom() - rad),
                        ));
                    } else {
                        holes.push(web_r);
                    }
                }
            }
        }
    }

    // Full-window Space Gradient backdrop around live CEF panes
    let full = ui.ctx().viewport_rect();
    draw_space_gradient_backdrop(ui.painter(), full, &holes, pal, translucent_sidebar);

    // Top-right / Full Pane Toolbar strip (only when Sidebar is visible; TopTabBar draws its own)
    if layout.caption_strip_rect.height > 2.0 && layout.caption_strip_rect.width > 20.0 {
        let cap_rect = to_egui_rect(layout.caption_strip_rect);
        draw_window_pane_toolbar(
            ui,
            pal,
            cap_rect,
            address_placement,
            sidebar_collapsed,
            in_split,
            active_space,
            active_tab,
            bookmarks,
            is_maximized,
            is_focused,
            time_sec,
            actions,
        );
    }

    let active_tid = active_space.and_then(|s| s.active_tab_id.as_deref());

    // Elevated Pane Cards + Per-Pane Split Toolbars + Empty Pane Cards
    for (idx, r) in layout.pane_rects.iter().enumerate() {
        let card = to_egui_rect(*r);
        let tab_opt = visible_pane_tabs.get(idx).copied();
        let is_pane_focused = tab_opt
            .map(|t| active_tid == Some(t.id.as_str()))
            .unwrap_or(false);

        let is_blank_tab = tab_opt
            .map(|t| t.url.is_empty() || t.url == "about:blank")
            .unwrap_or(true);

        if pane_cr_u8 > 0 {
            // Subtle outer-only contact & ambient perimeter rim (never fills card interior over CEF hole)
            let outer_a1 = if pal.is_dark { 38 } else { 14 };
            let outer_a2 = if pal.is_dark { 18 } else { 7 };
            ui.painter().rect_stroke(
                card,
                pane_cr,
                Stroke::new(4.0, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a2)),
                StrokeKind::Outside,
            );
            ui.painter().rect_stroke(
                card,
                pane_cr,
                Stroke::new(2.0, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a1)),
                StrokeKind::Outside,
            );
        }

        if is_blank_tab {
            let empty_fill = if pal.is_dark {
                Color32::from_rgb(0x13, 0x13, 0x16) // Cranium dark-surface
            } else {
                Color32::WHITE // Cranium light-surface-container-lowest
            };
            ui.painter().rect_filled(card, pane_cr, empty_fill);
        }

        if in_split {
            if let Some(tab) = tab_opt {
                let header_r = Rect::from_min_size(
                    card.left_top(),
                    egui::vec2(card.width(), SPLIT_PANE_TOOLBAR_HEIGHT.min(card.height())),
                );
                let ori = active_space
                    .map(|s| s.split_orientation)
                    .unwrap_or(SplitOrientation::Horizontal);
                draw_split_pane_header(ui, pal, header_r, tab, is_pane_focused, ori, actions);

                if is_blank_tab {
                    let body = Rect::from_min_max(
                        Pos2::new(card.left(), header_r.bottom()),
                        card.right_bottom(),
                    );
                    let resp = ui.interact(
                        body,
                        ui.scope_id().with(("empty_split_body", &tab.id)),
                        Sense::click(),
                    );
                    ui.painter().text(
                        Pos2::new(body.center().x, body.center().y - 8.0),
                        Align2::CENTER_CENTER,
                        "New split pane",
                        FontId::proportional(14.0),
                        pal.text_primary,
                    );
                    ui.painter().text(
                        Pos2::new(body.center().x, body.center().y + 14.0),
                        Align2::CENTER_CENTER,
                        "Search or enter URL",
                        FontId::proportional(12.5),
                        pal.text_tertiary,
                    );
                    if resp.clicked() {
                        actions.push(UiAction::ActivateTab(tab.id.clone()));
                        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                            initial_query: String::new(),
                        }));
                    }
                }
            }
        }

        // Crisp antialiased outer hairline around rounded web frame, or quiet top seam when flush
        if in_split {
            let border_stroke = if is_pane_focused {
                Stroke::new(2.0, pal.accent)
            } else {
                Stroke::new(1.0, pal.border_variant)
            };
            ui.painter().rect_stroke(
                card,
                pane_cr,
                border_stroke,
                StrokeKind::Outside,
            );
        } else if pane_cr_u8 > 0 {
            ui.painter().rect_stroke(
                card,
                pane_cr,
                Stroke::new(1.0, pal.border_variant),
                StrokeKind::Outside,
            );
        } else if layout.caption_strip_rect.height > 2.0 || layout.top_bar_rect.height > 2.0 {
            ui.painter().line_segment(
                [card.left_top(), card.right_top()],
                Stroke::new(1.0, pal.border_variant),
            );
        }
    }

    // Draggable Split View Divider (`SplitDraggerHandleView`)
    if let Some(div) = layout.divider_rect {
        let div_rect = to_egui_rect(div);
        let resp = ui.interact(
            div_rect,
            ui.scope_id().with(IdSalt::new("split_divider")),
            Sense::drag(),
        );
        let is_vert = active_space
            .map(|s| s.split_orientation == SplitOrientation::Vertical)
            .unwrap_or(false);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if is_vert {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        }
        if resp.dragged() {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                let st = layout.stage_rect;
                let ratio = if is_vert && st.height > 0.0 {
                    (pos.y - st.y) / st.height
                } else if st.width > 0.0 {
                    (pos.x - st.x) / st.width
                } else {
                    0.5
                };
                actions.push(UiAction::SetSplitRatio(clamp_split_ratio(ratio)));
            }
        }
        let pill_rect = if is_vert {
            Rect::from_center_size(div_rect.center(), egui::vec2(44.0, 3.5))
        } else {
            Rect::from_center_size(div_rect.center(), egui::vec2(3.5, 44.0))
        };
        let pill_col = if resp.hovered() || resp.dragged() {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 95)
        };
        ui.painter()
            .rect_filled(pill_rect, CornerRadius::same(2), pill_col);
    }

    // Quiet Blank Stage with native GPU `rare-ui/fluid-orb` (zero slop box/card chrome)
    if layout.pane_rects.is_empty()
        && layout.stage_rect.width > 60.0
        && layout.stage_rect.height > 60.0
    {
        let card = to_egui_rect(layout.stage_rect);
        let fill = if pal.is_dark {
            Color32::from_rgb(0x13, 0x13, 0x16)
        } else {
            Color32::WHITE
        };
        if pane_cr_u8 > 0 {
            let outer_a = if pal.is_dark { 32 } else { 12 };
            ui.painter().rect_stroke(
                card,
                pane_cr,
                Stroke::new(3.0, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a)),
                StrokeKind::Outside,
            );
        }
        ui.painter().rect(
            card,
            pane_cr,
            fill,
            Stroke::new(1.0, pal.border_variant),
            StrokeKind::Inside,
        );

        let center = card.center();
        let title = active_space.map(|s| s.name.as_str()).unwrap_or("New Tab");
        ui.painter().text(
            Pos2::new(center.x, center.y - 16.0),
            Align2::CENTER_CENTER,
            title,
            crate::ui::theme::font_display(20.0),
            pal.text_primary,
        );

        let trigger_r =
            Rect::from_center_size(Pos2::new(center.x, center.y + 24.0), egui::vec2(228.0, 34.0));
        let _ = wgpu_format;
        let trigger_resp = ui.interact(
            trigger_r,
            ui.scope_id().with(IdSalt::new("empty_open_cmd")),
            Sense::click(),
        );
        ui.painter().rect(
            trigger_r,
            CornerRadius::same(8),
            if trigger_resp.hovered() {
                pal.hover_bg
            } else {
                pal.pill_fill
            },
            Stroke::new(1.0, pal.hairline),
            StrokeKind::Inside,
        );
        if trigger_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().text(
            Pos2::new(trigger_r.center().x - 32.0, trigger_r.center().y),
            Align2::CENTER_CENTER,
            "Open Command Bar",
            FontId::proportional(13.0),
            pal.text_secondary,
        );
        draw_key_chip(
            ui.painter(),
            Pos2::new(trigger_r.center().x + 48.0, trigger_r.center().y),
            "Ctrl + T",
            pal,
        );
        if trigger_resp.clicked() {
            actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                initial_query: String::new(),
            }));
        }
    }

    // Quiet top-edge hover reveal controls in collapsed/chrome-free Fullscreen so navigation is never trapped
    if is_fullscreen && layout.top_bar_rect.height <= 1.0 && layout.sidebar_rect.width <= 2.0 {
        let ptr = ui.ctx().pointer_latest_pos();
        let pill_rect = Rect::from_center_size(
            Pos2::new(full.center().x, 22.0),
            egui::vec2(216.0, 32.0),
        );
        let revealed = ptr
            .map(|p| p.y <= 8.0 || pill_rect.expand(14.0).contains(p))
            .unwrap_or(false);
        if revealed {
            let area = egui::Area::new(egui::Id::unique("fullscreen_top_pill"))
                .fixed_pos(pill_rect.left_top())
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(pal.bg_sidebar)
                        .corner_radius(CornerRadius::same(8))
                        .stroke(Stroke::new(1.0, pal.border_variant))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.horizontal(|ui| {
                                if crate::ui::icons::icon_button(
                                    ui,
                                    "fs_sb",
                                    crate::ui::icons::IconKind::SidebarToggle,
                                    26.0,
                                    pal.text_secondary,
                                    pal.hover_bg,
                                    true,
                                    "Show Sidebar (Ctrl+S)",
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::ToggleSidebar);
                                }
                                if crate::ui::icons::icon_button(
                                    ui,
                                    "fs_new",
                                    crate::ui::icons::IconKind::Plus,
                                    26.0,
                                    pal.text_secondary,
                                    pal.hover_bg,
                                    true,
                                    "New Tab (Ctrl+T)",
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                                        initial_query: String::new(),
                                    }));
                                }
                                if crate::ui::icons::icon_button(
                                    ui,
                                    "fs_set",
                                    crate::ui::icons::IconKind::Settings,
                                    26.0,
                                    pal.text_secondary,
                                    pal.hover_bg,
                                    true,
                                    "Settings (Ctrl+,)",
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::SetOverlay(OverlayKind::Settings(
                                        cranium_core::SettingsTab::Appearance,
                                    )));
                                }
                                if crate::ui::icons::icon_button(
                                    ui,
                                    "fs_exit",
                                    crate::ui::icons::IconKind::Close,
                                    26.0,
                                    pal.text_secondary,
                                    pal.hover_bg,
                                    true,
                                    "Exit Fullscreen (F11)",
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::ToggleFullscreenWindow);
                                }
                            });
                        });
                });
            crate::ui::record_overlay_cutout(ui.ctx(), area.response.rect, 8.0);
        }
    }
}
