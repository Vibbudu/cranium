use cranium_core::{FindState, Rect as CoreRect};
use egui::{Area, Color32, CornerRadius, Id, Key, Order, Pos2, Sense, Stroke};

use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_icon, icon_button, IconKind};
use crate::ui::theme::CraniumPalette;

pub fn draw_find_bar(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    find: &mut FindState,
    focus_requested: &mut bool,
    actions: &mut Vec<UiAction>,
) {
    let bar_w = 340.0;
    let pos = Pos2::new(
        (stage_rect.x + stage_rect.width - bar_w - 16.0).max(16.0),
        (stage_rect.y + 6.0).max(8.0),
    );

    let area_resp = Area::new(Id::unique("find_bar_area"))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::symmetric(10, 7))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 20,
                    spread: 1,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 130 } else { 36 }),
                });

            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (sr, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), Sense::hover());
                    draw_icon(ui.painter(), sr.center(), 12.5, IconKind::Search, pal.text_secondary);

                    let edit = egui::TextEdit::singleline(&mut find.query)
                        .id(Id::unique("find_bar_input"))
                        .frame(egui::Frame::NONE)
                        .desired_width(150.0)
                        .hint_text("Find in page…");
                    let resp = ui.add(edit);
                    if !*focus_requested {
                        resp.request_focus();
                        if resp.has_focus() {
                            *focus_requested = true;
                        }
                    }

                    if resp.changed() {
                        actions.push(UiAction::FindQuery {
                            query: find.query.clone(),
                            forward: true,
                            find_next: false,
                        });
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        actions.push(UiAction::StopFind);
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        let shift = ui.input(|i| i.modifiers.shift);
                        actions.push(UiAction::FindQuery {
                            query: find.query.clone(),
                            forward: !shift,
                            find_next: true,
                        });
                    }

                    let count_str = if find.query.is_empty() {
                        String::new()
                    } else if find.matches > 0 {
                        format!("{}/{}", find.active_match_ordinal, find.matches)
                    } else {
                        "0/0".to_string()
                    };
                    if !count_str.is_empty() {
                        ui.label(egui::RichText::new(count_str).size(11.5).color(pal.text_secondary));
                    }

                    if icon_button(
                        ui,
                        "find_prev",
                        IconKind::ChevronUp,
                        22.0,
                        pal.text_secondary,
                        pal.hover_bg,
                        true,
                        "Previous Match",
                    )
                    .clicked()
                    {
                        actions.push(UiAction::FindQuery {
                            query: find.query.clone(),
                            forward: false,
                            find_next: true,
                        });
                    }
                    if icon_button(
                        ui,
                        "find_next",
                        IconKind::ChevronDown,
                        22.0,
                        pal.text_secondary,
                        pal.hover_bg,
                        true,
                        "Next Match",
                    )
                    .clicked()
                    {
                        actions.push(UiAction::FindQuery {
                            query: find.query.clone(),
                            forward: true,
                            find_next: true,
                        });
                    }
                    if icon_button(
                        ui,
                        "find_close",
                        IconKind::Close,
                        22.0,
                        pal.text_secondary,
                        pal.hover_bg,
                        true,
                        "Close Find Bar (Esc)",
                    )
                    .clicked()
                    {
                        actions.push(UiAction::StopFind);
                    }
                });
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 12.0);
}
