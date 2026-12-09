use cranium_core::{compute_space_dock_widths, get_space_theme, OverlayKind, Space};
use egui::{Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui};

use crate::ui::actions::UiAction;
use crate::ui::icons::{
    draw_animated_download_icon, draw_icon, draw_icon_rotated, space_icon_kind, IconKind,
};
use crate::ui::theme::{font_medium, snap_px, snap_rect, CraniumPalette};

/// Renders the active Space's quiet header inside the sidebar pane (`[Icon  Space Name  ▾  ···]`):
/// - Clicking the Space name collapses/expands Pinned tabs for this Space.
/// - Clicking the `···` button on the right opens Edit Space.
pub fn draw_active_space_header(
    ui: &mut Ui,
    pal: &CraniumPalette,
    space: &Space,
    actions: &mut Vec<UiAction>,
) {
    // Matches `draw_tab_row` geometry to the pixel (32px height, 18px icon center, 16px icon, 34px text start)
    let w = ui.available_width();
    let (row_r, _) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::hover());
    let edit_r = Rect::from_center_size(
        Pos2::new(row_r.right() - 14.0, row_r.center().y),
        egui::vec2(24.0, 24.0),
    );
    let main_r = Rect::from_min_max(row_r.left_top(), Pos2::new(edit_r.left() - 2.0, row_r.bottom()));

    let main_resp = ui.interact(
        main_r,
        ui.scope_id().with(("space_hdr", space.id.as_str())),
        Sense::click(),
    );
    let edit_resp = ui.interact(
        edit_r,
        ui.scope_id().with(("space_hdr_edit", space.id.as_str())),
        Sense::click(),
    );
    let row_hov = main_resp.hovered() || edit_resp.hovered();

    let st = get_space_theme(&space.theme_id);
    let icon_accent = if st.id == "cobalt" {
        pal.accent
    } else {
        Color32::from_rgb(st.accent[0], st.accent[1], st.accent[2])
    };
    if main_resp.hovered() {
        ui.painter()
            .rect_filled(row_r, CornerRadius::same(8), pal.hover_bg);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let icon_x = snap_px(ui.ctx(), row_r.left() + 18.0);
    let cy = snap_px(ui.ctx(), row_r.center().y);
    draw_icon(
        ui.painter(),
        Pos2::new(icon_x, cy),
        15.0,
        space_icon_kind(&space.icon),
        icon_accent,
    );
    let name_galley = ui.painter().layout_no_wrap(
        space.name.clone(),
        font_medium(12.8),
        pal.text_primary,
    );
    let text_x = snap_px(ui.ctx(), row_r.left() + 34.0);
    let max_name_w = (main_r.width() - 56.0).max(24.0);
    let shown_name_w = name_galley.rect.width().min(max_name_w);
    let clip = Rect::from_min_max(
        Pos2::new(text_x, row_r.top()),
        Pos2::new(text_x + shown_name_w + 2.0, row_r.bottom()),
    );
    let text_y = snap_px(ui.ctx(), row_r.center().y - name_galley.rect.height() * 0.5);
    ui.painter().with_clip_rect(clip).galley(
        Pos2::new(text_x, text_y),
        name_galley,
        pal.text_primary,
    );

    // Smooth animated chevron indicating Pinned collapse state
    let open_t = ui.ctx().animate_bool_responsive(
        Id::unique(("space_pin_chev", space.id.as_str())),
        !space.pinned_collapsed,
    );
    let chev_x = (row_r.left() + 34.0 + shown_name_w + 11.0).min(main_r.right() - 8.0);
    draw_icon_rotated(
        ui.painter(),
        Pos2::new(chev_x, row_r.center().y),
        11.5,
        IconKind::ChevronRight,
        if main_resp.hovered() || space.pinned_collapsed {
            pal.text_secondary
        } else {
            pal.text_tertiary
        },
        open_t * std::f32::consts::FRAC_PI_2,
    );

    // Right [...] Edit Space button (visible on hover)
    if row_hov {
        if edit_resp.hovered() {
            ui.painter()
                .rect_filled(edit_r, CornerRadius::same(6), pal.bg_container_high);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        draw_icon(
            ui.painter(),
            edit_r.center(),
            14.0,
            IconKind::Ellipsis,
            if edit_resp.hovered() {
                pal.text_primary
            } else {
                pal.text_secondary
            },
        );
    }

    if edit_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::SpaceEditor {
            create_new: false,
        }));
    } else if main_resp.clicked() {
        actions.push(UiAction::ToggleSpacePinnedCollapsed(space.id.clone()));
    }
    crate::ui::context_menu::bind_context_menu(
        &main_resp,
        crate::ui::context_menu::SidebarCtxTarget::SpaceHeader(space.id.clone()),
    );
    edit_resp.on_hover_text("Edit Space");
    main_resp.on_hover_text(if space.pinned_collapsed {
        "Expand Pinned Tabs"
    } else {
        "Collapse Pinned Tabs"
    });
}

/// Renders the Cranium bottom Space Dock:
/// `[Downloads]` on the left · `[High-Res Space Icons]` centered · `[+ New Space]` on the right.
#[allow(clippy::too_many_arguments)]
pub fn draw_space_dock(
    ui: &mut Ui,
    pal: &CraniumPalette,
    spaces: &[Space],
    active_space_id: &str,
    has_downloads: bool,
    active_download_progress: Option<f32>,
    download_complete_pulse: f32,
    now_sec: f64,
    actions: &mut Vec<UiAction>,
) {
    let w = ui.available_width();
    let (dock_rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), Sense::hover());

    // Subtle 1px top hairline
    ui.painter().line_segment(
        [
            Pos2::new(dock_rect.left(), dock_rect.top()),
            Pos2::new(dock_rect.right(), dock_rect.top()),
        ],
        Stroke::new(1.0, pal.border_variant),
    );

    let cy = dock_rect.center().y + 2.0;

    // 1. Left: Downloads button (larger, crisp high-res icon)
    let dl_r = Rect::from_center_size(Pos2::new(dock_rect.left() + 18.0, cy), egui::vec2(34.0, 34.0));
    let dl_resp = ui.interact(dl_r, ui.scope_id().with("dock_dl"), Sense::click());
    let dl_hov = dl_resp.hovered();
    if dl_hov {
        ui.painter()
            .rect_filled(dl_r, CornerRadius::same(8), pal.bg_container_high);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.ctx().request_repaint();
    }
    let dl_dy = if dl_hov {
        ((now_sec * 8.0).sin() as f32) * 1.3
    } else {
        0.0
    };
    let dl_col = if dl_hov {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    draw_animated_download_icon(
        ui.painter(),
        Pos2::new(dl_r.center().x, dl_r.center().y + dl_dy),
        18.5,
        dl_col,
        pal.accent,
        active_download_progress,
        download_complete_pulse,
    );
    if has_downloads || active_download_progress.is_some() {
        ui.painter().circle_filled(
            Pos2::new(dl_r.right() - 5.5, dl_r.top() + 5.5),
            3.2,
            pal.accent,
        );
    }
    if dl_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::Downloads));
    }
    dl_resp.on_hover_text("Downloads (Ctrl+J)");

    // 2. Right: [+] Create New Space button
    let add_r = Rect::from_center_size(
        Pos2::new(dock_rect.right() - 18.0, cy),
        egui::vec2(34.0, 34.0),
    );
    let add_resp = ui.interact(add_r, ui.scope_id().with("dock_new_space"), Sense::click());
    if add_resp.hovered() {
        ui.painter()
            .rect_filled(add_r, CornerRadius::same(8), pal.bg_container_high);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    draw_icon(
        ui.painter(),
        add_r.center(),
        18.5,
        IconKind::Plus,
        if add_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
    );
    if add_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::SpaceEditor {
            create_new: true,
        }));
    }
    add_resp.on_hover_text("New Space");

    // 3. Center: High-Res Space Switcher Icons
    let center_left = dl_r.right() + 6.0;
    let center_right = add_r.left() - 6.0;
    let room = (center_right - center_left).max(0.0);
    if spaces.is_empty() || room < 24.0 {
        return;
    }

    let active_idx = spaces.iter().position(|s| s.id == active_space_id);
    let (raw_widths, squeezed) = compute_space_dock_widths(spaces.len(), active_idx, room);
    let widths: Vec<f32> = raw_widths
        .iter()
        .map(|w| if squeezed { *w } else { (*w).clamp(32.0, 36.0) })
        .collect();
    let gap = if squeezed { 2.0 } else { 4.0 };
    let total_w: f32 = widths.iter().sum::<f32>() + (spaces.len().saturating_sub(1) as f32) * gap;
    let mut x = (center_left + (room - total_w) * 0.5).max(center_left);

    for (idx, sp) in spaces.iter().enumerate() {
        let cw = widths.get(idx).copied().unwrap_or(34.0);
        let active = sp.id == active_space_id;
        let cell_r = snap_rect(
            ui.ctx(),
            Rect::from_center_size(Pos2::new(x + cw * 0.5, cy), egui::vec2(cw.min(32.0), 32.0)),
        );
        let resp = ui.interact(
            cell_r,
            ui.scope_id().with(("dock_space_btn", sp.id.as_str())),
            Sense::click(),
        );
        let hov = resp.hovered();
        let st = get_space_theme(&sp.theme_id);
        let sp_accent = if st.id == "cobalt" {
            pal.accent
        } else {
            Color32::from_rgb(st.accent[0], st.accent[1], st.accent[2])
        };

        if active {
            ui.painter()
                .rect_filled(cell_r, CornerRadius::same(8), pal.bg_container_high);
        } else if hov {
            ui.painter()
                .rect_filled(cell_r, CornerRadius::same(8), pal.hover_bg);
        }

        if squeezed && !active && cw < 16.0 {
            ui.painter().circle_filled(
                cell_r.center(),
                if hov { 3.5 } else { 2.6 },
                if hov { sp_accent } else { pal.text_tertiary },
            );
        } else {
            draw_icon(
                ui.painter(),
                cell_r.center(),
                16.0,
                space_icon_kind(&sp.icon),
                if active {
                    sp_accent
                } else if hov {
                    pal.text_primary
                } else {
                    pal.text_secondary
                },
            );
            if active {
                let bar_r = Rect::from_center_size(
                    Pos2::new(cell_r.center().x, cell_r.bottom() + 2.5),
                    egui::vec2(10.0, 2.5),
                );
                ui.painter().rect_filled(bar_r, CornerRadius::same(2), sp_accent);
            }
        }

        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            actions.push(UiAction::SwitchSpace(sp.id.clone()));
        }
        crate::ui::context_menu::bind_context_menu(
            &resp,
            crate::ui::context_menu::SidebarCtxTarget::SpaceItem(sp.id.clone()),
        );
        resp.on_hover_text(format!("{} (Ctrl+{})", sp.name, idx + 1));

        x += cw + gap;
    }
}
