use cranium_core::{OverlayKind, Profile, Space, SPACE_THEMES};
use eframe::wgpu;
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind,
};

use crate::ui::actions::UiAction;
use crate::ui::controls::dh_segmented;
use crate::ui::icons::{draw_icon, icon_button, space_icon_kind, IconKind};
use crate::ui::theme::{box_open_t, font_display, font_medium, font_semibold, CraniumPalette};

pub struct SpaceEditorUiState {
    pub initialized: bool,
    pub create_mode: bool,
    pub focus_requested: bool,
    pub name: String,
    pub theme_id: String,
    pub icon: String,
    pub profile_id: String,
}

impl Default for SpaceEditorUiState {
    fn default() -> Self {
        Self {
            initialized: false,
            create_mode: false,
            focus_requested: false,
            name: String::new(),
            theme_id: "cobalt".to_string(),
            icon: "sparkles".to_string(),
            profile_id: "default".to_string(),
        }
    }
}

const ICONS: &[(&str, &str)] = &[
    ("sparkles", "Sparkles"),
    ("briefcase", "Work"),
    ("code", "Code"),
    ("palette", "Studio"),
    ("sprout", "Personal"),
    ("compass", "Explore"),
    ("moon", "Night"),
    ("flame", "Focus"),
    ("music", "Media"),
    ("globe", "Web"),
];

#[allow(clippy::too_many_arguments)]
pub fn draw_space_editor(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    create_new: bool,
    active_space: Option<&Space>,
    space_count: usize,
    profiles: &[Profile],
    _time_sec: f64,
    _wgpu_format: Option<wgpu::TextureFormat>,
    state: &mut SpaceEditorUiState,
    actions: &mut Vec<UiAction>,
) {
    if !state.initialized {
        state.create_mode = create_new;
        state.focus_requested = false;
        if create_new {
            state.name.clear();
            state.theme_id = "cobalt".to_string();
            state.icon = "sparkles".to_string();
            state.profile_id = profiles
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_else(|| "default".to_string());
        } else if let Some(sp) = active_space {
            state.name = sp.name.clone();
            state.theme_id = sp.theme_id.clone();
            state.icon = sp.icon.clone();
            state.profile_id = sp.profile_id.clone();
        }
        state.initialized = true;
    }

    let screen = ctx.viewport_rect();
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.initialized = false;
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    let open_t = box_open_t(ctx, "space_editor", true);
    let modal_w = 432.0_f32.min(screen.width() - 32.0);
    let pos = Pos2::new(
        ((screen.width() - modal_w) * 0.5).round(),
        ((screen.height() * 0.15).max(36.0) + (1.0 - open_t) * 6.0).round(),
    );

    let sel_theme = SPACE_THEMES
        .iter()
        .find(|t| t.id == state.theme_id)
        .unwrap_or(&SPACE_THEMES[0]);
    let theme_accent = if sel_theme.id == "cobalt" {
        pal.accent
    } else {
        Color32::from_rgb(
            sel_theme.accent[0],
            sel_theme.accent[1],
            sel_theme.accent[2],
        )
    };

    let area_resp = Area::new(Id::unique("space_modal"))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(pal.bg_sidebar)
                .corner_radius(CornerRadius::same(14))
                .stroke(Stroke::new(1.0, pal.border_variant))
                .inner_margin(egui::Margin::same(22))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 155 } else { 42 },
                    ),
                });

            frame.show(ui, |ui| {
                let inner_w = modal_w - 44.0;
                ui.set_width(inner_w);

                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(if state.create_mode {
                                "New Space"
                            } else {
                                "Edit Space"
                            })
                            .font(font_display(18.0))
                            .color(pal.text_primary),
                        );
                        ui.label(
                            egui::RichText::new("Organize tabs, pinned links, and themes by workspace.")
                                .font(FontId::proportional(12.2))
                                .color(pal.text_secondary),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if icon_button(
                            ui,
                            "sp_close",
                            IconKind::Close,
                            28.0,
                            pal.text_secondary,
                            pal.bg_container_high,
                            true,
                            "Close (Esc)",
                        )
                        .clicked()
                        {
                            state.initialized = false;
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                        }
                    });
                });

                ui.add_space(12.0);
                if let Some(next_create) = dh_segmented(
                    ui,
                    "space_mode_seg",
                    &[(true, "New Space"), (false, "Edit Space")],
                    state.create_mode,
                    pal,
                ) {
                    state.create_mode = next_create;
                    state.focus_requested = false;
                    if next_create {
                        state.name.clear();
                        state.theme_id = "cobalt".to_string();
                        state.icon = "sparkles".to_string();
                    } else if let Some(sp) = active_space {
                        state.name = sp.name.clone();
                        state.theme_id = sp.theme_id.clone();
                        state.icon = sp.icon.clone();
                        state.profile_id = sp.profile_id.clone();
                    }
                }

                ui.add_space(14.0);

                // Clean Cranium Live Preview Card (crisp vector icon badge — zero blurry orb)
                let (banner_r, _) =
                    ui.allocate_exact_size(egui::vec2(inner_w, 64.0), Sense::hover());
                ui.painter().rect(
                    banner_r,
                    CornerRadius::same(10),
                    pal.bg_container,
                    Stroke::new(1.0, pal.hairline),
                    StrokeKind::Inside,
                );
                let badge_r = Rect::from_center_size(
                    Pos2::new(banner_r.left() + 34.0, banner_r.center().y),
                    egui::vec2(42.0, 42.0),
                );
                ui.painter().rect(
                    badge_r,
                    CornerRadius::same(10),
                    Color32::from_rgba_unmultiplied(
                        theme_accent.r(),
                        theme_accent.g(),
                        theme_accent.b(),
                        if pal.is_dark { 46 } else { 32 },
                    ),
                    Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(
                            theme_accent.r(),
                            theme_accent.g(),
                            theme_accent.b(),
                            120,
                        ),
                    ),
                    StrokeKind::Inside,
                );
                draw_icon(
                    ui.painter(),
                    badge_r.center(),
                    21.0,
                    space_icon_kind(&state.icon),
                    theme_accent,
                );

                let preview_name = if state.name.trim().is_empty() {
                    if state.create_mode {
                        "New Space"
                    } else {
                        "Untitled Space"
                    }
                } else {
                    state.name.trim()
                };
                ui.painter().text(
                    Pos2::new(banner_r.left() + 66.0, banner_r.center().y - 9.0),
                    Align2::LEFT_CENTER,
                    preview_name,
                    font_semibold(15.0),
                    pal.text_primary,
                );
                let prof_name = profiles
                    .iter()
                    .find(|p| p.id == state.profile_id)
                    .map(|p| p.name.as_str())
                    .unwrap_or("Personal");
                ui.painter().text(
                    Pos2::new(banner_r.left() + 66.0, banner_r.center().y + 10.0),
                    Align2::LEFT_CENTER,
                    format!("{}  ·  {}", sel_theme.name, prof_name),
                    FontId::proportional(12.0),
                    pal.text_secondary,
                );

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Name")
                        .font(font_semibold(12.0))
                        .color(pal.text_secondary),
                );
                ui.add_space(5.0);
                let mut enter_submit = false;
                egui::Frame::NONE
                    .fill(pal.bg_container)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0, pal.border_variant))
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot_r, _) =
                                ui.allocate_exact_size(egui::vec2(14.0, 18.0), Sense::hover());
                            ui.painter().circle_filled(dot_r.center(), 5.0, theme_accent);
                            let te = ui.add(
                                egui::TextEdit::singleline(&mut state.name)
                                    .id(Id::unique("space_name_input"))
                                    .frame(egui::Frame::NONE)
                                    .desired_width((inner_w - 48.0).max(120.0))
                                    .hint_text("Work, Study, Research...")
                                    .font(FontId::proportional(14.0)),
                            );
                            if !state.focus_requested {
                                te.request_focus();
                                if te.has_focus() {
                                    state.focus_requested = true;
                                }
                            }
                            if te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                enter_submit = true;
                            }
                        });
                    });

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Color Theme")
                        .font(font_semibold(12.0))
                        .color(pal.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    for t in SPACE_THEMES {
                        let col = if t.id == "cobalt" {
                            pal.accent
                        } else {
                            Color32::from_rgb(t.accent[0], t.accent[1], t.accent[2])
                        };
                        let sel = state.theme_id == t.id;
                        let sel_t =
                            ui.ctx().animate_bool_responsive(Id::unique(("sp_thm", t.id)), sel);
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::click());
                        ui.painter()
                            .circle_filled(r.center(), 10.5 + 1.0 * sel_t, col);
                        ui.painter().circle_stroke(
                            r.center(),
                            10.5 + 1.0 * sel_t,
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 44)),
                        );
                        if sel_t > 0.02 {
                            ui.painter().circle_stroke(
                                r.center(),
                                13.8,
                                Stroke::new(1.8, pal.text_primary.gamma_multiply(sel_t)),
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            state.theme_id = t.id.to_string();
                        }
                        resp.on_hover_text(t.name);
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Icon")
                        .font(font_semibold(12.0))
                        .color(pal.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (key, label) in ICONS {
                        let sel = state.icon == *key;
                        let (ir, resp) =
                            ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::click());
                        let fill = if sel {
                            Color32::from_rgba_unmultiplied(
                                theme_accent.r(),
                                theme_accent.g(),
                                theme_accent.b(),
                                if pal.is_dark { 36 } else { 24 },
                            )
                        } else if resp.hovered() {
                            pal.hover_bg
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect(
                            ir,
                            CornerRadius::same(8),
                            fill,
                            Stroke::new(
                                if sel { 1.4 } else { 1.0 },
                                if sel { theme_accent } else { pal.hairline },
                            ),
                            StrokeKind::Inside,
                        );
                        draw_icon(
                            ui.painter(),
                            ir.center(),
                            18.0,
                            space_icon_kind(key),
                            if sel { theme_accent } else { pal.text_secondary },
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            state.icon = (*key).to_string();
                        }
                        resp.on_hover_text(*label);
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("Profile")
                        .font(font_semibold(12.0))
                        .color(pal.text_secondary),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for p in profiles {
                        let sel = state.profile_id == p.id;
                        let p_col = Color32::from_rgb(p.color[0], p.color[1], p.color[2]);
                        let pw = (p.name.len() as f32 * 6.8 + 34.0).max(78.0);
                        let (pr, presp) =
                            ui.allocate_exact_size(egui::vec2(pw, 30.0), Sense::click());
                        let raised = if sel {
                            pal.bg_container_high
                        } else if presp.hovered() {
                            pal.hover_bg
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect(
                            pr,
                            CornerRadius::same(8),
                            raised,
                            Stroke::new(
                                if sel { 1.4 } else { 1.0 },
                                if sel { pal.accent } else { pal.hairline },
                            ),
                            StrokeKind::Inside,
                        );
                        ui.painter().circle_filled(
                            Pos2::new(pr.left() + 12.0, pr.center().y),
                            4.0,
                            p_col,
                        );
                        ui.painter().text(
                            Pos2::new(pr.left() + 22.0, pr.center().y),
                            Align2::LEFT_CENTER,
                            &p.name,
                            FontId::proportional(12.4),
                            if sel { pal.text_primary } else { pal.text_secondary },
                        );
                        if presp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if presp.clicked() {
                            state.profile_id = p.id.clone();
                        }
                    }
                });

                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    if !state.create_mode && space_count > 1 {
                        if let Some(sp) = active_space {
                            let (dr, dresp) =
                                ui.allocate_exact_size(egui::vec2(104.0, 34.0), Sense::click());
                            let d_col = Color32::from_rgb(239, 68, 68);
                            if dresp.hovered() {
                                ui.painter().rect_filled(
                                    dr,
                                    CornerRadius::same(8),
                                    Color32::from_rgba_unmultiplied(239, 68, 68, 28),
                                );
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().text(
                                dr.center(),
                                Align2::CENTER_CENTER,
                                "Delete Space",
                                FontId::proportional(12.5),
                                if dresp.hovered() {
                                    if pal.is_dark {
                                        Color32::from_rgb(248, 113, 113)
                                    } else {
                                        d_col
                                    }
                                } else {
                                    pal.text_tertiary
                                },
                            );
                            if dresp.clicked() {
                                state.initialized = false;
                                actions.push(UiAction::DeleteSpace(sp.id.clone()));
                                actions.push(UiAction::SetOverlay(OverlayKind::None));
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_lbl = if state.create_mode {
                            "Create Space"
                        } else {
                            "Save Space"
                        };
                        let (sr, sresp) =
                            ui.allocate_exact_size(egui::vec2(138.0, 34.0), Sense::click());
                        ui.painter().rect_filled(
                            sr,
                            CornerRadius::same(17),
                            if sresp.hovered() {
                                pal.accent.gamma_multiply(1.08)
                            } else {
                                pal.accent
                            },
                        );
                        ui.painter().text(
                            sr.center(),
                            Align2::CENTER_CENTER,
                            save_lbl,
                            font_medium(13.0),
                            if pal.is_dark {
                                Color32::from_rgb(0x00, 0x11, 0x59)
                            } else {
                                Color32::WHITE
                            },
                        );
                        if sresp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if sresp.clicked() || enter_submit {
                            let final_name = if state.name.trim().is_empty() {
                                format!("Space {}", space_count + 1)
                            } else {
                                state.name.trim().to_string()
                            };
                            state.initialized = false;
                            if state.create_mode {
                                actions.push(UiAction::CreateSpace {
                                    name: final_name,
                                    theme_id: state.theme_id.clone(),
                                    icon: state.icon.clone(),
                                    profile_id: state.profile_id.clone(),
                                });
                            } else if let Some(sp) = active_space {
                                actions.push(UiAction::UpdateSpace {
                                    space_id: sp.id.clone(),
                                    name: final_name,
                                    theme_id: state.theme_id.clone(),
                                    icon: state.icon.clone(),
                                    profile_id: state.profile_id.clone(),
                                });
                            }
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                        }
                    });
                });
            });
        });
    let modal_rect = area_resp.response.rect;
    crate::ui::record_overlay_cutout(ctx, modal_rect, 14.0);
    if crate::ui::should_dismiss_outside(ctx, "space_editor", modal_rect) {
        state.initialized = false;
        actions.push(UiAction::SetOverlay(OverlayKind::None));
    }
}
