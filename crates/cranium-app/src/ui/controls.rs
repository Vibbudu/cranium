use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};

use crate::ui::theme::{lerp_color, CraniumPalette};

/// `designs.here` Toggle switch (`36x20` pill track with smooth white thumb).
#[allow(dead_code)]
pub fn dh_toggle(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    checked: bool,
    pal: &CraniumPalette,
) -> Response {
    let w = 38.0_f32;
    let h = 21.0_f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), Sense::click());

    let anim_t = ui.ctx().animate_bool_responsive(ui.scope_id().with(id_salt), checked);
    let off_bg = if pal.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 48)
    } else {
        Color32::from_rgb(214, 214, 218)
    };
    let track_col = lerp_color(off_bg, pal.accent, anim_t);
    ui.painter().rect_filled(rect, CornerRadius::same(11), track_col);

    let knob_d = h - 4.0;
    let x = egui::lerp((rect.left() + 2.0 + knob_d * 0.5)..=(rect.right() - 2.0 - knob_d * 0.5), anim_t);
    let center = Pos2::new(x, rect.center().y);
    ui.painter().circle_filled(
        Pos2::new(center.x, center.y + 0.8),
        knob_d * 0.5,
        Color32::from_rgba_unmultiplied(0, 0, 0, 45),
    );
    ui.painter().circle_filled(center, knob_d * 0.5, Color32::WHITE);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// `designs.here` Segmented Control (`sunk well` track + raised active pill).
pub fn dh_segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    items: &[(T, &str)],
    current: T,
    pal: &CraniumPalette,
) -> Option<T> {
    let seg_id = ui.scope_id().with(id_salt);
    let mut picked = None;
    let track_bg = if pal.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::from_rgb(235, 236, 239)
    };
    let item_widths: Vec<f32> = items
        .iter()
        .map(|(_, label)| (label.len() as f32 * 6.8 + 18.0).max(48.0))
        .collect();
    let total_inner_w: f32 =
        item_widths.iter().sum::<f32>() + (items.len().saturating_sub(1) as f32) * 2.0;
    let frame_w = total_inner_w + 6.0;
    ui.allocate_ui_with_layout(
        egui::vec2(frame_w, 30.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            egui::Frame::NONE
                .fill(track_bg)
                .corner_radius(CornerRadius::same(9))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    ui.set_width(total_inner_w);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let active_idx = items.iter().position(|(v, _)| *v == current).unwrap_or(0);
                        let anim_idx = ui.ctx().animate_value_with_time(
                            seg_id.with("slide"),
                            active_idx as f32,
                            0.15,
                        );
                        let mut rects = Vec::with_capacity(items.len());
                        let mut labels = Vec::with_capacity(items.len());
                        for (idx, &(val, label)) in items.iter().enumerate() {
                            let active = val == current;
                            let (btn_r, resp) = ui.allocate_exact_size(
                                egui::vec2(item_widths[idx], 24.0),
                                Sense::click(),
                            );
                            if !active && resp.hovered() {
                                ui.painter()
                                    .rect_filled(btn_r, CornerRadius::same(6), pal.hover_bg);
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() && !active {
                                picked = Some(val);
                            }
                            rects.push((btn_r, active));
                            labels.push(label);
                        }
                        if !rects.is_empty() {
                            let i0 = (anim_idx.floor() as usize).min(rects.len() - 1);
                            let i1 = (anim_idx.ceil() as usize).min(rects.len() - 1);
                            let frac = (anim_idx - anim_idx.floor()).clamp(0.0, 1.0);
                            let r0 = rects[i0].0;
                            let r1 = rects[i1].0;
                            let pill_r = Rect::from_min_max(
                                r0.min.lerp(r1.min, frac),
                                r0.max.lerp(r1.max, frac),
                            );
                            let raised = pal.bg_container_high;
                            ui.painter().rect(
                                pill_r,
                                CornerRadius::same(6),
                                raised,
                                Stroke::new(0.8, pal.border_variant),
                                StrokeKind::Inside,
                            );
                        }
                        for ((btn_r, active), label) in rects.into_iter().zip(labels.into_iter()) {
                            ui.painter().text(
                                btn_r.center(),
                                Align2::CENTER_CENTER,
                                label,
                                crate::ui::theme::font_medium(12.0),
                                if active {
                                    pal.text_primary
                                } else {
                                    pal.text_secondary
                                },
                            );
                        }
                    });
                });
        },
    );
    let _ = id_salt;
    picked
}

/// KeyChip keyboard badge (`Geist Mono 11px`).
pub fn draw_key_chip(painter: &Painter, pos: Pos2, label: &str, pal: &CraniumPalette) -> f32 {
    let w = (label.chars().count() as f32 * 6.6 + 12.0).max(22.0);
    let h = 20.0;
    let rect = Rect::from_min_size(Pos2::new(pos.x, pos.y - h * 0.5), egui::vec2(w, h));
    painter.rect(
        rect,
        CornerRadius::same(5),
        pal.bg_container,
        Stroke::new(1.0, pal.border_variant),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        pal.text_secondary,
    );
    w
}

/// `designs.here` sleek pill Progress Bar.
pub fn draw_dh_progress_bar(
    painter: &Painter,
    rect: Rect,
    fraction: f32,
    accent: Color32,
    track: Color32,
) {
    let r = (rect.height() * 0.5).ceil() as u8;
    painter.rect_filled(rect, CornerRadius::same(r), track);
    let w = (rect.width() * fraction.clamp(0.0, 1.0)).max(rect.height());
    if fraction > 0.005 {
        let fill_r = Rect::from_min_size(rect.min, egui::vec2(w.min(rect.width()), rect.height()));
        painter.rect_filled(fill_r, CornerRadius::same(r), accent);
    }
}
