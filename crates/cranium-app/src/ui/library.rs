use cranium_core::{now_ms, BookmarkEntry, HistoryEntry, LibraryTab, OverlayKind, Rect as CoreRect, TabSection};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind,
};

use crate::favicons::FaviconCache;
use crate::ui::actions::UiAction;
use crate::ui::controls::dh_segmented;
use crate::ui::icons::{draw_favicon_or_fallback, draw_icon, icon_button, IconKind};
use crate::ui::theme::CraniumPalette;

pub struct LibraryUiState {
    pub query: String,
}

impl Default for LibraryUiState {
    fn default() -> Self {
        Self {
            query: String::new(),
        }
    }
}

fn short_host(url: &str) -> &str {
    let no_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = no_scheme.split('/').next().unwrap_or(no_scheme);
    host.strip_prefix("www.").unwrap_or(host)
}

fn format_age(ts_ms: u64, cur_ms: u64) -> String {
    let diff = cur_ms.saturating_sub(ts_ms) / 1000;
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_library_overlay(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    tab: LibraryTab,
    bookmarks: &[BookmarkEntry],
    history: &[HistoryEntry],
    favicons: &mut FaviconCache,
    state: &mut LibraryUiState,
    actions: &mut Vec<UiAction>,
) {
    let screen = ctx.viewport_rect();
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    let open_t = crate::ui::theme::box_open_t(ctx, "library", true);
    let modal_w = 740.0_f32.min(screen.width() - 40.0);
    let modal_h = 560.0_f32.min(screen.height() - 56.0);
    let pos = Pos2::new(
        ((screen.width() - modal_w) * 0.5).round(),
        ((screen.height() - modal_h) * 0.5 + (1.0 - open_t) * 8.0).round(),
    );
    let cur_ms = now_ms();

    let win_bg = pal.bg_sidebar;
    let well_bg = pal.bg_container;

    let area_resp = Area::new(Id::unique("lib_modal"))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(win_bg)
                .corner_radius(CornerRadius::same(14))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::same(18))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 136 } else { 40 },
                    ),
                });

            frame.show(ui, |ui| {
                ui.set_min_size(egui::vec2(modal_w - 36.0, modal_h - 36.0));
                ui.set_max_size(egui::vec2(modal_w - 36.0, modal_h - 36.0));

                // Header bar with Segmented Switcher + Clear actions + Close
                ui.horizontal(|ui| {
                    if let Some(picked) = dh_segmented(
                        ui,
                        "lib_tab_seg",
                        &[
                            (LibraryTab::History, "History"),
                            (LibraryTab::Bookmarks, "Bookmarks"),
                        ],
                        tab,
                        pal,
                    ) {
                        actions.push(UiAction::SetOverlay(OverlayKind::Library(picked)));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            "lib_close",
                            IconKind::Close,
                            24.0,
                            pal.text_secondary,
                            pal.hover_bg,
                            true,
                            "Close (Esc)",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                        }
                        if tab == LibraryTab::History && !history.is_empty() {
                            if ui.button("Clear All").clicked() {
                                actions.push(UiAction::ClearHistoryRange(0));
                            }
                            if ui.button("Clear Last Hour").clicked() {
                                let cutoff = now_ms() as i64 - 3_600_000;
                                actions.push(UiAction::ClearHistoryRange(cutoff));
                            }
                        }
                    });
                });

                ui.add_space(12.0);

                // Sunk Search Well with Lucide Search icon
                egui::Frame::NONE
                    .fill(well_bg)
                    .corner_radius(CornerRadius::same(9))
                    .stroke(Stroke::new(1.0, pal.hairline))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(egui::vec2(18.0, 20.0), Sense::hover());
                            draw_icon(
                                ui.painter(),
                                ic_r.center(),
                                15.0,
                                IconKind::Search,
                                pal.text_tertiary,
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.query)
                                    .frame(egui::Frame::NONE)
                                    .font(FontId::proportional(13.5))
                                    .hint_text(if tab == LibraryTab::History {
                                        "Search browsing history…"
                                    } else {
                                        "Search saved bookmarks…"
                                    })
                                    .desired_width(ui.available_width() - 28.0),
                            );
                            if !state.query.is_empty()
                                && icon_button(
                                    ui,
                                    "lib_clr_q",
                                    IconKind::Close,
                                    18.0,
                                    pal.text_secondary,
                                    pal.hover_bg,
                                    true,
                                    "Clear search",
                                )
                                .clicked()
                            {
                                state.query.clear();
                            }
                        });
                    });

                ui.add_space(10.0);

                let q = state.query.trim().to_ascii_lowercase();
                egui::ScrollArea::vertical()
                    .max_height((modal_h - 144.0).max(120.0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        match tab {
                            LibraryTab::Bookmarks => {
                                let filtered: Vec<&BookmarkEntry> = bookmarks
                                    .iter()
                                    .filter(|b| {
                                        q.is_empty()
                                            || b.title.to_ascii_lowercase().contains(&q)
                                            || b.url.to_ascii_lowercase().contains(&q)
                                    })
                                    .collect();
                                if filtered.is_empty() {
                                    ui.add_space(48.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new("No bookmarks found")
                                                .size(14.0)
                                                .color(pal.text_secondary),
                                        );
                                    });
                                } else {
                                    for b in filtered {
                                        let (row_r, resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 42.0),
                                            Sense::click(),
                                        );
                                        let hovered = resp.hovered()
                                            || ui
                                                .ctx()
                                                .pointer_latest_pos()
                                                .map(|p| row_r.contains(p))
                                                .unwrap_or(false);
                                        if hovered {
                                            ui.painter().rect(
                                                row_r,
                                                CornerRadius::same(8),
                                                pal.hover_bg,
                                                Stroke::NONE,
                                                StrokeKind::Inside,
                                            );
                                        }
                                        let tex = favicons.texture_for_url(ctx, &b.url);
                                        draw_favicon_or_fallback(
                                            ui.painter(),
                                            Pos2::new(row_r.left() + 20.0, row_r.center().y),
                                            18.0,
                                            tex.as_ref(),
                                            pal.text_secondary,
                                        );

                                        let mut right_x = row_r.right() - 10.0;
                                        let mut del_clicked = false;
                                        if hovered {
                                            let del_r = Rect::from_center_size(
                                                Pos2::new(right_x - 12.0, row_r.center().y),
                                                egui::vec2(24.0, 24.0),
                                            );
                                            let del_resp = ui.interact(
                                                del_r,
                                                ui.scope_id().with(("bm_del", &b.id)),
                                                Sense::click(),
                                            );
                                            if del_resp.hovered() {
                                                ui.painter().rect_filled(
                                                    del_r,
                                                    CornerRadius::same(6),
                                                    pal.hover_bg,
                                                );
                                            }
                                            draw_icon(
                                                ui.painter(),
                                                del_r.center(),
                                                14.0,
                                                IconKind::Trash,
                                                pal.text_secondary,
                                            );
                                            if del_resp.clicked() {
                                                actions.push(UiAction::RemoveBookmark(b.id.clone()));
                                                del_clicked = true;
                                            }
                                            right_x -= 30.0;
                                        }

                                        let title = if b.title.is_empty() { &b.url } else { &b.title };
                                        let host = short_host(&b.url);
                                        let clip = Rect::from_min_max(
                                            Pos2::new(row_r.left() + 40.0, row_r.top()),
                                            Pos2::new(right_x.max(row_r.left() + 80.0), row_r.bottom()),
                                        );
                                        let p = ui.painter().with_clip_rect(clip);
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y - 7.5),
                                            Align2::LEFT_CENTER,
                                            title,
                                            FontId::proportional(13.0),
                                            pal.text_primary,
                                        );
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y + 9.0),
                                            Align2::LEFT_CENTER,
                                            host,
                                            FontId::proportional(11.0),
                                            pal.text_tertiary,
                                        );

                                        if resp.clicked() && !del_clicked {
                                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                                            actions.push(UiAction::CreateTab {
                                                url: b.url.clone(),
                                                section: TabSection::Today,
                                                activate: true,
                                                in_split: false,
                                            });
                                        }
                                    }
                                }
                            }
                            LibraryTab::History => {
                                let filtered: Vec<&HistoryEntry> = history
                                    .iter()
                                    .filter(|h| {
                                        q.is_empty()
                                            || h.title.to_ascii_lowercase().contains(&q)
                                            || h.url.to_ascii_lowercase().contains(&q)
                                    })
                                    .collect();
                                if filtered.is_empty() {
                                    ui.add_space(48.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new("No browsing history found")
                                                .size(14.0)
                                                .color(pal.text_secondary),
                                        );
                                    });
                                } else {
                                    for h in filtered {
                                        let (row_r, resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 42.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                row_r,
                                                CornerRadius::same(8),
                                                pal.hover_bg,
                                            );
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }

                                        let tex = favicons.texture_for_url_at(ctx, &h.url, 18.0);
                                        draw_favicon_or_fallback(
                                            ui.painter(),
                                            Pos2::new(row_r.left() + 20.0, row_r.center().y),
                                            18.0,
                                            tex.as_ref(),
                                            pal.text_secondary,
                                        );

                                        let age = format_age(h.visited_ms.max(0) as u64, cur_ms);
                                        ui.painter().text(
                                            Pos2::new(row_r.right() - 12.0, row_r.center().y),
                                            Align2::RIGHT_CENTER,
                                            age,
                                            FontId::proportional(11.0),
                                            pal.text_tertiary,
                                        );

                                        let title = if h.title.is_empty() { &h.url } else { &h.title };
                                        let host = short_host(&h.url);
                                        let clip = Rect::from_min_max(
                                            Pos2::new(row_r.left() + 40.0, row_r.top()),
                                            Pos2::new((row_r.right() - 74.0).max(row_r.left() + 80.0), row_r.bottom()),
                                        );
                                        let p = ui.painter().with_clip_rect(clip);
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y - 7.5),
                                            Align2::LEFT_CENTER,
                                            title,
                                            FontId::proportional(13.0),
                                            pal.text_primary,
                                        );
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y + 9.0),
                                            Align2::LEFT_CENTER,
                                            host,
                                            FontId::proportional(11.0),
                                            pal.text_tertiary,
                                        );

                                        if resp.clicked() {
                                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                                            actions.push(UiAction::CreateTab {
                                                url: h.url.clone(),
                                                section: TabSection::Today,
                                                activate: true,
                                                in_split: false,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    });
            });
        });
    crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, 14.0);
}

/// Native Cranium-styled full-tab `cranium://history` page rendered directly in `stage_rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_history_full_page(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    rounded_web_frame: bool,
    history: &[HistoryEntry],
    favicons: &mut FaviconCache,
    state: &mut LibraryUiState,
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
    Area::new(Id::unique("chrome_history_page"))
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
                    IconKind::History,
                    accent,
                );
                ui.painter().text(
                    Pos2::new(hdr_r.left() + 46.0, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    "History",
                    crate::ui::theme::font_medium(19.0),
                    text_primary,
                );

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
                let clear_w = if state.query.is_empty() { 0.0 } else { 24.0 };
                let edit_w = (s_ui.available_width() - clear_w - 4.0).max(60.0);
                s_ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .id(Id::unique("chrome_history_search"))
                        .frame(egui::Frame::NONE)
                        .font(FontId::proportional(13.5))
                        .text_color(text_primary)
                        .desired_width(edit_w)
                        .hint_text(
                            egui::RichText::new("Search history")
                                .font(FontId::proportional(13.5))
                                .color(text_secondary),
                        ),
                );
                if !state.query.is_empty()
                    && icon_button(
                        &mut s_ui,
                        "chrome_hist_clr_q",
                        IconKind::Close,
                        22.0,
                        text_secondary,
                        hover_bg,
                        true,
                        "Clear search",
                    )
                    .clicked()
                {
                    state.query.clear();
                }

                if !history.is_empty() {
                    let clr_r = Rect::from_min_max(
                        Pos2::new(hdr_r.right() - 148.0, hdr_r.center().y - 15.0),
                        Pos2::new(hdr_r.right() - 18.0, hdr_r.center().y + 15.0),
                    );
                    let clr_resp = ui.interact(
                        clr_r,
                        ui.scope_id().with("hist_full_clear"),
                        Sense::click(),
                    );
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
                        "Clear browsing data",
                        crate::ui::theme::font_medium(11.8),
                        accent,
                    );
                    if clr_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if clr_resp.clicked() {
                        actions.push(UiAction::ClearHistoryRange(0));
                    }
                }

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
                let q = state.query.trim().to_ascii_lowercase();
                let filtered: Vec<&HistoryEntry> = history
                    .iter()
                    .filter(|h| {
                        q.is_empty()
                            || h.title.to_ascii_lowercase().contains(&q)
                            || h.url.to_ascii_lowercase().contains(&q)
                    })
                    .collect();

                egui::ScrollArea::vertical()
                    .id_salt("chrome_history_scroll")
                    .max_height(main_r.height())
                    .show(&mut main_ui, |ui| {
                        ui.set_width(col_w);
                        if filtered.is_empty() {
                            ui.add_space(64.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("Your browsing history appears here")
                                        .font(crate::ui::theme::font_medium(15.0))
                                        .color(text_secondary),
                                );
                            });
                        } else {
                            egui::Frame::NONE
                                .fill(card_bg)
                                .corner_radius(CornerRadius::same(10))
                                .stroke(Stroke::new(1.0, hairline))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(col_w - 20.0);
                                    for h in filtered {
                                        let (row_r, resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 44.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                row_r,
                                                CornerRadius::same(8),
                                                hover_bg,
                                            );
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        let tex = favicons.texture_for_url_at(ctx, &h.url, 18.0);
                                        draw_favicon_or_fallback(
                                            ui.painter(),
                                            Pos2::new(row_r.left() + 20.0, row_r.center().y),
                                            18.0,
                                            tex.as_ref(),
                                            text_secondary,
                                        );
                                        let age = format_age(h.visited_ms.max(0) as u64, cur_ms);
                                        ui.painter().text(
                                            Pos2::new(row_r.right() - 12.0, row_r.center().y),
                                            Align2::RIGHT_CENTER,
                                            age,
                                            FontId::proportional(11.2),
                                            text_secondary,
                                        );
                                        let title = if h.title.is_empty() {
                                            &h.url
                                        } else {
                                            &h.title
                                        };
                                        let host = short_host(&h.url);
                                        let clip = Rect::from_min_max(
                                            Pos2::new(row_r.left() + 42.0, row_r.top()),
                                            Pos2::new(
                                                (row_r.right() - 78.0).max(row_r.left() + 80.0),
                                                row_r.bottom(),
                                            ),
                                        );
                                        let p = ui.painter().with_clip_rect(clip);
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y - 8.0),
                                            Align2::LEFT_CENTER,
                                            title,
                                            FontId::proportional(13.0),
                                            text_primary,
                                        );
                                        p.text(
                                            Pos2::new(clip.left(), row_r.center().y + 9.0),
                                            Align2::LEFT_CENTER,
                                            host,
                                            FontId::proportional(11.2),
                                            text_secondary,
                                        );
                                        if resp.clicked() {
                                            actions.push(UiAction::CreateTab {
                                                url: h.url.clone(),
                                                section: TabSection::Today,
                                                activate: true,
                                                in_split: false,
                                            });
                                        }
                                    }
                                });
                        }
                    });
            });
        });
}
