use cranium_core::{Folder, OverlayKind, Space, Tab, TabSection};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
};

use crate::favicons::FaviconCache;
use crate::ui::actions::UiAction;
use crate::ui::icons::{
    draw_favicon_or_fallback, draw_icon, IconKind,
};
use crate::ui::theme::{lerp_color, CraniumPalette};

pub const ROW_HEIGHT: f32 = 32.0;
pub const ROW_CORNER: u8 = 8;

pub fn draw_tab_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    tab: &Tab,
    is_active: bool,
    depth: usize,
    _spaces: &[Space],
    _folders: &[Folder],
    favicons: &mut FaviconCache,
    dragging_tab_id: &mut Option<String>,
    actions: &mut Vec<UiAction>,
) {
    let w = ui.available_width();
    let indent = (depth as f32) * 16.0;
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(w, ROW_HEIGHT), Sense::hover());
    let content_rect = Rect::from_min_max(
        Pos2::new(row_rect.left() + indent, row_rect.top()),
        row_rect.right_bottom(),
    );

    let row_resp = ui.interact(
        content_rect,
        ui.scope_id().with(("tab_row", &tab.id)),
        Sense::click_and_drag(),
    );
    let pointer_pos = ui.ctx().pointer_latest_pos();
    let hovered = row_resp.hovered()
        || pointer_pos.map(|p| content_rect.contains(p)).unwrap_or(false);

    if is_active {
        ui.painter().rect(
            content_rect,
            CornerRadius::same(ROW_CORNER),
            pal.bg_container_high,
            Stroke::new(1.0, pal.hairline),
            StrokeKind::Inside,
        );
        if pal.is_dark {
            ui.painter().line_segment(
                [
                    Pos2::new(content_rect.left() + 8.0, content_rect.top() + 1.0),
                    Pos2::new(content_rect.right() - 8.0, content_rect.top() + 1.0),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
            );
        }
    } else if hovered {
        ui.painter()
            .rect_filled(content_rect, CornerRadius::same(ROW_CORNER), pal.hover_bg);
    }

    // Cross-section & Intra-section Drag & Drop
    if row_resp.drag_started() {
        *dragging_tab_id = Some(tab.id.clone());
    }
    if let Some(src) = dragging_tab_id.as_ref() {
        if src != &tab.id && hovered {
            let side_w = (content_rect.width() * 0.34).max(58.0).min(content_rect.width() * 0.42);
            let split_side = pointer_pos.and_then(|p| {
                if p.x <= content_rect.left() + side_w {
                    Some(true) // Drop into LEFT split pane
                } else if p.x >= content_rect.right() - side_w {
                    Some(false) // Drop into RIGHT split pane
                } else {
                    None
                }
            });

            if let Some(drop_left) = split_side {
                let half_gap = 2.0;
                let left_r = Rect::from_min_max(
                    content_rect.left_top(),
                    Pos2::new(content_rect.center().x - half_gap, content_rect.bottom()),
                );
                let right_r = Rect::from_min_max(
                    Pos2::new(content_rect.center().x + half_gap, content_rect.top()),
                    content_rect.right_bottom(),
                );
                let (active_r, idle_r, label) = if drop_left {
                    (left_r, right_r, "Split Left")
                } else {
                    (right_r, left_r, "Split Right")
                };
                ui.painter().rect(
                    idle_r,
                    CornerRadius::same(ROW_CORNER - 2),
                    pal.hover_bg,
                    Stroke::new(1.0, pal.hairline),
                    StrokeKind::Inside,
                );
                ui.painter().rect(
                    active_r,
                    CornerRadius::same(ROW_CORNER - 2),
                    Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 44),
                    Stroke::new(1.5, pal.accent),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    active_r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(11.0),
                    pal.text_primary,
                );

                if ui.input(|i| i.pointer.any_released()) {
                    let (left_tab_id, right_tab_id) = if drop_left {
                        (src.clone(), tab.id.clone())
                    } else {
                        (tab.id.clone(), src.clone())
                    };
                    actions.push(UiAction::SplitPair {
                        left_tab_id,
                        right_tab_id,
                    });
                    *dragging_tab_id = None;
                }
            } else {
                let insert_after = pointer_pos
                    .map(|p| p.y > content_rect.center().y)
                    .unwrap_or(false);
                let line_y = if insert_after {
                    content_rect.bottom() - 1.0
                } else {
                    content_rect.top() + 1.0
                };
                ui.painter().line_segment(
                    [
                        Pos2::new(content_rect.left() + 6.0, line_y),
                        Pos2::new(content_rect.right() - 6.0, line_y),
                    ],
                    Stroke::new(2.0, pal.accent),
                );
                ui.painter()
                    .circle_filled(Pos2::new(content_rect.left() + 6.0, line_y), 3.0, pal.accent);

                if ui.input(|i| i.pointer.any_released()) {
                    if !insert_after {
                        actions.push(UiAction::MoveTabDrop {
                            tab_id: src.clone(),
                            section: tab.section,
                            folder_id: tab.folder_id.clone(),
                            before_tab_id: Some(tab.id.clone()),
                        });
                    } else {
                        actions.push(UiAction::MoveTabDrop {
                            tab_id: src.clone(),
                            section: tab.section,
                            folder_id: tab.folder_id.clone(),
                            before_tab_id: None,
                        });
                    }
                    *dragging_tab_id = None;
                }
            }
        }
    }

    // Leading Favicon / Pinned Origin Reset Zone
    let fav_rect = Rect::from_center_size(
        Pos2::new(content_rect.left() + 18.0, content_rect.center().y),
        egui::vec2(22.0, 22.0),
    );
    let away_from_origin =
        tab.section == TabSection::Pinned && !tab.origin_url.is_empty() && tab.url != tab.origin_url;
    let fav_hovered = pointer_pos.map(|p| fav_rect.contains(p)).unwrap_or(false);

    let ctx = ui.ctx().clone();
    let tex = favicons.texture_for_url_at(&ctx, &tab.url, 16.0);
    let title_col = if is_active {
        pal.selected_text
    } else if tab.is_hibernated {
        pal.text_secondary
    } else {
        pal.text_primary
    };

    if away_from_origin && fav_hovered {
        ui.painter()
            .rect_filled(fav_rect, CornerRadius::same(6), pal.hover_bg);
        draw_icon(
            ui.painter(),
            fav_rect.center(),
            12.0,
            IconKind::Back,
            title_col,
        );
        let reset_resp = ui.interact(
            fav_rect,
            ui.scope_id().with(("pin_reset", &tab.id)),
            Sense::click(),
        );
        if reset_resp.clicked() {
            actions.push(UiAction::ResetPinnedTab(tab.id.clone()));
        }
        reset_resp.on_hover_text("Reset to pinned origin URL");
    } else {
        let fallback_col = if is_active {
            pal.selected_text
        } else {
            pal.text_secondary
        };
        draw_favicon_or_fallback(
            ui.painter(),
            fav_rect.center(),
            16.0,
            tex.as_ref(),
            fallback_col,
        );
    }

    // Trailing Actions: Audio Mute & Hover Close / Return (-)
    let mut right_edge = content_rect.right() - 6.0;
    let mut action_consumed_click = false;

    if hovered {
        let close_rect = Rect::from_center_size(
            Pos2::new(right_edge - 11.0, content_rect.center().y),
            egui::vec2(22.0, 22.0),
        );
        let close_resp = ui.interact(
            close_rect,
            ui.scope_id().with(("tab_close", &tab.id)),
            Sense::click(),
        );
        if close_resp.hovered() {
            ui.painter()
                .rect_filled(close_rect, CornerRadius::same(6), pal.hover_bg);
        }
        let mark_col = if is_active {
            pal.selected_text.gamma_multiply(0.7)
        } else {
            pal.text_secondary
        };
        if tab.section == TabSection::Pinned {
            // Pinned tab close morph: active/loaded pinned tab shows `—` to unload/sleep;
            // once unloaded (or on double-click), smoothly morphs into `×` to remove the pinned tab.
            let show_cross = tab.is_hibernated && !is_active;
            let morph_t = ui.ctx().animate_bool_with_time(
                ui.scope_id().with(("pin_close_morph", &tab.id)),
                show_cross,
                0.16,
            );
            let c = close_rect.center();
            let arm = 4.2_f32;
            let a1 = morph_t * std::f32::consts::FRAC_PI_4;
            let a2 = -morph_t * std::f32::consts::FRAC_PI_4;
            let col = if show_cross && close_resp.hovered() {
                Color32::from_rgb(0xF2, 0x8B, 0x82)
            } else {
                mark_col
            };
            let dx1 = arm * a1.cos();
            let dy1 = arm * a1.sin();
            ui.painter().line_segment(
                [Pos2::new(c.x - dx1, c.y - dy1), Pos2::new(c.x + dx1, c.y + dy1)],
                Stroke::new(1.5, col),
            );
            if morph_t > 0.02 {
                let dx2 = arm * a2.cos();
                let dy2 = arm * a2.sin();
                ui.painter().line_segment(
                    [Pos2::new(c.x - dx2, c.y - dy2), Pos2::new(c.x + dx2, c.y + dy2)],
                    Stroke::new(1.5, col.gamma_multiply(morph_t.clamp(0.15, 1.0))),
                );
            }
            if close_resp.double_clicked() || (show_cross && close_resp.clicked()) {
                actions.push(UiAction::DeleteTabPermanently(tab.id.clone()));
                action_consumed_click = true;
            } else if close_resp.clicked() {
                actions.push(UiAction::CloseTab(tab.id.clone()));
                action_consumed_click = true;
            }
            close_resp.on_hover_text(if show_cross {
                "Remove Pinned Tab"
            } else {
                "Unload Pinned Tab (click again to remove)"
            });
        } else {
            draw_icon(ui.painter(), close_rect.center(), 10.5, IconKind::Close, mark_col);
            if close_resp.clicked() {
                actions.push(UiAction::CloseTab(tab.id.clone()));
                action_consumed_click = true;
            }
            close_resp.on_hover_text("Close Tab (Ctrl+W)");
        }
        right_edge -= 24.0;
    }

    if tab.is_audible || tab.is_muted {
        let mute_rect = Rect::from_center_size(
            Pos2::new(right_edge - 11.0, content_rect.center().y),
            egui::vec2(22.0, 22.0),
        );
        let mute_resp = ui.interact(
            mute_rect,
            ui.scope_id().with(("tab_mute", &tab.id)),
            Sense::click(),
        );
        if mute_resp.hovered() {
            ui.painter()
                .rect_filled(mute_rect, CornerRadius::same(6), pal.hover_bg);
        }
        draw_icon(
            ui.painter(),
            mute_rect.center(),
            12.5,
            if tab.is_muted {
                IconKind::Muted
            } else {
                IconKind::Volume
            },
            if tab.is_muted {
                Color32::from_rgb(245, 165, 65)
            } else {
                pal.accent
            },
        );
        if mute_resp.clicked() {
            actions.push(UiAction::ToggleMuteTab(tab.id.clone()));
            action_consumed_click = true;
        }
        right_edge -= 24.0;
    }

    // Tab Title
    let title_clip = Rect::from_min_max(
        Pos2::new(content_rect.left() + 34.0, content_rect.top()),
        Pos2::new(right_edge.max(content_rect.left() + 44.0), content_rect.bottom()),
    );
    let label_text = if tab.title.trim().is_empty() {
        &tab.url
    } else {
        &tab.title
    };
    ui.painter().with_clip_rect(title_clip).text(
        Pos2::new(title_clip.left(), content_rect.center().y),
        Align2::LEFT_CENTER,
        label_text,
        FontId::proportional(12.8),
        title_col,
    );

    if row_resp.clicked() && !action_consumed_click {
        actions.push(UiAction::ActivateTab(tab.id.clone()));
    } else if row_resp.middle_clicked() {
        actions.push(UiAction::CloseTab(tab.id.clone()));
    }

    crate::ui::context_menu::bind_context_menu(
        &row_resp,
        crate::ui::context_menu::SidebarCtxTarget::Tab(tab.id.clone()),
    );
}

/// Renders a combined Split Row:
/// side-by-side pane pills inside a single 32px rounded row.
pub fn draw_split_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    split_tabs: &[&Tab],
    active_tab_id: Option<&str>,
    favicons: &mut FaviconCache,
    actions: &mut Vec<UiAction>,
) {
    if split_tabs.is_empty() {
        return;
    }
    let w = ui.available_width();
    let (outer_rect, _) = ui.allocate_exact_size(egui::vec2(w, ROW_HEIGHT), Sense::hover());

    ui.painter()
        .rect_filled(outer_rect, CornerRadius::same(ROW_CORNER), pal.pill_fill);

    let inset = 4.0_f32;
    let gap = 4.0_f32;
    let count = split_tabs.len();
    let inner_total_w = (outer_rect.width() - inset * 2.0 - gap * ((count - 1) as f32)).max(20.0);
    let cell_w = inner_total_w / (count as f32);
    let cell_h = outer_rect.height() - inset * 2.0;

    let pointer = ui.ctx().pointer_latest_pos();
    let ctx = ui.ctx().clone();

    for (i, tab) in split_tabs.iter().enumerate() {
        let cell_rect = Rect::from_min_size(
            Pos2::new(
                outer_rect.left() + inset + (i as f32) * (cell_w + gap),
                outer_rect.top() + inset,
            ),
            egui::vec2(cell_w, cell_h),
        );
        let cell_resp = ui.interact(
            cell_rect,
            ui.scope_id().with(("split_cell", &tab.id)),
            Sense::click(),
        );
        let is_focused = active_tab_id == Some(tab.id.as_str());
        let is_hovered = cell_resp.hovered()
            || pointer.map(|p| cell_rect.contains(p)).unwrap_or(false);

        if is_focused {
            let sh = cell_rect.translate(egui::vec2(0.0, 1.0));
            ui.painter().rect_filled(
                sh,
                CornerRadius::same(7),
                Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 45 } else { 18 }),
            );
            ui.painter()
                .rect_filled(cell_rect, CornerRadius::same(7), pal.selected_fill);
        } else if is_hovered {
            ui.painter()
                .rect_filled(cell_rect, CornerRadius::same(7), pal.hover_bg);
        }

        let tex = favicons.texture_for_url_at(&ctx, &tab.url, 16.0);
        let ink = if is_focused {
            pal.selected_text
        } else {
            pal.text_primary
        };
        draw_favicon_or_fallback(
            ui.painter(),
            Pos2::new(cell_rect.left() + 13.0, cell_rect.center().y),
            14.0,
            tex.as_ref(),
            ink,
        );

        let mut close_clicked = false;
        let mut text_right = cell_rect.right() - 4.0;
        if is_hovered {
            let cls_r = Rect::from_center_size(
                Pos2::new(cell_rect.right() - 10.0, cell_rect.center().y),
                egui::vec2(16.0, 16.0),
            );
            let cls_resp = ui.interact(
                cls_r,
                ui.scope_id().with(("split_close", &tab.id)),
                Sense::click(),
            );
            if cls_resp.hovered() {
                ui.painter()
                    .rect_filled(cls_r, CornerRadius::same(4), pal.hover_bg);
            }
            draw_icon(
                ui.painter(),
                cls_r.center(),
                8.5,
                IconKind::Close,
                ink.gamma_multiply(0.75),
            );
            if cls_resp.clicked() {
                actions.push(UiAction::CloseSplitPane(tab.id.clone()));
                close_clicked = true;
            }
            text_right -= 16.0;
        }

        let title_clip = Rect::from_min_max(
            Pos2::new(cell_rect.left() + 24.0, cell_rect.top()),
            Pos2::new(text_right.max(cell_rect.left() + 28.0), cell_rect.bottom()),
        );
        let title = if tab.title.is_empty() { &tab.url } else { &tab.title };
        ui.painter().with_clip_rect(title_clip).text(
            Pos2::new(title_clip.left(), cell_rect.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.0),
            ink,
        );

        if cell_resp.clicked() && !close_clicked {
            actions.push(UiAction::ActivateTab(tab.id.clone()));
        }

        crate::ui::context_menu::bind_context_menu(
            &cell_resp,
            crate::ui::context_menu::SidebarCtxTarget::SplitPane(tab.id.clone()),
        );
    }
}

pub fn draw_folder_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    folder: &Folder,
    renaming_folder_id: &mut Option<String>,
    rename_buf: &mut String,
    dragging_tab_id: &mut Option<String>,
    actions: &mut Vec<UiAction>,
) {
    let w = ui.available_width();
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(w, ROW_HEIGHT), Sense::hover());
    let resp = ui.interact(
        row_rect,
        ui.scope_id().with(("folder_row", &folder.id)),
        Sense::click(),
    );
    let pointer = ui.ctx().pointer_latest_pos();
    let hovered = resp.hovered() || pointer.map(|p| row_rect.contains(p)).unwrap_or(false);

    if dragging_tab_id.is_some() && hovered {
        ui.painter().rect(
            row_rect,
            CornerRadius::same(ROW_CORNER),
            pal.accent.gamma_multiply(0.18),
            Stroke::new(1.5, pal.accent),
            StrokeKind::Inside,
        );
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(src) = dragging_tab_id.take() {
                actions.push(UiAction::MoveTabDrop {
                    tab_id: src,
                    section: TabSection::Pinned,
                    folder_id: Some(folder.id.clone()),
                    before_tab_id: None,
                });
            }
        }
    } else if hovered {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(ROW_CORNER), pal.hover_bg);
    }

    // Two-tone folder icon (swaps to disclosure chevron on hover or shows custom tint)
    let icon_center = Pos2::new(row_rect.left() + 18.0, row_rect.center().y);
    let (f_tint, f_fill, f_back) = if let Some(rgb) = folder.color {
        let base = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        if pal.is_dark {
            (
                lerp_color(base, Color32::WHITE, 0.35),
                base.gamma_multiply(0.32),
                base.gamma_multiply(0.20),
            )
        } else {
            (
                base.gamma_multiply(0.85),
                lerp_color(base, Color32::WHITE, 0.55),
                lerp_color(base, Color32::WHITE, 0.25),
            )
        }
    } else {
        (pal.folder_tint, pal.folder_fill, pal.folder_back)
    };

    let folder_open_t = ui.ctx().animate_bool_responsive(
        Id::unique(("folder_anim", folder.id.as_str())),
        !folder.is_collapsed,
    );
    crate::ui::icons::draw_animated_folder(
        ui.painter(),
        icon_center,
        15.0,
        f_tint,
        f_fill,
        f_back,
        folder_open_t,
    );

    // Rename inline editor OR title
    if renaming_folder_id.as_deref() == Some(folder.id.as_str()) {
        let edit_r = Rect::from_min_max(
            Pos2::new(row_rect.left() + 34.0, row_rect.top() + 5.0),
            Pos2::new(row_rect.right() - 10.0, row_rect.bottom() - 5.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit_r));
        let te = child.add(
            egui::TextEdit::singleline(rename_buf)
                .id(Id::unique(("folder_rename", &folder.id)))
                .desired_width(edit_r.width()),
        );
        if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let trimmed = rename_buf.trim().to_string();
            if !trimmed.is_empty() {
                actions.push(UiAction::RenameFolder {
                    folder_id: folder.id.clone(),
                    title: trimmed,
                });
            }
            *renaming_folder_id = None;
        }
        return;
    }

    let mut right_edge = row_rect.right() - 8.0;
    crate::ui::icons::draw_rotated_chevron(
        ui.painter(),
        Pos2::new(right_edge - 6.0, row_rect.center().y),
        12.0,
        pal.text_secondary,
        folder_open_t,
    );
    right_edge -= 18.0;
    let mut plus_clicked = false;
    if hovered {
        let add_r = Rect::from_center_size(
            Pos2::new(right_edge - 10.0, row_rect.center().y),
            egui::vec2(22.0, 22.0),
        );
        let add_resp = ui.interact(
            add_r,
            ui.scope_id().with(("folder_add_tab", &folder.id)),
            Sense::click(),
        );
        if add_resp.hovered() {
            ui.painter()
                .rect_filled(add_r, CornerRadius::same(6), pal.bg_container_high);
        }
        draw_icon(ui.painter(), add_r.center(), 12.0, IconKind::Plus, pal.text_secondary);
        if add_resp.clicked() {
            actions.push(UiAction::CreateTabInFolder {
                folder_id: folder.id.clone(),
            });
            plus_clicked = true;
        }
        add_resp.on_hover_text("New Tab in Folder");
        right_edge -= 24.0;
    }

    let title_clip = Rect::from_min_max(
        Pos2::new(row_rect.left() + 34.0, row_rect.top()),
        Pos2::new(right_edge.max(row_rect.left() + 44.0), row_rect.bottom()),
    );
    ui.painter().with_clip_rect(title_clip).text(
        Pos2::new(title_clip.left(), row_rect.center().y),
        Align2::LEFT_CENTER,
        &folder.title,
        FontId::proportional(13.5),
        pal.text_primary,
    );

    if resp.clicked() && !plus_clicked {
        actions.push(UiAction::ToggleFolder(folder.id.clone()));
    }

    crate::ui::context_menu::bind_context_menu(
        &resp,
        crate::ui::context_menu::SidebarCtxTarget::Folder(folder.id.clone()),
    );
}

pub fn draw_divider_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    has_today: bool,
    sidebar_hovered: bool,
    actions: &mut Vec<UiAction>,
) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), Sense::hover());
    let show_clear = has_today && (sidebar_hovered || resp.hovered());

    let line_right = if show_clear {
        rect.right() - 54.0
    } else {
        rect.right() - 4.0
    };
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 4.0, rect.center().y),
            Pos2::new(line_right.max(rect.left() + 12.0), rect.center().y),
        ],
        Stroke::new(1.0, pal.separator),
    );

    if show_clear {
        let clr_rect = Rect::from_min_max(
            Pos2::new(rect.right() - 50.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0),
        );
        let clr_resp = ui.interact(
            clr_rect,
            ui.scope_id().with("today_clear_btn"),
            Sense::click(),
        );
        if clr_resp.hovered() {
            ui.painter()
                .rect_filled(clr_rect, CornerRadius::same(6), pal.hover_bg);
        }
        ui.painter().text(
            clr_rect.center(),
            Align2::CENTER_CENTER,
            "Clear",
            FontId::proportional(11.5),
            if clr_resp.hovered() {
                pal.text_primary
            } else {
                pal.today_clear
            },
        );
        if clr_resp.clicked() {
            actions.push(UiAction::ClearTodayTabs);
        }
        clr_resp.on_hover_text("Clear Today tabs (keeps audible tabs)");
    }
}

#[allow(dead_code)]
pub fn draw_new_tab_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    command_bar_open: bool,
    actions: &mut Vec<UiAction>,
) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_HEIGHT), Sense::click());
    if command_bar_open {
        let sh = rect.translate(egui::vec2(0.0, 1.5));
        ui.painter().rect_filled(
            sh,
            CornerRadius::same(ROW_CORNER),
            Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 45 } else { 18 }),
        );
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_CORNER), pal.selected_fill);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_CORNER), pal.hover_bg);
    }

    let ink = if command_bar_open {
        pal.selected_text
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    draw_icon(
        ui.painter(),
        Pos2::new(rect.left() + 18.0, rect.center().y),
        13.5,
        IconKind::Plus,
        ink,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        "New Tab",
        FontId::proportional(13.5),
        ink,
    );
    if resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
            initial_query: String::new(),
        }));
    }
}
