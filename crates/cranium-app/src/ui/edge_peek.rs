use cranium_core::{EdgeSwipeState, Rect as CoreRect, SwipeDirection, ToastMessage};
use egui::{Area, Color32, CornerRadius, Id, Order, Pos2, Sense, Stroke};

use crate::ui::icons::{draw_icon, IconKind};
use crate::ui::theme::CraniumPalette;

pub fn draw_edge_peek(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    swipe: &EdgeSwipeState,
) {
    let Some(dir) = swipe.direction else {
        return;
    };

    let prog = swipe.progress.clamp(0.0, 1.0);
    let offset = prog * 30.0;
    let cx = match dir {
        SwipeDirection::Back => stage_rect.x + 10.0 + offset,
        SwipeDirection::Forward => stage_rect.x + stage_rect.width - 10.0 - offset,
    };
    let cy = stage_rect.y + stage_rect.height * 0.5;

    let area_resp = Area::new(Id::unique("edge_peek_chevron"))
        .fixed_pos(Pos2::new(cx - 26.0, cy - 26.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(52.0, 52.0), Sense::hover());
            let fill = if swipe.can_trigger {
                pal.accent
            } else {
                pal.surface_elevated
            };
            ui.painter().circle_filled(
                r.center() + egui::vec2(0.0, 3.0),
                22.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 110 } else { 32 }),
            );
            ui.painter().circle_filled(r.center(), 21.0, fill);
            ui.painter()
                .circle_stroke(r.center(), 21.0, Stroke::new(1.0, pal.hairline));

            // Radial progress ring while swiping
            if prog > 0.04 {
                let steps = ((prog * 28.0).ceil() as usize).max(2);
                let start_ang = -std::f32::consts::FRAC_PI_2;
                let sweep = prog * std::f32::consts::TAU;
                let pts: Vec<Pos2> = (0..=steps)
                    .map(|i| {
                        let a = start_ang + sweep * (i as f32 / steps as f32);
                        Pos2::new(r.center().x + a.cos() * 21.0, r.center().y + a.sin() * 21.0)
                    })
                    .collect();
                let ring_col = if swipe.can_trigger {
                    Color32::WHITE
                } else {
                    pal.accent
                };
                ui.painter()
                    .add(egui::Shape::line(pts, Stroke::new(2.2, ring_col)));
            }

            draw_icon(
                ui.painter(),
                r.center(),
                15.0,
                if dir == SwipeDirection::Back {
                    IconKind::Back
                } else {
                    IconKind::Forward
                },
                if swipe.can_trigger {
                    Color32::WHITE
                } else {
                    pal.text_primary
                },
            );
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 26.0);
}

pub fn draw_toast(ctx: &egui::Context, pal: &CraniumPalette, toast: Option<&ToastMessage>) {
    let Some(t) = toast else {
        return;
    };
    let screen = ctx.viewport_rect();
    let w = (t.text.len() as f32 * 7.8 + 52.0).clamp(150.0, 380.0);
    let pos = Pos2::new((screen.width() - w) * 0.5, (screen.height() - 62.0).max(24.0));

    let area_resp = Area::new(Id::unique("hud_toast"))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(20))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::symmetric(16, 8))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 20,
                    spread: 1,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 130 } else { 36 }),
                });
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(egui::vec2(15.0, 15.0), Sense::hover());
                    draw_icon(
                        ui.painter(),
                        ir.center(),
                        12.5,
                        IconKind::Check,
                        Color32::from_rgb(56, 204, 124),
                    );
                    ui.label(
                        egui::RichText::new(&t.text)
                            .size(12.5)
                            .color(pal.text_primary),
                    );
                });
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 20.0);
}
