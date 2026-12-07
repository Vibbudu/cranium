use std::f32::consts::TAU;

use cranium_core::{now_ms, DownloadItem, DownloadState, OverlayKind, Rect as CoreRect, SidebarSide};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Layout, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind,
};

use crate::ui::actions::UiAction;
use crate::ui::controls::draw_dh_progress_bar;
use crate::ui::icons::{draw_icon, icon_button, IconKind};
use crate::ui::theme::CraniumPalette;

fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < units.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", units[idx])
    }
}

fn format_relative_age(started_ms: u64, current_ms: u64) -> String {
    let diff_s = current_ms.saturating_sub(started_ms) / 1000;
    if diff_s < 10 {
        "Just now".to_string()
    } else if diff_s < 60 {
        format!("{diff_s}s ago")
    } else if diff_s < 3600 {
        format!("{}m ago", diff_s / 60)
    } else if diff_s < 86400 {
        format!("{}h ago", diff_s / 3600)
    } else {
        format!("{}d ago", diff_s / 86400)
    }
}

#[allow(dead_code)]
pub fn draw_progress_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    progress: f32,
    color: Color32,
    track: Color32,
) {
    painter.circle_stroke(center, radius, Stroke::new(2.2, track));
    let segs = 32;
    let end = (progress.clamp(0.0, 1.0) * segs as f32).round() as usize;
    if end > 0 {
        let mut pts = Vec::with_capacity(end + 1);
        for i in 0..=end {
            let angle = -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * TAU;
            pts.push(Pos2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            ));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.2, color)));
    }
}

pub fn draw_downloads_popover(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    downloads: &[DownloadItem],
    use_top_bar: bool,
    sidebar_side: SidebarSide,
    actions: &mut Vec<UiAction>,
) {
    let screen = ctx.viewport_rect();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    // Anchor strictly above Bottom Utility Dock (`bottom-14 left-3`) in Sidebar mode, or below Top Bar when collapsed
    let pop_w = 320.0;
    let row_pitch = 62.0_f32;
    let visible_rows = downloads.len().clamp(1, 5);
    let content_h = if downloads.is_empty() {
        118.0
    } else {
        56.0 + (visible_rows as f32) * (row_pitch + 6.0) + 12.0
    };
    let pop_x = if !use_top_bar && sidebar_side == SidebarSide::Left {
        12.0
    } else {
        (screen.width() - pop_w - 16.0).max(14.0)
    };
    let pop_y = if use_top_bar {
        46.0
    } else {
        (screen.height() - content_h - 56.0).max(40.0)
    };

    let open_t = crate::ui::theme::box_open_t(ctx, "downloads", true);
    let anchor_slide = if use_top_bar {
        (1.0 - open_t) * -7.0
    } else {
        (1.0 - open_t) * 7.0
    };
    let cur_ms = now_ms();

    let area_resp = Area::new(Id::unique("dl_popover"))
        .fixed_pos(Pos2::new(pop_x.round(), (pop_y + anchor_slide).round()))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.0, pal.border_variant))
                .inner_margin(egui::Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 28,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 150 } else { 36 },
                    ),
                });

            frame.show(ui, |ui| {
                ui.set_width(pop_w - 32.0);
                ui.horizontal(|ui| {
                    draw_icon(
                        ui.painter(),
                        ui.cursor().min + egui::vec2(8.0, 10.0),
                        15.0,
                        IconKind::Download,
                        Color32::from_rgb(0xFF, 0x5A, 0x1F),
                    );
                    ui.add_space(20.0);
                    ui.label(
                        egui::RichText::new("Downloads")
                            .font(crate::ui::theme::font_semibold(14.0))
                            .color(pal.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            "dl_close",
                            IconKind::Close,
                            22.0,
                            pal.text_secondary,
                            pal.bg_container_high,
                            true,
                            "Close",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                        }
                        {
                            let (full_r, full_resp) =
                                ui.allocate_exact_size(egui::vec2(64.0, 22.0), Sense::click());
                            ui.painter().rect(
                                full_r,
                                CornerRadius::same(6),
                                if full_resp.hovered() {
                                    pal.bg_container_high
                                } else {
                                    pal.bg_container
                                },
                                Stroke::new(1.0, pal.border_variant),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                full_r.center(),
                                Align2::CENTER_CENTER,
                                "Show all",
                                crate::ui::theme::font_medium(11.0),
                                pal.text_primary,
                            );
                            if full_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if full_resp.clicked() {
                                actions.push(UiAction::SetOverlay(OverlayKind::None));
                                actions.push(UiAction::OpenInternalTab {
                                    url: "cranium://downloads".to_string(),
                                    title: "Downloads".to_string(),
                                });
                            }
                            full_resp.on_hover_text("Open full Downloads page (Ctrl+J)");
                        }
                        if !downloads.is_empty() {
                            let (clr_r, clr_resp) =
                                ui.allocate_exact_size(egui::vec2(68.0, 22.0), Sense::click());
                            ui.painter().rect(
                                clr_r,
                                CornerRadius::same(6),
                                if clr_resp.hovered() {
                                    pal.bg_container_high
                                } else {
                                    pal.bg_container
                                },
                                Stroke::new(1.0, pal.border_variant),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                clr_r.center(),
                                Align2::CENTER_CENTER,
                                "Clear Done",
                                crate::ui::theme::font_medium(11.0),
                                pal.text_secondary,
                            );
                            if clr_resp.clicked() {
                                actions.push(UiAction::ClearCompletedDownloads);
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                let sep_r = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 1.0));
                ui.allocate_space(egui::vec2(ui.available_width(), 6.0));
                ui.painter().rect_filled(sep_r, CornerRadius::ZERO, pal.border_variant);

                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    if downloads.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No recent downloads")
                                    .font(crate::ui::theme::font_medium(13.0))
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new("Files you download appear here cleanly")
                                    .font(FontId::proportional(11.5))
                                    .color(pal.text_tertiary),
                            );
                        });
                        ui.add_space(14.0);
                    } else {
                        for d in downloads {
                            let is_active = d.state == DownloadState::Progressing;
                            let h = if is_active { 66.0 } else { 52.0 };
                            let (row_r, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), h),
                                Sense::click(),
                            );
                            let hovered = resp.hovered()
                                || ui.ctx().pointer_latest_pos().map(|p| row_r.contains(p)).unwrap_or(false);
                            let row_fill = if is_active {
                                pal.bg_container
                            } else if hovered {
                                pal.bg_container
                            } else {
                                Color32::TRANSPARENT
                            };
                            let row_stroke = if is_active {
                                Stroke::new(1.0, pal.border_variant)
                            } else {
                                Stroke::NONE
                            };
                            ui.painter().rect(
                                row_r,
                                CornerRadius::same(10),
                                row_fill,
                                row_stroke,
                                StrokeKind::Inside,
                            );

                            if is_active {
                                let pct_val = if d.total_bytes > 0 {
                                    (d.received_bytes as f32 / d.total_bytes as f32).clamp(0.0, 1.0)
                                } else {
                                    0.15
                                };
                                let pct_num = (pct_val * 100.0).round() as u32;
                                let top_y = row_r.top() + 14.0;
                                let name_clip = Rect::from_min_max(
                                    Pos2::new(row_r.left() + 10.0, row_r.top() + 4.0),
                                    Pos2::new(row_r.right() - 88.0, top_y + 10.0),
                                );
                                ui.painter().with_clip_rect(name_clip).text(
                                    Pos2::new(row_r.left() + 10.0, top_y),
                                    Align2::LEFT_CENTER,
                                    &d.filename,
                                    crate::ui::theme::font_medium(13.0),
                                    pal.text_primary,
                                );
                                ui.painter().text(
                                    Pos2::new(row_r.right() - 56.0, top_y),
                                    Align2::RIGHT_CENTER,
                                    format!("{pct_num}%"),
                                    crate::ui::theme::font_mono(11.0),
                                    Color32::from_rgb(0xFF, 0x5A, 0x1F),
                                );

                                // 6px pill track (`h-1.5 rounded-full bg-surface-container-highest`)
                                let bar_r = Rect::from_min_size(
                                    Pos2::new(row_r.left() + 10.0, row_r.center().y + 1.0),
                                    egui::vec2((row_r.width() - 68.0).max(40.0), 6.0),
                                );
                                draw_dh_progress_bar(
                                    ui.painter(),
                                    bar_r,
                                    pct_val,
                                    Color32::from_rgb(0xFF, 0x5A, 0x1F),
                                    pal.bg_container_highest,
                                );

                                let sub = format!(
                                    "{} of {}",
                                    format_bytes(d.received_bytes),
                                    format_bytes(d.total_bytes)
                                );
                                ui.painter().text(
                                    Pos2::new(row_r.left() + 10.0, row_r.bottom() - 12.0),
                                    Align2::LEFT_CENTER,
                                    sub,
                                    crate::ui::theme::font_medium(11.0),
                                    pal.text_secondary,
                                );
                            } else {
                                let (ic_kind, ic_col) = match d.state {
                                    DownloadState::Completed => {
                                        (IconKind::Check, Color32::from_rgb(0x65, 0xA3, 0x0D))
                                    }
                                    _ => (IconKind::Warning, Color32::from_rgb(229, 72, 77)),
                                };
                                draw_icon(
                                    ui.painter(),
                                    Pos2::new(row_r.left() + 18.0, row_r.center().y),
                                    16.0,
                                    ic_kind,
                                    ic_col,
                                );

                                let text_left = row_r.left() + 36.0;
                                let text_right = row_r.right() - 36.0;
                                let name_clip = Rect::from_min_max(
                                    Pos2::new(text_left, row_r.top() + 4.0),
                                    Pos2::new(text_right.max(text_left + 40.0), row_r.center().y + 2.0),
                                );
                                ui.painter().with_clip_rect(name_clip).text(
                                    Pos2::new(text_left, row_r.center().y - 7.0),
                                    Align2::LEFT_CENTER,
                                    &d.filename,
                                    crate::ui::theme::font_medium(13.0),
                                    pal.text_primary,
                                );
                                let sub = match d.state {
                                    DownloadState::Completed => format!(
                                        "{} · Done · {}",
                                        format_bytes(d.total_bytes.max(d.received_bytes)),
                                        format_relative_age(d.started_ms, cur_ms)
                                    ),
                                    DownloadState::Cancelled => "Cancelled".to_string(),
                                    _ => "Interrupted".to_string(),
                                };
                                ui.painter().with_clip_rect(row_r).text(
                                    Pos2::new(text_left, row_r.center().y + 9.0),
                                    Align2::LEFT_CENTER,
                                    sub,
                                    crate::ui::theme::font_medium(11.0),
                                    pal.text_secondary,
                                );
                            }

                            // Trailing action buttons
                            let mut act_x = row_r.right() - 18.0;
                            if d.state == DownloadState::Completed {
                                let exp_r = Rect::from_center_size(
                                    Pos2::new(act_x, row_r.center().y),
                                    egui::vec2(26.0, 26.0),
                                );
                                let er = ui.interact(
                                    exp_r,
                                    ui.scope_id().with(("dl_show", &d.id)),
                                    Sense::click(),
                                );
                                if er.hovered() {
                                    ui.painter().rect_filled(
                                        exp_r,
                                        CornerRadius::same(6),
                                        pal.bg_container_high,
                                    );
                                }
                                draw_icon(
                                    ui.painter(),
                                    exp_r.center(),
                                    15.0,
                                    IconKind::Explorer,
                                    pal.text_secondary,
                                );
                                if er.clicked() || resp.clicked() {
                                    actions.push(UiAction::ShowInExplorer(d.save_path.clone()));
                                }
                                er.on_hover_text("Open folder");
                            } else if d.state == DownloadState::Progressing {
                                let cancel_r = Rect::from_center_size(
                                    Pos2::new(act_x, row_r.center().y),
                                    egui::vec2(22.0, 22.0),
                                );
                                let cr = ui.interact(
                                    cancel_r,
                                    ui.scope_id().with(("dl_cancel", &d.id)),
                                    Sense::click(),
                                );
                                if cr.hovered() {
                                    ui.painter().rect_filled(
                                        cancel_r,
                                        CornerRadius::same(6),
                                        pal.bg_container_high,
                                    );
                                }
                                draw_icon(
                                    ui.painter(),
                                    cancel_r.center(),
                                    13.0,
                                    IconKind::Close,
                                    pal.text_secondary,
                                );
                                if cr.clicked() {
                                    actions.push(UiAction::ControlDownload {
                                        cef_id: d.cef_id,
                                        action: "cancel".to_string(),
                                    });
                                }
                                act_x -= 24.0;
                                let pr_r = Rect::from_center_size(
                                    Pos2::new(act_x, row_r.center().y),
                                    egui::vec2(22.0, 22.0),
                                );
                                let pr = ui.interact(
                                    pr_r,
                                    ui.scope_id().with(("dl_pr", &d.id)),
                                    Sense::click(),
                                );
                                if pr.hovered() {
                                    ui.painter().rect_filled(
                                        pr_r,
                                        CornerRadius::same(6),
                                        pal.bg_container_high,
                                    );
                                }
                                draw_icon(
                                    ui.painter(),
                                    pr_r.center(),
                                    13.0,
                                    if d.is_paused { IconKind::Play } else { IconKind::Pause },
                                    pal.text_secondary,
                                );
                                if pr.clicked() {
                                    actions.push(UiAction::ControlDownload {
                                        cef_id: d.cef_id,
                                        action: if d.is_paused {
                                            "resume".to_string()
                                        } else {
                                            "pause".to_string()
                                        },
                                    });
                                }
                            }
                            ui.add_space(4.0);
                        }
                    }
                });
            });
        });
    let pop_rect = area_resp.response.rect;
    crate::ui::record_overlay_cutout(ctx, pop_rect, 13.0);
    if crate::ui::should_dismiss_outside(ctx, "downloads", pop_rect) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
    }
}

/// Native Cranium-styled full-tab `cranium://downloads` page rendered directly in `stage_rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_downloads_full_page(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    rounded_web_frame: bool,
    downloads: &[DownloadItem],
    search_query: &mut String,
    actions: &mut Vec<UiAction>,
) {
    let screen = ctx.viewport_rect();
    let corner_u8 = if rounded_web_frame {
        cranium_core::PANE_RADIUS as u8
    } else {
        0
    };
    let page_rect = if stage_rect.width > 300.0 && stage_rect.height > 200.0 {
        Rect::from_min_size(
            Pos2::new(stage_rect.x, stage_rect.y),
            egui::vec2(stage_rect.width, stage_rect.height),
        )
    } else {
        screen.shrink2(egui::vec2(8.0, 8.0))
    };

    let (page_bg, toolbar_bg, card_bg, search_bg, hairline, text_primary, text_secondary, accent, hover_bg) =
        if pal.is_dark {
            (
                Color32::from_rgb(0x1F, 0x1F, 0x1F),
                Color32::from_rgb(0x1F, 0x1F, 0x1F),
                Color32::from_rgb(0x28, 0x28, 0x28),
                Color32::from_rgb(0x16, 0x17, 0x19),
                Color32::from_rgba_unmultiplied(0xE3, 0xE3, 0xE3, 24),
                Color32::from_rgb(0xE3, 0xE3, 0xE3),
                Color32::from_rgb(0xC4, 0xC7, 0xC4),
                Color32::from_rgb(0x90, 0xB1, 0xFF),
                Color32::from_rgba_unmultiplied(0xDE, 0xE1, 0xFF, 16),
            )
        } else {
            (
                Color32::from_rgb(0xF8, 0xF9, 0xFA),
                Color32::WHITE,
                Color32::WHITE,
                Color32::from_rgb(0xF1, 0xF3, 0xF4),
                Color32::from_rgb(0xDA, 0xDC, 0xE0),
                Color32::from_rgb(0x1F, 0x1F, 0x1F),
                Color32::from_rgb(0x5F, 0x63, 0x68),
                Color32::from_rgb(0x35, 0x51, 0xD2),
                Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 12),
            )
        };

    let cur_ms = now_ms();
    Area::new(Id::unique("chrome_downloads_page"))
        .fixed_pos(page_rect.left_top())
        .order(Order::Middle)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(page_bg)
                .corner_radius(CornerRadius::same(corner_u8))
                .stroke(Stroke::new(1.0, pal.border_variant))
                .inner_margin(egui::Margin::ZERO);
            frame.show(ui, |ui| {
                ui.set_min_size(page_rect.size());
                ui.set_max_size(page_rect.size());
                let full_r = Rect::from_min_size(ui.cursor().min, page_rect.size());
                ui.allocate_space(page_rect.size());

                // 56px Chromium cr-toolbar header
                let hdr_r = Rect::from_min_size(full_r.min, egui::vec2(full_r.width(), 56.0));
                ui.painter().rect_filled(
                    hdr_r,
                    CornerRadius {
                        nw: corner_u8,
                        ne: corner_u8,
                        sw: 0,
                        se: 0,
                    },
                    toolbar_bg,
                );
                ui.painter().line_segment(
                    [hdr_r.left_bottom(), hdr_r.right_bottom()],
                    Stroke::new(1.0, hairline),
                );
                draw_icon(
                    ui.painter(),
                    Pos2::new(hdr_r.left() + 26.0, hdr_r.center().y),
                    19.0,
                    IconKind::Download,
                    accent,
                );
                ui.painter().text(
                    Pos2::new(hdr_r.left() + 46.0, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    "Downloads",
                    crate::ui::theme::font_medium(19.0),
                    text_primary,
                );

                // Centered search pill
                let search_w = (hdr_r.width() - 360.0).clamp(150.0, 620.0);
                let search_r = Rect::from_center_size(
                    Pos2::new(hdr_r.center().x, hdr_r.center().y),
                    egui::vec2(search_w, 38.0),
                );
                ui.painter()
                    .rect_filled(search_r, CornerRadius::same(19), search_bg);
                let mut s_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(search_r.shrink2(egui::vec2(14.0, 4.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                s_ui.spacing_mut().item_spacing.x = 10.0;
                let (sic_r, _) = s_ui.allocate_exact_size(egui::vec2(16.0, 20.0), Sense::hover());
                draw_icon(s_ui.painter(), sic_r.center(), 15.0, IconKind::Search, text_secondary);
                let clear_w = if search_query.is_empty() { 0.0 } else { 24.0 };
                let edit_w = (s_ui.available_width() - clear_w - 4.0).max(60.0);
                s_ui.add(
                    egui::TextEdit::singleline(search_query)
                        .id(Id::unique("chrome_downloads_search"))
                        .frame(egui::Frame::NONE)
                        .font(FontId::proportional(13.5))
                        .text_color(text_primary)
                        .desired_width(edit_w)
                        .hint_text(
                            egui::RichText::new("Search downloads")
                                .font(FontId::proportional(13.5))
                                .color(text_secondary),
                        ),
                );
                if !search_query.is_empty()
                    && icon_button(
                        &mut s_ui,
                        "chrome_dl_clr_q",
                        IconKind::Close,
                        22.0,
                        text_secondary,
                        hover_bg,
                        true,
                        "Clear search",
                    )
                    .clicked()
                {
                    search_query.clear();
                }

                // Right toolbar buttons: Open folder + Clear completed
                let mut right_x = hdr_r.right() - 18.0;
                if !downloads.is_empty() {
                    let clr_r = Rect::from_min_max(
                        Pos2::new(right_x - 104.0, hdr_r.center().y - 15.0),
                        Pos2::new(right_x, hdr_r.center().y + 15.0),
                    );
                    let clr_resp =
                        ui.interact(clr_r, ui.scope_id().with("dl_full_clear"), Sense::click());
                    ui.painter().rect(
                        clr_r,
                        CornerRadius::same(15),
                        if clr_resp.hovered() { hover_bg } else { Color32::TRANSPARENT },
                        Stroke::new(1.0, hairline),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        clr_r.center(),
                        Align2::CENTER_CENTER,
                        "Clear all",
                        crate::ui::theme::font_medium(12.0),
                        accent,
                    );
                    if clr_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if clr_resp.clicked() {
                        actions.push(UiAction::ClearCompletedDownloads);
                    }
                    right_x -= 112.0;
                }
                let fld_r = Rect::from_min_max(
                    Pos2::new(right_x - 106.0, hdr_r.center().y - 15.0),
                    Pos2::new(right_x, hdr_r.center().y + 15.0),
                );
                let fld_resp =
                    ui.interact(fld_r, ui.scope_id().with("dl_full_folder"), Sense::click());
                ui.painter().rect(
                    fld_r,
                    CornerRadius::same(15),
                    if fld_resp.hovered() { hover_bg } else { Color32::TRANSPARENT },
                    Stroke::new(1.0, hairline),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    fld_r.center(),
                    Align2::CENTER_CENTER,
                    "Open folder",
                    crate::ui::theme::font_medium(12.0),
                    text_primary,
                );
                if fld_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if fld_resp.clicked() {
                    actions.push(UiAction::OpenDownloadFolder);
                }

                // Centered 680px column
                let col_w = (full_r.width() - 48.0).clamp(280.0, 680.0);
                let col_x = full_r.left() + (full_r.width() - col_w) * 0.5;
                let main_r = Rect::from_min_max(
                    Pos2::new(col_x, hdr_r.bottom() + 14.0),
                    Pos2::new(col_x + col_w, full_r.bottom() - 12.0),
                );
                let mut main_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(main_r)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                let q = search_query.trim().to_ascii_lowercase();
                let filtered: Vec<&DownloadItem> = downloads
                    .iter()
                    .filter(|d| {
                        q.is_empty()
                            || d.filename.to_ascii_lowercase().contains(&q)
                            || d.url.to_ascii_lowercase().contains(&q)
                    })
                    .collect();

                egui::ScrollArea::vertical()
                    .id_salt("chrome_downloads_scroll")
                    .max_height(main_r.height())
                    .show(&mut main_ui, |ui| {
                        ui.set_width(col_w);
                        if filtered.is_empty() {
                            ui.add_space(64.0);
                            ui.vertical_centered(|ui| {
                                let (ic_r, _) =
                                    ui.allocate_exact_size(egui::vec2(44.0, 44.0), Sense::hover());
                                draw_icon(
                                    ui.painter(),
                                    ic_r.center(),
                                    32.0,
                                    IconKind::Download,
                                    text_secondary,
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new(if downloads.is_empty() {
                                        "Files you download appear here"
                                    } else {
                                        "No matching downloads"
                                    })
                                    .font(crate::ui::theme::font_medium(15.0))
                                    .color(text_primary),
                                );
                            });
                        } else {
                            for d in filtered {
                                let is_active = d.state == DownloadState::Progressing;
                                egui::Frame::NONE
                                    .fill(card_bg)
                                    .corner_radius(CornerRadius::same(10))
                                    .stroke(Stroke::new(1.0, hairline))
                                    .inner_margin(egui::Margin::symmetric(18, 14))
                                    .show(ui, |ui| {
                                        ui.set_width(col_w - 36.0);
                                        ui.horizontal(|ui| {
                                            let (ic_r, _) = ui.allocate_exact_size(
                                                egui::vec2(36.0, 36.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                ic_r,
                                                CornerRadius::same(8),
                                                search_bg,
                                            );
                                            draw_icon(
                                                ui.painter(),
                                                ic_r.center(),
                                                18.0,
                                                IconKind::Download,
                                                if is_active { accent } else { text_secondary },
                                            );
                                            ui.add_space(10.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    egui::RichText::new(&d.filename)
                                                        .font(crate::ui::theme::font_medium(13.5))
                                                        .color(text_primary),
                                                );
                                                let meta = match d.state {
                                                    DownloadState::Progressing => {
                                                        if d.total_bytes > 0 {
                                                            format!(
                                                                "{} / {}{}",
                                                                format_bytes(d.received_bytes),
                                                                format_bytes(d.total_bytes),
                                                                if d.is_paused { " · Paused" } else { "" }
                                                            )
                                                        } else {
                                                            format_bytes(d.received_bytes)
                                                        }
                                                    }
                                                    DownloadState::Completed => format!(
                                                        "{} · {}",
                                                        format_bytes(d.received_bytes.max(d.total_bytes)),
                                                        format_relative_age(d.started_ms, cur_ms)
                                                    ),
                                                    DownloadState::Cancelled => "Cancelled".to_string(),
                                                    DownloadState::Interrupted => "Failed".to_string(),
                                                };
                                                ui.label(
                                                    egui::RichText::new(meta)
                                                        .font(FontId::proportional(11.8))
                                                        .color(text_secondary),
                                                );
                                                if !d.url.is_empty() {
                                                    ui.label(
                                                        egui::RichText::new(&d.url)
                                                            .font(FontId::proportional(11.2))
                                                            .color(text_secondary),
                                                    );
                                                }
                                            });
                                        });
                                        if is_active {
                                            ui.add_space(8.0);
                                            let pct = if d.total_bytes > 0 {
                                                (d.received_bytes as f32 / d.total_bytes as f32)
                                                    .clamp(0.0, 1.0)
                                            } else {
                                                0.18
                                            };
                                            let (bar_r, _) = ui.allocate_exact_size(
                                                egui::vec2(ui.available_width(), 6.0),
                                                Sense::hover(),
                                            );
                                            draw_dh_progress_bar(ui.painter(), bar_r, pct, accent, search_bg);
                                        }
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if d.state == DownloadState::Completed
                                                && !d.save_path.is_empty()
                                            {
                                                let (btn_r, resp) = ui.allocate_exact_size(
                                                    egui::vec2(114.0, 28.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect(
                                                    btn_r,
                                                    CornerRadius::same(14),
                                                    if resp.hovered() {
                                                        hover_bg
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    },
                                                    Stroke::new(1.0, hairline),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    btn_r.center(),
                                                    Align2::CENTER_CENTER,
                                                    "Show in folder",
                                                    crate::ui::theme::font_medium(12.0),
                                                    accent,
                                                );
                                                if resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if resp.clicked() {
                                                    actions.push(UiAction::ShowInExplorer(
                                                        d.save_path.clone(),
                                                    ));
                                                }
                                            } else if is_active {
                                                let pr_label =
                                                    if d.is_paused { "Resume" } else { "Pause" };
                                                let (pr_r, pr_resp) = ui.allocate_exact_size(
                                                    egui::vec2(78.0, 28.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect(
                                                    pr_r,
                                                    CornerRadius::same(14),
                                                    if pr_resp.hovered() {
                                                        hover_bg
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    },
                                                    Stroke::new(1.0, hairline),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    pr_r.center(),
                                                    Align2::CENTER_CENTER,
                                                    pr_label,
                                                    crate::ui::theme::font_medium(12.0),
                                                    accent,
                                                );
                                                if pr_resp.clicked() {
                                                    actions.push(UiAction::ControlDownload {
                                                        cef_id: d.cef_id,
                                                        action: if d.is_paused {
                                                            "resume".to_string()
                                                        } else {
                                                            "pause".to_string()
                                                        },
                                                    });
                                                }
                                                let (cn_r, cn_resp) = ui.allocate_exact_size(
                                                    egui::vec2(74.0, 28.0),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect(
                                                    cn_r,
                                                    CornerRadius::same(14),
                                                    if cn_resp.hovered() {
                                                        hover_bg
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    },
                                                    Stroke::new(1.0, hairline),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    cn_r.center(),
                                                    Align2::CENTER_CENTER,
                                                    "Cancel",
                                                    crate::ui::theme::font_medium(12.0),
                                                    text_secondary,
                                                );
                                                if cn_resp.clicked() {
                                                    actions.push(UiAction::ControlDownload {
                                                        cef_id: d.cef_id,
                                                        action: "cancel".to_string(),
                                                    });
                                                }
                                            }
                                        });
                                    });
                                ui.add_space(10.0);
                            }
                        }
                    });
            });
        });
}
