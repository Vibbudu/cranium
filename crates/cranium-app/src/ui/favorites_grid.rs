use cranium_core::{compute_favorites_grid, Space, Tab, TabSection};
use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::favicons::FaviconCache;
use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_favicon_or_fallback, draw_icon, IconKind};
use crate::ui::theme::{font_medium, snap_rect, CraniumPalette};

fn brand_tile_colors(_url: &str, is_act: bool, pal: &CraniumPalette) -> (Color32, Color32) {
    // Tonal surface hierarchy: elevated tile for active Essential, quiet tonal fill at rest
    if is_act {
        (pal.bg_container_high, pal.text_primary)
    } else {
        (pal.bg_container, pal.text_primary)
    }
}

pub fn draw_favorites_grid(
    ui: &mut Ui,
    pal: &CraniumPalette,
    active_space: Option<&Space>,
    favorites: &[&Tab],
    favicons: &mut FaviconCache,
    dragging_tab_id: &mut Option<String>,
    actions: &mut Vec<UiAction>,
) {
    let ctx = ui.ctx().clone();
    let pointer = ctx.pointer_latest_pos();
    let any_released = ui.input(|i| i.pointer.any_released());
    let is_dragging = dragging_tab_id.is_some();

    if favorites.is_empty() {
        if is_dragging {
            let (drop_r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), Sense::hover());
            let hovered = pointer.map(|p| drop_r.contains(p)).unwrap_or(false);
            ui.painter().rect(
                drop_r,
                CornerRadius::same(14),
                if hovered {
                    pal.accent.gamma_multiply(0.18)
                } else {
                    pal.bg_container
                },
                Stroke::new(1.5, if hovered { pal.accent } else { pal.border_variant }),
                StrokeKind::Inside,
            );
            ui.painter().text(
                drop_r.center(),
                Align2::CENTER_CENTER,
                "Drop to Pin Tile",
                font_medium(11.5),
                pal.text_secondary,
            );
            if hovered && any_released {
                if let Some(src) = dragging_tab_id.take() {
                    actions.push(UiAction::MoveTabDrop {
                        tab_id: src,
                        section: TabSection::Favorite,
                        folder_id: None,
                        before_tab_id: None,
                    });
                }
            }
        }
        return;
    }

    // Adaptive Icon-Only Favorites Grid (Cranium style: crisp centered high-res favicons, zero text clutter)
    let avail = ui.available_width();
    let grid = compute_favorites_grid(favorites.len(), avail);
    let gap = grid.gap;
    let cols = grid.columns;
    let tile_w = grid.tile_width.floor().max(42.0);
    let tile_h = grid.tile_height;
    let start_y = ui.cursor().min.y;
    let zone_left = ui.cursor().min.x;
    let zone_w = avail;

    for chunk in favorites.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for fav in chunk {
                let is_act = active_space.and_then(|s| s.active_tab_id.as_deref())
                    == Some(fav.id.as_str())
                    || active_space
                        .map(|s| s.split_tab_ids.contains(&fav.id))
                        .unwrap_or(false);

                let (raw_tile_rect, _) =
                    ui.allocate_exact_size(egui::vec2(tile_w, tile_h), Sense::hover());
                let tile_rect = snap_rect(ui.ctx(), raw_tile_rect);
                let resp = ui.interact(
                    tile_rect,
                    ui.scope_id().with(("fav_tile", &fav.id)),
                    Sense::click_and_drag(),
                );
                let tile_hovered =
                    resp.hovered() || pointer.map(|p| tile_rect.contains(p)).unwrap_or(false);

                if resp.drag_started() {
                    *dragging_tab_id = Some(fav.id.clone());
                }

                let (mut bg, fg) = brand_tile_colors(&fav.url, is_act, pal);
                if is_act && !pal.is_dark {
                    bg = Color32::WHITE;
                } else if tile_hovered && !is_act {
                    bg = pal.hover_bg;
                }

                let rim = if is_dragging
                    && tile_hovered
                    && dragging_tab_id.as_deref() != Some(fav.id.as_str())
                {
                    Stroke::new(1.5, pal.accent)
                } else if is_act {
                    Stroke::new(1.0, pal.hairline)
                } else if !pal.is_dark {
                    Stroke::new(1.0, pal.hairline)
                } else {
                    Stroke::NONE
                };

                if is_act && !pal.is_dark {
                    ui.painter().rect_filled(
                        tile_rect.translate(egui::vec2(0.0, 1.0)),
                        CornerRadius::same(8),
                        Color32::from_rgba_unmultiplied(0, 0, 0, 16),
                    );
                }
                ui.painter()
                    .rect(tile_rect, CornerRadius::same(8), bg, rim, StrokeKind::Inside);
                if is_act {
                    let pill_w = (tile_rect.width() * 0.34).clamp(14.0, 22.0);
                    let ind_r = Rect::from_center_size(
                        Pos2::new(tile_rect.center().x, tile_rect.top() + 3.0),
                        egui::vec2(pill_w, 2.5),
                    );
                    ui.painter()
                        .rect_filled(ind_r, CornerRadius::same(2), pal.accent);
                }

                let tex = favicons.texture_for_url_at(&ctx, &fav.url, 20.0);
                draw_favicon_or_fallback(ui.painter(), tile_rect.center(), 20.0, tex.as_ref(), fg);

                if fav.is_audible {
                    ui.painter().circle_filled(
                        Pos2::new(tile_rect.right() - 7.0, tile_rect.top() + 7.0),
                        3.0,
                        fg,
                    );
                }

                let mut close_clicked = false;
                if tile_hovered && !is_dragging && is_act {
                    let cls_r = Rect::from_center_size(
                        Pos2::new(tile_rect.right() - 9.0, tile_rect.top() + 9.0),
                        egui::vec2(14.0, 14.0),
                    );
                    let cls_resp = ui.interact(
                        cls_r,
                        ui.scope_id().with(("fav_close_corner", &fav.id)),
                        Sense::click(),
                    );
                    if cls_resp.hovered() {
                        ui.painter().circle_filled(
                            cls_r.center(),
                            7.0,
                            Color32::from_rgba_unmultiplied(0, 0, 0, 50),
                        );
                    }
                    draw_icon(ui.painter(), cls_r.center(), 9.0, IconKind::Close, fg);
                    if cls_resp.clicked() {
                        actions.push(UiAction::CloseTab(fav.id.clone()));
                        close_clicked = true;
                    }
                    cls_resp.on_hover_text("Sleep Favorite Tab");
                }

                if tile_hovered && is_dragging && any_released {
                    if let Some(src) = dragging_tab_id.as_ref() {
                        if src != &fav.id {
                            actions.push(UiAction::MoveTabDrop {
                                tab_id: src.clone(),
                                section: TabSection::Favorite,
                                folder_id: None,
                                before_tab_id: Some(fav.id.clone()),
                            });
                            *dragging_tab_id = None;
                        }
                    }
                }

                if resp.clicked() && !close_clicked && !is_dragging {
                    actions.push(UiAction::ActivateTab(fav.id.clone()));
                }

                crate::ui::context_menu::bind_context_menu(
                    &resp,
                    crate::ui::context_menu::SidebarCtxTarget::Favorite(fav.id.clone()),
                );

                resp.on_hover_text(&fav.title);
            }
        });
    }

    // Whole Favorites area acts as a drop target (append to Favorites)
    let end_y = ui.cursor().min.y;
    let zone_rect = Rect::from_min_max(Pos2::new(zone_left, start_y), Pos2::new(zone_left + zone_w, end_y));
    if is_dragging {
        if let Some(p) = pointer {
            if zone_rect.contains(p) {
                ui.painter().rect_stroke(
                    zone_rect.expand(2.0),
                    CornerRadius::same(12),
                    Stroke::new(1.5, pal.accent),
                    StrokeKind::Outside,
                );
                if any_released {
                    if let Some(src) = dragging_tab_id.take() {
                        actions.push(UiAction::MoveTabDrop {
                            tab_id: src,
                            section: TabSection::Favorite,
                            folder_id: None,
                            before_tab_id: None,
                        });
                    }
                }
            }
        }
    }
}
