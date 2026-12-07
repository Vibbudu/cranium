use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::ui::theme::CraniumPalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowButtonAction {
    None,
    Close,
    Minimize,
    MaximizeToggle,
}

/// Renders native-style Windows 11 caption buttons (Minimize, Maximize/Restore, Close)
/// pinned flush to the top-right window corner (`y = 0, x = right`) for Fitts's Law edge targeting.
pub fn draw_windows_caption_controls(
    ui: &mut Ui,
    pal: &CraniumPalette,
    is_maximized: bool,
    is_focused: bool,
) -> WindowButtonAction {
    let btn_w = 46.0;
    let btn_h = ui.available_height().clamp(28.0, 44.0);
    let mut action = WindowButtonAction::None;

    let fg = if is_focused {
        pal.text_primary
    } else {
        pal.text_secondary
    };

    let total_w = btn_w * 3.0;
    ui.allocate_ui_with_layout(
        egui::vec2(total_w, btn_h),
        egui::Layout::left_to_right(egui::Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Minimize
            let (min_r, min_resp) = ui.allocate_exact_size(egui::vec2(btn_w, btn_h), Sense::click());
            if min_resp.hovered() {
                ui.painter()
                    .rect_filled(min_r, CornerRadius::ZERO, pal.hover_bg);
            }
            let mc = min_r.center();
            ui.painter().line_segment(
                [Pos2::new(mc.x - 5.0, mc.y), Pos2::new(mc.x + 5.0, mc.y)],
                Stroke::new(1.15, fg),
            );
            if min_resp.clicked() {
                action = WindowButtonAction::Minimize;
            }
            min_resp.on_hover_text("Minimize");

            // Maximize / Restore
            let (max_r, max_resp) = ui.allocate_exact_size(egui::vec2(btn_w, btn_h), Sense::click());
            if max_resp.hovered() {
                ui.painter()
                    .rect_filled(max_r, CornerRadius::ZERO, pal.hover_bg);
            }
            let xc = max_r.center();
            let st = Stroke::new(1.1, fg);
            if is_maximized {
                let front = Rect::from_center_size(Pos2::new(xc.x - 1.2, xc.y + 1.2), egui::vec2(8.0, 8.0));
                let back = Rect::from_center_size(Pos2::new(xc.x + 1.4, xc.y - 1.4), egui::vec2(8.0, 8.0));
                ui.painter().rect_stroke(front, CornerRadius::ZERO, st, StrokeKind::Middle);
                ui.painter().line_segment([back.left_top(), back.right_top()], st);
                ui.painter().line_segment([back.right_top(), back.right_bottom()], st);
            } else {
                let box_r = Rect::from_center_size(xc, egui::vec2(9.2, 9.2));
                ui.painter().rect_stroke(box_r, CornerRadius::ZERO, st, StrokeKind::Middle);
            }
            if max_resp.clicked() {
                action = WindowButtonAction::MaximizeToggle;
            }
            max_resp.on_hover_text(if is_maximized { "Restore Down" } else { "Maximize" });

            // Close (Windows 11 flush top-right red target)
            let (cls_r, cls_resp) = ui.allocate_exact_size(egui::vec2(btn_w, btn_h), Sense::click());
            let cls_fg = if cls_resp.hovered() {
                ui.painter().rect_filled(
                    cls_r,
                    CornerRadius::ZERO,
                    Color32::from_rgb(232, 17, 35),
                );
                Color32::WHITE
            } else {
                fg
            };
            let cc = cls_r.center();
            let d = 4.5;
            let x_st = Stroke::new(1.2, cls_fg);
            ui.painter()
                .line_segment([Pos2::new(cc.x - d, cc.y - d), Pos2::new(cc.x + d, cc.y + d)], x_st);
            ui.painter()
                .line_segment([Pos2::new(cc.x + d, cc.y - d), Pos2::new(cc.x - d, cc.y + d)], x_st);
            if cls_resp.clicked() {
                action = WindowButtonAction::Close;
            }
            cls_resp.on_hover_text("Close");
        },
    );

    action
}
