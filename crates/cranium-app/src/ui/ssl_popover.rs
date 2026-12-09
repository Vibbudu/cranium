use cranium_core::{OverlayKind, SidebarSide, SitePermissionRule, Space, SplitOrientation, Tab};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Pos2, Sense,
    Stroke, StrokeKind, Ui,
};

use crate::ui::actions::UiAction;
use crate::ui::controls::dh_segmented;
use crate::ui::icons::{draw_icon, icon_button, IconKind};
use crate::ui::theme::CraniumPalette;

fn control_tile(
    ui: &mut Ui,
    pal: &CraniumPalette,
    w: f32,
    icon: IconKind,
    label: &str,
    active: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 42.0), Sense::click());
    let accent_soft = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 36);
    let bg = if active {
        accent_soft
    } else if resp.hovered() {
        pal.hover_bg
    } else {
        pal.pill_fill
    };
    let border = if active { pal.accent } else { pal.hairline };
    ui.painter()
        .rect(r, CornerRadius::same(10), bg, Stroke::new(1.0, border), StrokeKind::Inside);

    draw_icon(
        ui.painter(),
        Pos2::new(r.left() + 18.0, r.center().y),
        14.0,
        icon,
        if active { pal.accent } else { pal.text_secondary },
    );
    ui.painter().text(
        Pos2::new(r.left() + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.2),
        if active || resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
    );
    resp.clicked()
}

pub fn draw_ssl_popover(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    active_space: Option<&Space>,
    active_tab: Option<&Tab>,
    site_permissions: &[SitePermissionRule],
    use_top_bar: bool,
    sidebar_side: SidebarSide,
    actions: &mut Vec<UiAction>,
) {
    let Some(tab) = active_tab else {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    };

    let screen = ctx.viewport_rect();
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    let pop_w = 312.0;
    let pop_x = if use_top_bar {
        124.0_f32.min((screen.width() - pop_w - 16.0).max(14.0))
    } else if sidebar_side == SidebarSide::Left {
        14.0
    } else {
        (screen.width() - pop_w - 28.0).max(14.0)
    };
    let open_t = crate::ui::theme::box_open_t(ctx, "ssl", true);
    let pop_y: f32 = if use_top_bar { 44.0 } else { 88.0 } + (1.0 - open_t) * -6.0;

    let area_resp = Area::new(Id::unique("ssl_popover"))
        .fixed_pos(Pos2::new(pop_x.round(), pop_y.round()))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(15))
                .stroke(Stroke::new(1.0, pal.hairline))
                .inner_margin(egui::Margin::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 28,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 145 } else { 42 }),
                });

            frame.show(ui, |ui| {
                ui.set_width(pop_w);

                // Header: SSL Status & Close
                ui.horizontal(|ui| {
                    let (badge_r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
                    let badge_col = if tab.ssl.secure {
                        Color32::from_rgb(40, 195, 110)
                    } else {
                        Color32::from_rgb(245, 175, 50)
                    };
                    ui.painter().rect_filled(
                        badge_r,
                        CornerRadius::same(9),
                        Color32::from_rgba_unmultiplied(
                            badge_col.r(),
                            badge_col.g(),
                            badge_col.b(),
                            30,
                        ),
                    );
                    draw_icon(
                        ui.painter(),
                        badge_r.center(),
                        16.0,
                        if tab.ssl.secure {
                            IconKind::Shield
                        } else {
                            IconKind::Warning
                        },
                        badge_col,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        let host_display = if tab.ssl.host.is_empty() {
                            "New Tab"
                        } else {
                            &tab.ssl.host
                        };
                        ui.label(
                            egui::RichText::new(host_display)
                                .size(13.8)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.label(
                            egui::RichText::new(if tab.ssl.secure {
                                "Verified HTTPS · Encrypted"
                            } else {
                                "Connection is not encrypted"
                            })
                            .size(11.5)
                            .color(pal.text_secondary),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            "ssl_close",
                            IconKind::Close,
                            22.0,
                            pal.text_secondary,
                            pal.hover_bg,
                            true,
                            "Close",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                        }
                    });
                });

                ui.add_space(10.0);
                // Trackers Card
                egui::Frame::NONE
                    .fill(pal.pill_fill)
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(0.8, pal.hairline))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (sr, _) =
                                ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                            draw_icon(ui.painter(), sr.center(), 13.0, IconKind::Shield, pal.accent);
                            ui.label(
                                egui::RichText::new("Trackers & Ads Blocked")
                                    .size(12.2)
                                    .color(pal.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let count_txt = format!("{}", tab.ssl.blocked_trackers);
                                let (cr, _) =
                                    ui.allocate_exact_size(egui::vec2(34.0, 20.0), Sense::hover());
                                let accent_soft = Color32::from_rgba_unmultiplied(
                                    pal.accent.r(),
                                    pal.accent.g(),
                                    pal.accent.b(),
                                    36,
                                );
                                ui.painter().rect_filled(
                                    cr,
                                    CornerRadius::same(6),
                                    accent_soft,
                                );
                                ui.painter().text(
                                    cr.center(),
                                    Align2::CENTER_CENTER,
                                    count_txt,
                                    FontId::proportional(11.5),
                                    pal.accent,
                                );
                            });
                        });
                    });

                ui.add_space(6.0);
                // Page Zoom Segmented Card
                egui::Frame::NONE
                    .fill(pal.pill_fill)
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(0.8, pal.hairline))
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Page Zoom")
                                    .size(12.2)
                                    .color(pal.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (plus_r, plus_resp) =
                                    ui.allocate_exact_size(egui::vec2(28.0, 22.0), Sense::click());
                                ui.painter().rect(
                                    plus_r,
                                    CornerRadius::same(6),
                                    if plus_resp.hovered() { pal.hover_bg } else { pal.surface_elevated },
                                    Stroke::new(0.8, pal.hairline),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    plus_r.center(),
                                    Align2::CENTER_CENTER,
                                    "+",
                                    FontId::proportional(13.0),
                                    pal.text_primary,
                                );
                                if plus_resp.clicked() {
                                    actions.push(UiAction::SetZoomDelta(0.5));
                                }

                                let pct = (100.0 * 1.2_f64.powf(tab.zoom_level)).round();
                                let (pct_r, pct_resp) =
                                    ui.allocate_exact_size(egui::vec2(46.0, 22.0), Sense::click());
                                ui.painter().rect(
                                    pct_r,
                                    CornerRadius::same(6),
                                    if pct_resp.hovered() { pal.hover_bg } else { Color32::TRANSPARENT },
                                    Stroke::NONE,
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    pct_r.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{pct:.0}%"),
                                    FontId::proportional(12.0),
                                    pal.text_primary,
                                );
                                if pct_resp.clicked() {
                                    actions.push(UiAction::ResetZoom);
                                }

                                let (min_r, min_resp) =
                                    ui.allocate_exact_size(egui::vec2(28.0, 22.0), Sense::click());
                                ui.painter().rect(
                                    min_r,
                                    CornerRadius::same(6),
                                    if min_resp.hovered() { pal.hover_bg } else { pal.surface_elevated },
                                    Stroke::new(0.8, pal.hairline),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    min_r.center(),
                                    Align2::CENTER_CENTER,
                                    "−",
                                    FontId::proportional(13.0),
                                    pal.text_primary,
                                );
                                if min_resp.clicked() {
                                    actions.push(UiAction::SetZoomDelta(-0.5));
                                }
                            });
                        });
                    });

                ui.add_space(8.0);
                // Control Center 2x2 Quick Action Tiles
                let tile_w = (pop_w - 8.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if control_tile(
                        ui,
                        pal,
                        tile_w,
                        if tab.is_muted {
                            IconKind::Muted
                        } else {
                            IconKind::Volume
                        },
                        if tab.is_muted { "Unmute Tab" } else { "Mute Tab" },
                        tab.is_muted,
                    ) {
                        actions.push(UiAction::ToggleMuteTab(tab.id.clone()));
                    }
                    if control_tile(
                        ui,
                        pal,
                        tile_w,
                        IconKind::Reader,
                        "Reader Mode",
                        tab.is_reader_mode,
                    ) {
                        actions.push(UiAction::ToggleReaderMode);
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if control_tile(
                        ui,
                        pal,
                        tile_w,
                        IconKind::Layers,
                        "Picture-in-Pic",
                        false,
                    ) {
                        actions.push(UiAction::TogglePictureInPicture);
                    }
                    if control_tile(ui, pal, tile_w, IconKind::Code, "DevTools", false) {
                        actions.push(UiAction::ToggleDevTools);
                        actions.push(UiAction::SetOverlay(OverlayKind::None));
                    }
                });

                ui.add_space(10.0);
                let ori = active_space
                    .map(|s| s.split_orientation)
                    .unwrap_or(SplitOrientation::Horizontal);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Split Layout")
                            .size(12.0)
                            .color(pal.text_secondary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(next_ori) = dh_segmented(
                            ui,
                            "ssl_split_ori",
                            &[
                                (SplitOrientation::Horizontal, "Columns"),
                                (SplitOrientation::Vertical, "Rows"),
                            ],
                            ori,
                            pal,
                        ) {
                            actions.push(UiAction::SetSplitOrientation(next_ori));
                        }
                    });
                });

                // Site Permissions for active host
                let host = tab.ssl.host.as_str();
                let host_perms: Vec<&SitePermissionRule> = site_permissions
                    .iter()
                    .filter(|p| !host.is_empty() && p.origin.eq_ignore_ascii_case(host))
                    .collect();
                if !host_perms.is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(pal.pill_fill)
                        .corner_radius(CornerRadius::same(10))
                        .stroke(Stroke::new(0.8, pal.hairline))
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Site Permissions")
                                    .size(11.8)
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(4.0);
                            for rule in host_perms {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}: {}",
                                            rule.permission,
                                            if rule.allow { "Allowed" } else { "Blocked" }
                                        ))
                                        .size(11.8)
                                        .color(pal.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(
                                            ui,
                                            ("perm_rev", &rule.origin, &rule.permission),
                                            IconKind::Close,
                                            18.0,
                                            pal.text_tertiary,
                                            pal.hover_bg,
                                            true,
                                            "Reset permission",
                                        )
                                        .clicked()
                                        {
                                            actions.push(UiAction::RevokeSitePermission {
                                                origin: rule.origin.clone(),
                                                permission: rule.permission.clone(),
                                            });
                                        }
                                    });
                                });
                            }
                        });
                }
            });
        });
    let pop_rect = area_resp.response.rect;
    crate::ui::record_overlay_cutout(ctx, pop_rect, 15.0);
    if crate::ui::should_dismiss_outside(ctx, "ssl", pop_rect) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
    }
}
