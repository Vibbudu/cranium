use cranium_cef::JsDialogKind;
use cranium_core::{Rect as CoreRect, Tab};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Pos2, Rect,
    Sense, Stroke, StrokeKind,
};

use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_icon, IconKind};
use crate::ui::theme::{font_medium, font_semibold, font_url, snap_px, snap_rect, CraniumPalette};

#[derive(Debug, Clone)]
pub struct PendingJsDialog {
    pub id: u64,
    pub tab_id: String,
    pub origin_url: String,
    pub kind: JsDialogKind,
    pub message: String,
    pub input_buf: String,
}

#[derive(Debug, Clone)]
pub struct PendingPermission {
    pub id: u64,
    pub tab_id: String,
    pub origin_url: String,
    pub permissions_mask: u32,
    pub is_media: bool,
    pub remember: bool,
}

#[derive(Debug, Clone)]
pub struct TabLoadError {
    pub error_code: i32,
    pub error_text: String,
    pub failed_url: String,
}

pub fn permission_label(mask: u32, is_media: bool) -> &'static str {
    if is_media {
        let audio = (mask & 1) != 0;
        let video = (mask & 2) != 0;
        match (audio, video) {
            (true, true) => "Camera and Microphone",
            (true, false) => "Microphone",
            (false, true) => "Camera",
            _ => "Media Devices",
        }
    } else if (mask & (1 << 2)) != 0 {
        "Location"
    } else if (mask & (1 << 4)) != 0 {
        "Notifications"
    } else if (mask & (1 << 6)) != 0 {
        "Clipboard"
    } else {
        "Site Permission"
    }
}

pub fn origin_host(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return "This site".to_string();
    }
    let after = trimmed.split("://").nth(1).unwrap_or(trimmed);
    after.split('/').next().unwrap_or(after).to_string()
}

pub fn draw_hover_status_pill(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    rounded_web_frame: bool,
    status_text: &str,
) {
    let trimmed = status_text.trim();
    if trimmed.is_empty() || stage_rect.width < 180.0 || stage_rect.height < 80.0 {
        return;
    }
    let display: String = if trimmed.chars().count() > 72 {
        let mut s: String = trimmed.chars().take(71).collect();
        s.push('…');
        s
    } else {
        trimmed.to_string()
    };

    let inset_x = if rounded_web_frame { 10.0 } else { 6.0 };
    let inset_y = if rounded_web_frame { 10.0 } else { 6.0 };
    let max_w = (stage_rect.width * 0.58).clamp(140.0, 520.0);

    let area_resp = Area::new(Id::unique("hover_status_pill"))
        .order(Order::Foreground)
        .interactable(false)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(
            snap_px(ctx, stage_rect.x + inset_x),
            snap_px(ctx, stage_rect.y + stage_rect.height - inset_y),
        ))
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(7))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::symmetric(9, 4))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 95 } else { 26 }),
                });
            frame.show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(display)
                            .font(font_url(12.2))
                            .color(pal.text_secondary),
                    )
                    .truncate(),
                );
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 7.0);
}

pub fn draw_permission_prompt(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    prompt: &mut PendingPermission,
    actions: &mut Vec<UiAction>,
) {
    let w = 330.0_f32.min((stage_rect.width - 24.0).max(220.0));
    let pos = Pos2::new(
        snap_px(ctx, stage_rect.x + 14.0),
        snap_px(ctx, stage_rect.y + 12.0),
    );
    let perm_name = permission_label(prompt.permissions_mask, prompt.is_media);
    let host = origin_host(&prompt.origin_url);

    let area_resp = Area::new(Id::unique("cranium_permission_prompt"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 24,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 140 } else { 38 }),
                });
            frame.show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.horizontal(|ui| {
                    let (ic_r, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(
                        ic_r,
                        CornerRadius::same(7),
                        pal.accent.gamma_multiply(0.18),
                    );
                    draw_icon(ui.painter(), ic_r.center(), 14.0, IconKind::Shield, pal.accent);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{host} wants access"))
                                .font(font_semibold(13.0))
                                .color(pal.text_primary),
                        );
                        ui.label(
                            egui::RichText::new(format!("Requested permission: {perm_name}"))
                                .font(FontId::proportional(12.0))
                                .color(pal.text_secondary),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.checkbox(
                    &mut prompt.remember,
                    egui::RichText::new("Remember decision for this site")
                        .size(11.8)
                        .color(pal.text_secondary),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (allow_r, allow_resp) =
                            ui.allocate_exact_size(egui::vec2(84.0, 28.0), Sense::click());
                        ui.painter().rect_filled(
                            snap_rect(ctx, allow_r),
                            CornerRadius::same(7),
                            if allow_resp.hovered() {
                                pal.accent.gamma_multiply(0.88)
                            } else {
                                pal.accent
                            },
                        );
                        ui.painter().text(
                            allow_r.center(),
                            Align2::CENTER_CENTER,
                            "Allow",
                            font_medium(12.2),
                            Color32::WHITE,
                        );
                        if allow_resp.clicked() {
                            actions.push(UiAction::RespondPermission {
                                id: prompt.id,
                                allow: true,
                                is_media: prompt.is_media,
                                permissions_mask: prompt.permissions_mask,
                                origin: host.clone(),
                                remember: prompt.remember,
                            });
                        }

                        ui.add_space(6.0);
                        let (deny_r, deny_resp) =
                            ui.allocate_exact_size(egui::vec2(76.0, 28.0), Sense::click());
                        ui.painter().rect(
                            snap_rect(ctx, deny_r),
                            CornerRadius::same(7),
                            if deny_resp.hovered() { pal.hover_bg } else { pal.bg_container },
                            Stroke::new(1.0, pal.hairline),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            deny_r.center(),
                            Align2::CENTER_CENTER,
                            "Block",
                            font_medium(12.2),
                            pal.text_primary,
                        );
                        if deny_resp.clicked() {
                            actions.push(UiAction::RespondPermission {
                                id: prompt.id,
                                allow: false,
                                is_media: prompt.is_media,
                                permissions_mask: prompt.permissions_mask,
                                origin: host.clone(),
                                remember: prompt.remember,
                            });
                        }
                    });
                });
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 12.0);
}

pub fn draw_js_dialog_modal(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    dlg: &mut PendingJsDialog,
    actions: &mut Vec<UiAction>,
) {
    let w = 390.0_f32.min((stage_rect.width - 32.0).max(240.0));
    let pos = Pos2::new(
        snap_px(ctx, stage_rect.x + (stage_rect.width - w) * 0.5),
        snap_px(ctx, stage_rect.y + 52.0),
    );
    let host = origin_host(&dlg.origin_url);
    let heading = match dlg.kind {
        JsDialogKind::Alert => format!("{host} says"),
        JsDialogKind::Confirm => format!("Confirm from {host}"),
        JsDialogKind::Prompt => format!("Input required by {host}"),
        JsDialogKind::BeforeUnload => "Leave this page?".to_string(),
    };
    let ok_label = if dlg.kind == JsDialogKind::BeforeUnload {
        "Leave"
    } else {
        "OK"
    };
    let cancel_label = if dlg.kind == JsDialogKind::BeforeUnload {
        "Stay"
    } else {
        "Cancel"
    };

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        actions.push(UiAction::RespondJsDialog {
            id: dlg.id,
            success: false,
            input: String::new(),
        });
        return;
    }

    let area_resp = Area::new(Id::unique("cranium_js_dialog"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(13))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 165 } else { 48 }),
                });
            frame.show(ui, |ui| {
                ui.set_width(w - 32.0);
                ui.label(
                    egui::RichText::new(heading)
                        .font(font_semibold(14.0))
                        .color(pal.text_primary),
                );
                ui.add_space(6.0);
                if !dlg.message.is_empty() {
                    ui.label(
                        egui::RichText::new(&dlg.message)
                            .font(FontId::proportional(13.0))
                            .color(pal.text_secondary),
                    );
                }
                if dlg.kind == JsDialogKind::Prompt {
                    ui.add_space(10.0);
                    egui::Frame::NONE
                        .fill(pal.bg_container)
                        .corner_radius(CornerRadius::same(8))
                        .stroke(Stroke::new(1.0, pal.hairline))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut dlg.input_buf)
                                    .frame(egui::Frame::NONE)
                                    .desired_width(ui.available_width())
                                    .font(FontId::proportional(13.0)),
                            );
                            if ctx.input(|i| i.key_pressed(Key::Enter)) && resp.lost_focus() {
                                actions.push(UiAction::RespondJsDialog {
                                    id: dlg.id,
                                    success: true,
                                    input: dlg.input_buf.clone(),
                                });
                            }
                        });
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (ok_r, ok_resp) =
                            ui.allocate_exact_size(egui::vec2(78.0, 29.0), Sense::click());
                        ui.painter().rect_filled(
                            snap_rect(ctx, ok_r),
                            CornerRadius::same(7),
                            if ok_resp.hovered() {
                                pal.accent.gamma_multiply(0.88)
                            } else {
                                pal.accent
                            },
                        );
                        ui.painter().text(
                            ok_r.center(),
                            Align2::CENTER_CENTER,
                            ok_label,
                            font_medium(12.5),
                            Color32::WHITE,
                        );
                        if ok_resp.clicked()
                            || (dlg.kind != JsDialogKind::Prompt
                                && ctx.input(|i| i.key_pressed(Key::Enter)))
                        {
                            actions.push(UiAction::RespondJsDialog {
                                id: dlg.id,
                                success: true,
                                input: dlg.input_buf.clone(),
                            });
                        }

                        if dlg.kind != JsDialogKind::Alert {
                            ui.add_space(8.0);
                            let (can_r, can_resp) =
                                ui.allocate_exact_size(egui::vec2(78.0, 29.0), Sense::click());
                            ui.painter().rect(
                                snap_rect(ctx, can_r),
                                CornerRadius::same(7),
                                if can_resp.hovered() { pal.hover_bg } else { pal.bg_container },
                                Stroke::new(1.0, pal.hairline),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                can_r.center(),
                                Align2::CENTER_CENTER,
                                cancel_label,
                                font_medium(12.5),
                                pal.text_primary,
                            );
                            if can_resp.clicked() {
                                actions.push(UiAction::RespondJsDialog {
                                    id: dlg.id,
                                    success: false,
                                    input: String::new(),
                                });
                            }
                        }
                    });
                });
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 13.0);
}

pub fn draw_load_error_page(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    rounded_web_frame: bool,
    tab: &Tab,
    err: &TabLoadError,
    actions: &mut Vec<UiAction>,
) {
    let corner_u8 = if rounded_web_frame {
        cranium_core::PANE_RADIUS as u8
    } else {
        0
    };
    let page_rect = Rect::from_min_size(
        Pos2::new(stage_rect.x, stage_rect.y),
        egui::vec2(stage_rect.width.max(120.0), stage_rect.height.max(120.0)),
    );
    let host = origin_host(&err.failed_url);
    let headline = match err.error_code {
        -105 => "This site can't be reached",
        -106 => "You are offline",
        -102 => "Connection refused",
        -118 => "Connection timed out",
        -299..=-200 => "Your connection is not private",
        _ => "Unable to load this page",
    };

    Area::new(Id::unique(("cranium_load_error_page", &tab.id)))
        .order(Order::Middle)
        .fixed_pos(page_rect.min)
        .show(ctx, |ui| {
            let (full_r, _) = ui.allocate_exact_size(page_rect.size(), Sense::hover());
            let bg = if pal.is_dark {
                Color32::from_rgb(0x16, 0x17, 0x1A)
            } else {
                Color32::from_rgb(0xFA, 0xFB, 0xFD)
            };
            ui.painter()
                .rect_filled(full_r, CornerRadius::same(corner_u8), bg);

            let card_w = 430.0_f32.min((page_rect.width() - 40.0).max(220.0));
            let card_pos = Pos2::new(
                snap_px(ctx, full_r.center().x - card_w * 0.5),
                snap_px(ctx, full_r.top() + (full_r.height() * 0.24).max(40.0)),
            );
            let mut cui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_size(card_pos, egui::vec2(card_w, 240.0)))
                    .layout(Layout::top_down(Align::LEFT)),
            );

            let (ic_r, _) = cui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
            cui.painter()
                .rect_filled(ic_r, CornerRadius::same(10), pal.bg_container_high);
            draw_icon(
                cui.painter(),
                ic_r.center(),
                18.0,
                IconKind::Warning,
                pal.text_secondary,
            );
            cui.add_space(12.0);
            cui.label(
                egui::RichText::new(headline)
                    .font(font_semibold(20.0))
                    .color(pal.text_primary),
            );
            cui.add_space(6.0);
            let detail = if err.error_text.is_empty() {
                format!("{host} could not be loaded (error {}).", err.error_code)
            } else {
                format!("{host} returned {} (error {}).", err.error_text, err.error_code)
            };
            cui.label(
                egui::RichText::new(detail)
                    .font(FontId::proportional(13.2))
                    .color(pal.text_secondary),
            );
            cui.add_space(16.0);
            cui.horizontal(|ui| {
                let (rl_r, rl_resp) =
                    ui.allocate_exact_size(egui::vec2(108.0, 32.0), Sense::click());
                ui.painter().rect_filled(
                    snap_rect(ctx, rl_r),
                    CornerRadius::same(8),
                    if rl_resp.hovered() {
                        pal.accent.gamma_multiply(0.88)
                    } else {
                        pal.accent
                    },
                );
                ui.painter().text(
                    rl_r.center(),
                    Align2::CENTER_CENTER,
                    "Try Again",
                    font_medium(12.8),
                    Color32::WHITE,
                );
                if rl_resp.clicked() {
                    actions.push(UiAction::ReloadPane {
                        tab_id: tab.id.clone(),
                        hard: true,
                    });
                }

                ui.add_space(8.0);
                let (sr_r, sr_resp) =
                    ui.allocate_exact_size(egui::vec2(140.0, 32.0), Sense::click());
                ui.painter().rect(
                    snap_rect(ctx, sr_r),
                    CornerRadius::same(8),
                    if sr_resp.hovered() {
                        pal.bg_container_high
                    } else {
                        pal.bg_container
                    },
                    Stroke::new(1.0, pal.hairline),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    sr_r.center(),
                    Align2::CENTER_CENTER,
                    "Search Instead",
                    font_medium(12.8),
                    pal.text_primary,
                );
                if sr_resp.clicked() {
                    actions.push(UiAction::Navigate {
                        input: host,
                        tab_id: Some(tab.id.clone()),
                    });
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::{origin_host, permission_label};

    #[test]
    fn origin_host_extracts_clean_domain() {
        assert_eq!(origin_host("https://meet.google.com/abc-def"), "meet.google.com");
        assert_eq!(origin_host("http://localhost:3000/app"), "localhost:3000");
        assert_eq!(origin_host("  "), "This site");
    }

    #[test]
    fn permission_label_maps_media_and_site_masks() {
        assert_eq!(permission_label(1, true), "Microphone");
        assert_eq!(permission_label(2, true), "Camera");
        assert_eq!(permission_label(3, true), "Camera and Microphone");
        assert_eq!(permission_label(1 << 2, false), "Location");
        assert_eq!(permission_label(1 << 4, false), "Notifications");
        assert_eq!(permission_label(1 << 6, false), "Clipboard");
    }
}
