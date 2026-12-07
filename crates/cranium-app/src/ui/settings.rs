use cranium_core::{
    get_search_engine, AddressBarPlacement, AppSettings, OverlayKind, Profile, Rect as CoreRect,
    SearchEngineId, SettingsTab, SidebarSide, StartupMode, TabLayoutMode, ThemeMode,
    VibrancyMaterial,
};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Id, Key, Layout, Order, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui,
};

use crate::ui::actions::UiAction;
use crate::ui::controls::{dh_segmented, draw_key_chip};
use crate::ui::icons::{draw_icon, icon_button, IconKind};
use crate::ui::theme::{box_open_t, font_medium, font_mono, lerp_color, CraniumPalette};

const PROFILE_SWATCHES: &[[u8; 3]] = &[
    [53, 81, 210],   // Cranium Indigo
    [24, 128, 56],   // Green
    [147, 52, 230],  // Purple
    [232, 113, 10],  // Amber
    [217, 48, 37],   // Red
    [0, 151, 167],   // Teal
    [95, 99, 104],   // Grey
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSubpage {
    None,
    Services,
    Shortcuts,
}

pub struct SettingsUiState {
    pub active_tab: SettingsTab,
    pub search_query: String,
    pub new_profile_name: String,
    pub new_profile_color: [u8; 3],
    pub subpage: SettingsSubpage,
    pub confirm_reset: bool,
    pub confirm_clear: bool,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            active_tab: SettingsTab::Appearance,
            search_query: String::new(),
            new_profile_name: String::new(),
            new_profile_color: [53, 81, 210],
            subpage: SettingsSubpage::None,
            confirm_reset: false,
            confirm_clear: false,
        }
    }
}

#[derive(Clone, Copy)]
struct CraniumSettingsPalette {
    is_dark: bool,
    page_bg: Color32,
    toolbar_bg: Color32,
    card_bg: Color32,
    search_bg: Color32,
    hairline: Color32,
    text_primary: Color32,
    text_secondary: Color32,
    accent: Color32,
    on_accent: Color32,
    nav_active_bg: Color32,
    nav_active_fg: Color32,
    hover_bg: Color32,
}

impl CraniumSettingsPalette {
    fn resolve(is_dark: bool) -> Self {
        if is_dark {
            // Cranium dark Material settings tokens
            Self {
                is_dark: true,
                page_bg: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                toolbar_bg: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                card_bg: Color32::from_rgb(0x28, 0x28, 0x28),
                search_bg: Color32::from_rgb(0x16, 0x17, 0x19),
                hairline: Color32::from_rgba_unmultiplied(0xE3, 0xE3, 0xE3, 24),
                text_primary: Color32::from_rgb(0xE3, 0xE3, 0xE3),
                text_secondary: Color32::from_rgb(0xC4, 0xC7, 0xC4),
                accent: Color32::from_rgb(0x90, 0xB1, 0xFF),
                on_accent: Color32::from_rgb(0x00, 0x11, 0x59),
                nav_active_bg: Color32::from_rgba_unmultiplied(0x90, 0xB1, 0xFF, 42),
                nav_active_fg: Color32::from_rgb(0xAE, 0xC9, 0xFF),
                hover_bg: Color32::from_rgba_unmultiplied(0xDE, 0xE1, 0xFF, 16),
            }
        } else {
            // Cranium light Material settings tokens
            Self {
                is_dark: false,
                page_bg: Color32::from_rgb(0xF8, 0xF9, 0xFA),
                toolbar_bg: Color32::WHITE,
                card_bg: Color32::WHITE,
                search_bg: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                hairline: Color32::from_rgb(0xDA, 0xDC, 0xE0),
                text_primary: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                text_secondary: Color32::from_rgb(0x5F, 0x63, 0x68),
                accent: Color32::from_rgb(0x35, 0x51, 0xD2),
                on_accent: Color32::WHITE,
                nav_active_bg: Color32::from_rgba_unmultiplied(0x35, 0x51, 0xD2, 30),
                nav_active_fg: Color32::from_rgb(0x35, 0x51, 0xD2),
                hover_bg: Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 12),
            }
        }
    }
}

/// Material toggle switch (`cr-toggle`).
fn chrome_toggle(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    checked: bool,
    cp: &CraniumSettingsPalette,
) -> Response {
    let w = 34.0_f32;
    let h = 18.0_f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), Sense::click());
    let anim_t = ui.ctx().animate_bool_responsive(ui.scope_id().with(id_salt), checked);

    let track_off = if cp.is_dark {
        Color32::from_rgb(0x5F, 0x63, 0x68)
    } else {
        Color32::from_rgb(0xBD, 0xC1, 0xC6)
    };
    let track_on = cp.accent.gamma_multiply(0.55);
    let track_col = lerp_color(track_off, track_on, anim_t);
    let track_r = Rect::from_center_size(rect.center(), egui::vec2(32.0, 12.0));
    ui.painter().rect_filled(track_r, CornerRadius::same(6), track_col);

    let knob_r = 8.0_f32;
    let cx = egui::lerp((rect.left() + 8.0)..=(rect.right() - 8.0), anim_t);
    let center = Pos2::new(cx, rect.center().y);
    let knob_off = if cp.is_dark {
        Color32::from_rgb(0xDA, 0xDC, 0xE0)
    } else {
        Color32::WHITE
    };
    let knob_col = lerp_color(knob_off, cp.accent, anim_t);
    if !cp.is_dark {
        ui.painter().circle_filled(
            Pos2::new(center.x, center.y + 1.0),
            knob_r,
            Color32::from_rgba_unmultiplied(0, 0, 0, 34),
        );
    }
    ui.painter().circle_filled(center, knob_r, knob_col);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn chrome_section_title(ui: &mut Ui, title: &str, cp: &CraniumSettingsPalette) {
    ui.add_space(18.0);
    ui.label(
        egui::RichText::new(title)
            .font(font_medium(14.0))
            .color(cp.text_primary),
    );
    ui.add_space(10.0);
}

fn chrome_card(ui: &mut Ui, cp: &CraniumSettingsPalette, add_contents: impl FnOnce(&mut Ui)) {
    let shadow = if cp.is_dark {
        egui::Shadow::NONE
    } else {
        egui::Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
        }
    };
    egui::Frame::NONE
        .fill(cp.card_bg)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, cp.hairline))
        .inner_margin(egui::Margin::symmetric(20, 2))
        .shadow(shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn chrome_divider(ui: &mut Ui, cp: &CraniumSettingsPalette) {
    let r = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 1.0));
    ui.allocate_space(egui::vec2(ui.available_width(), 1.0));
    ui.painter().rect_filled(r, CornerRadius::ZERO, cp.hairline);
}

fn chrome_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    cp: &CraniumSettingsPalette,
    trailing: impl FnOnce(&mut Ui),
) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 220.0).max(140.0));
            ui.label(
                egui::RichText::new(title)
                    .font(FontId::proportional(13.0))
                    .color(cp.text_primary),
            );
            if !subtitle.is_empty() {
                ui.add_space(1.0);
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(FontId::proportional(12.0))
                        .color(cp.text_secondary),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), trailing);
    });
    ui.add_space(10.0);
}

/// Settings `cr-link-row` for navigating into subpages (`Services`, `Shortcuts`).
fn chrome_link_row(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    icon: Option<IconKind>,
    title: &str,
    subtitle: &str,
    cp: &CraniumSettingsPalette,
) -> Response {
    let h = if subtitle.is_empty() { 48.0 } else { 62.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), cp.hover_bg);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let _ = id_salt;
    let mut text_x = rect.left() + 4.0;
    if let Some(ic) = icon {
        draw_icon(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            16.0,
            ic,
            cp.text_secondary,
        );
        text_x = rect.left() + 36.0;
    }
    if subtitle.is_empty() {
        ui.painter().text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.0),
            cp.text_primary,
        );
    } else {
        ui.painter().text(
            Pos2::new(text_x, rect.center().y - 8.5),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.0),
            cp.text_primary,
        );
        ui.painter().text(
            Pos2::new(text_x, rect.center().y + 9.5),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(11.8),
            cp.text_secondary,
        );
    }
    draw_icon(
        ui.painter(),
        Pos2::new(rect.right() - 14.0, rect.center().y),
        14.0,
        IconKind::ChevronRight,
        cp.text_secondary,
    );
    resp
}

fn chrome_outline_button(
    ui: &mut Ui,
    label: &str,
    width: f32,
    destructive: bool,
    cp: &CraniumSettingsPalette,
) -> Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::click());
    let fg = if destructive {
        if cp.is_dark {
            Color32::from_rgb(0xF2, 0xB8, 0xB5)
        } else {
            Color32::from_rgb(0xB3, 0x26, 0x1E)
        }
    } else {
        cp.accent
    };
    ui.painter().rect(
        r,
        CornerRadius::same(15),
        if resp.hovered() {
            cp.hover_bg
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1.0, cp.hairline),
        StrokeKind::Inside,
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        font_medium(12.2),
        fg,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn chrome_radio_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    cp: &CraniumSettingsPalette,
) -> Response {
    let h = if subtitle.is_empty() { 44.0 } else { 56.0 };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(r, CornerRadius::same(6), cp.hover_bg);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let dot_c = Pos2::new(r.left() + 10.0, r.center().y);
    ui.painter().circle_stroke(
        dot_c,
        7.0,
        Stroke::new(1.6, if selected { cp.accent } else { cp.text_secondary }),
    );
    if selected {
        ui.painter().circle_filled(dot_c, 3.6, cp.accent);
    }
    if subtitle.is_empty() {
        ui.painter().text(
            Pos2::new(r.left() + 30.0, r.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.0),
            cp.text_primary,
        );
    } else {
        ui.painter().text(
            Pos2::new(r.left() + 30.0, r.center().y - 8.5),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.0),
            cp.text_primary,
        );
        ui.painter().text(
            Pos2::new(r.left() + 30.0, r.center().y + 9.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(11.8),
            cp.text_secondary,
        );
    }
    resp
}

/// Browser layout preview visual card picker.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VisualLayoutChoice {
    VerticalLeft,
    VerticalRight,
    ClassicTop,
}

fn draw_layout_preview_cards(
    ui: &mut Ui,
    current_layout: TabLayoutMode,
    current_side: SidebarSide,
    cp: &CraniumSettingsPalette,
    actions: &mut Vec<UiAction>,
) {
    let cur = match (current_layout, current_side) {
        (TabLayoutMode::Top, _) => VisualLayoutChoice::ClassicTop,
        (TabLayoutMode::Sidebar, SidebarSide::Right) => VisualLayoutChoice::VerticalRight,
        (TabLayoutMode::Sidebar, SidebarSide::Left) => VisualLayoutChoice::VerticalLeft,
    };

    let items = [
        (VisualLayoutChoice::VerticalLeft, "Sidebar Left"),
        (VisualLayoutChoice::VerticalRight, "Sidebar Right"),
        (VisualLayoutChoice::ClassicTop, "Classic Top"),
    ];
    let gap = 12.0_f32;
    let total_w = ui.available_width();
    let card_w = ((total_w - gap * 2.0) / 3.0).clamp(88.0, 146.0);
    let card_h = 84.0_f32;

    ui.add_space(10.0);
    ui.label(
        egui::RichText::new("Browser layout")
            .font(FontId::proportional(13.0))
            .color(cp.text_primary),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (choice, label) in items {
            let selected = cur == choice;
            ui.vertical(|ui| {
                ui.set_width(card_w);
                let (box_r, resp) =
                    ui.allocate_exact_size(egui::vec2(card_w, card_h), Sense::click());
                let frame_fill = if cp.is_dark {
                    Color32::from_rgb(0x1E, 0x1F, 0x22)
                } else {
                    Color32::from_rgb(0xF1, 0xF3, 0xF4)
                };
                let border = if selected {
                    Stroke::new(2.0, cp.accent)
                } else {
                    Stroke::new(1.0, cp.hairline)
                };
                ui.painter()
                    .rect(box_r, CornerRadius::same(8), frame_fill, border, StrokeKind::Inside);

                let inner = box_r.shrink(7.0);
                let strip_col = if selected {
                    cp.accent.gamma_multiply(0.32)
                } else {
                    cp.hover_bg
                };
                let page_col = cp.card_bg;
                match choice {
                    VisualLayoutChoice::VerticalLeft => {
                        let sb = Rect::from_min_size(inner.min, egui::vec2(inner.width() * 0.28, inner.height()));
                        let ct = Rect::from_min_max(Pos2::new(sb.right() + 4.0, inner.top()), inner.right_bottom());
                        ui.painter().rect_filled(sb, CornerRadius::same(4), strip_col);
                        ui.painter().rect_filled(ct, CornerRadius::same(4), page_col);
                    }
                    VisualLayoutChoice::VerticalRight => {
                        let ct = Rect::from_min_size(inner.min, egui::vec2(inner.width() * 0.68, inner.height()));
                        let sb = Rect::from_min_max(Pos2::new(ct.right() + 4.0, inner.top()), inner.right_bottom());
                        ui.painter().rect_filled(ct, CornerRadius::same(4), page_col);
                        ui.painter().rect_filled(sb, CornerRadius::same(4), strip_col);
                    }
                    VisualLayoutChoice::ClassicTop => {
                        let top = Rect::from_min_size(inner.min, egui::vec2(inner.width(), 14.0));
                        let ct = Rect::from_min_max(Pos2::new(inner.left(), top.bottom() + 4.0), inner.right_bottom());
                        ui.painter().rect_filled(top, CornerRadius::same(4), strip_col);
                        ui.painter().rect_filled(ct, CornerRadius::same(4), page_col);
                    }
                }

                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let dot_r = 4.5_f32;
                    let (dr, _) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), Sense::hover());
                    ui.painter().circle_stroke(
                        dr.center(),
                        dot_r,
                        Stroke::new(1.3, if selected { cp.accent } else { cp.text_secondary }),
                    );
                    if selected {
                        ui.painter().circle_filled(dr.center(), 2.3, cp.accent);
                    }
                    ui.label(
                        egui::RichText::new(label)
                            .font(FontId::proportional(11.8))
                            .color(if selected { cp.text_primary } else { cp.text_secondary }),
                    );
                });

                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    match choice {
                        VisualLayoutChoice::VerticalLeft => {
                            actions.push(UiAction::UpdateTabLayout(TabLayoutMode::Sidebar));
                            actions.push(UiAction::UpdateSidebarSide(SidebarSide::Left));
                        }
                        VisualLayoutChoice::VerticalRight => {
                            actions.push(UiAction::UpdateTabLayout(TabLayoutMode::Sidebar));
                            actions.push(UiAction::UpdateSidebarSide(SidebarSide::Right));
                        }
                        VisualLayoutChoice::ClassicTop => {
                            actions.push(UiAction::UpdateTabLayout(TabLayoutMode::Top));
                        }
                    }
                }
            });
        }
    });
    ui.add_space(10.0);
}

fn matches_filter(q: &str, haystack: &[&str]) -> bool {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return true;
    }
    let needle = trimmed.to_ascii_lowercase();
    haystack.iter().any(|s| s.to_ascii_lowercase().contains(&needle))
}

#[allow(clippy::too_many_arguments)]
pub fn draw_settings_modal(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    stage_rect: CoreRect,
    tab: SettingsTab,
    close_tab_id: Option<&str>,
    settings: &mut AppSettings,
    profiles: &[Profile],
    history_count: usize,
    state: &mut SettingsUiState,
    actions: &mut Vec<UiAction>,
) {
    let as_tab = close_tab_id.is_some();
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if state.subpage != SettingsSubpage::None {
            state.subpage = SettingsSubpage::None;
            return;
        } else if !as_tab {
            actions.push(UiAction::SetOverlay(OverlayKind::None));
            return;
        }
    }

    let current_tab = if as_tab { state.active_tab } else { tab };
    let effective_tab = if current_tab == SettingsTab::Shortcuts {
        SettingsTab::System
    } else {
        current_tab
    };
    if current_tab == SettingsTab::Shortcuts && state.subpage == SettingsSubpage::None {
        state.subpage = SettingsSubpage::Shortcuts;
    }

    let cp = CraniumSettingsPalette::resolve(pal.is_dark);
    let screen = ctx.viewport_rect();
    let corner_u8 = if settings.rounded_web_frame {
        cranium_core::PANE_RADIUS as u8
    } else {
        0
    };

    let page_rect = if stage_rect.width > 340.0 && stage_rect.height > 240.0 {
        Rect::from_min_size(
            Pos2::new(stage_rect.x, stage_rect.y),
            egui::vec2(stage_rect.width, stage_rect.height),
        )
    } else {
        screen.shrink2(egui::vec2(8.0, 8.0))
    };

    let open_t = if as_tab {
        1.0
    } else {
        box_open_t(ctx, "settings", true)
    };
    let search_q = state.search_query.trim().to_string();
    let searching = !search_q.is_empty();

    let nav_items: [(SettingsTab, &str, IconKind); 11] = [
        (SettingsTab::Profiles, "Profiles", IconKind::Users),
        (SettingsTab::Appearance, "Appearance", IconKind::Palette),
        (SettingsTab::Privacy, "Privacy and security", IconKind::Shield),
        (SettingsTab::Performance, "Performance", IconKind::Gauge),
        (SettingsTab::Search, "Search engine", IconKind::Search),
        (SettingsTab::DefaultBrowser, "Default browser", IconKind::Globe),
        (SettingsTab::General, "On startup", IconKind::Power),
        (SettingsTab::Downloads, "Downloads", IconKind::Download),
        (SettingsTab::System, "System", IconKind::Sliders),
        (SettingsTab::Reset, "Reset settings", IconKind::RotateCcw),
        (SettingsTab::About, "About Cranium", IconKind::CraniumMark),
    ];

    let area_resp = Area::new(Id::unique("cranium_settings_page"))
        .fixed_pos(Pos2::new(page_rect.left(), page_rect.top() + (1.0 - open_t) * 6.0))
        .order(if as_tab {
            Order::Middle
        } else {
            Order::Foreground
        })
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.18, 1.0));
            let frame = egui::Frame::NONE
                .fill(cp.page_bg)
                .corner_radius(CornerRadius::same(corner_u8))
                .stroke(Stroke::new(1.0, pal.border_variant))
                .inner_margin(egui::Margin::ZERO);

            frame.show(ui, |ui| {
                ui.set_min_size(page_rect.size());
                ui.set_max_size(page_rect.size());

                let full_r = Rect::from_min_size(ui.cursor().min, page_rect.size());
                ui.allocate_space(page_rect.size());

                // 1. Cranium Settings Top Header (`56px`)
                let hdr_h = 56.0_f32;
                let hdr_r = Rect::from_min_size(full_r.min, egui::vec2(full_r.width(), hdr_h));
                ui.painter().rect_filled(
                    hdr_r,
                    CornerRadius {
                        nw: corner_u8,
                        ne: corner_u8,
                        sw: 0,
                        se: 0,
                    },
                    cp.toolbar_bg,
                );
                ui.painter().line_segment(
                    [hdr_r.left_bottom(), hdr_r.right_bottom()],
                    Stroke::new(1.0, cp.hairline),
                );

                // Left Cranium emblem + "Settings" heading
                draw_icon(
                    ui.painter(),
                    Pos2::new(hdr_r.left() + 26.0, hdr_r.center().y),
                    19.0,
                    IconKind::CraniumMark,
                    cp.accent,
                );
                ui.painter().text(
                    Pos2::new(hdr_r.left() + 46.0, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    "Settings",
                    font_medium(19.0),
                    cp.text_primary,
                );

                // Centered Chromium Full-Pill Search Box (`Search settings`)
                let search_w = (hdr_r.width() - 320.0).clamp(150.0, 620.0);
                let search_r = Rect::from_center_size(
                    Pos2::new(
                        (hdr_r.center().x + 28.0).min(hdr_r.right() - search_w * 0.5 - 52.0),
                        hdr_r.center().y,
                    ),
                    egui::vec2(search_w, 38.0),
                );
                ui.painter()
                    .rect_filled(search_r, CornerRadius::same(19), cp.search_bg);

                let mut s_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(search_r.shrink2(egui::vec2(14.0, 4.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                s_ui.spacing_mut().item_spacing.x = 10.0;
                let (sic_r, _) = s_ui.allocate_exact_size(egui::vec2(16.0, 20.0), Sense::hover());
                draw_icon(
                    s_ui.painter(),
                    sic_r.center(),
                    15.0,
                    IconKind::Search,
                    cp.text_secondary,
                );
                let clear_btn_w = if state.search_query.is_empty() { 0.0 } else { 24.0 };
                let s_edit_w = (s_ui.available_width() - clear_btn_w - 4.0).max(60.0);
                s_ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .id(Id::unique("chrome_settings_search"))
                        .frame(egui::Frame::NONE)
                        .font(FontId::proportional(13.5))
                        .text_color(cp.text_primary)
                        .desired_width(s_edit_w)
                        .hint_text(
                            egui::RichText::new("Search settings")
                                .font(FontId::proportional(13.5))
                                .color(cp.text_secondary),
                        ),
                );
                if !state.search_query.is_empty()
                    && icon_button(
                        &mut s_ui,
                        "chrome_set_clear_q",
                        IconKind::Close,
                        22.0,
                        cp.text_secondary,
                        cp.hover_bg,
                        true,
                        "Clear search",
                    )
                    .clicked()
                {
                    state.search_query.clear();
                }

                // Right Close button
                let close_r = Rect::from_center_size(
                    Pos2::new(hdr_r.right() - 28.0, hdr_r.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let close_resp = ui.interact(
                    close_r,
                    ui.scope_id().with("chrome_set_close"),
                    Sense::click(),
                );
                if close_resp.hovered() {
                    ui.painter()
                        .rect_filled(close_r, CornerRadius::same(14), cp.hover_bg);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                draw_icon(
                    ui.painter(),
                    close_r.center(),
                    15.0,
                    IconKind::Close,
                    cp.text_secondary,
                );
                if close_resp.clicked() {
                    if let Some(tid) = close_tab_id {
                        actions.push(UiAction::CloseTab(tid.to_string()));
                    } else {
                        actions.push(UiAction::SetOverlay(OverlayKind::None));
                    }
                }
                close_resp.on_hover_text(if as_tab {
                    "Close Settings tab (Ctrl+W)"
                } else {
                    "Close Settings (Esc)"
                });

                // 2. Left Sidebar Navigation (`244px`, or horizontal pill strip on compact < 720px windows)
                let mut body_top = hdr_r.bottom();
                let show_rail = full_r.width() >= 720.0;
                let rail_w = if show_rail { 244.0 } else { 0.0 };

                if show_rail {
                    let rail_r = Rect::from_min_max(
                        Pos2::new(full_r.left(), body_top + 12.0),
                        Pos2::new(full_r.left() + rail_w - 8.0, full_r.bottom() - 12.0),
                    );
                    let mut rail_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rail_r)
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    rail_ui.spacing_mut().item_spacing.y = 2.0;

                    for (id, label, icon) in nav_items {
                        let selected = !searching && effective_tab == id;
                        let (row_r, resp) = rail_ui.allocate_exact_size(
                            egui::vec2(rail_ui.available_width(), 38.0),
                            Sense::click(),
                        );
                        let half_pill = CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: 19,
                            se: 19,
                        };
                        if selected {
                            rail_ui
                                .painter()
                                .rect_filled(row_r, half_pill, cp.nav_active_bg);
                        } else if resp.hovered() {
                            rail_ui.painter().rect_filled(row_r, half_pill, cp.hover_bg);
                        }
                        let ic_col = if selected {
                            cp.nav_active_fg
                        } else {
                            cp.text_secondary
                        };
                        draw_icon(
                            rail_ui.painter(),
                            Pos2::new(row_r.left() + 26.0, row_r.center().y),
                            17.0,
                            icon,
                            ic_col,
                        );
                        rail_ui.painter().text(
                            Pos2::new(row_r.left() + 52.0, row_r.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            font_medium(13.2),
                            if selected { cp.nav_active_fg } else { cp.text_primary },
                        );
                        if resp.hovered() {
                            rail_ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            state.search_query.clear();
                            state.subpage = SettingsSubpage::None;
                            state.confirm_reset = false;
                            state.confirm_clear = false;
                            state.active_tab = id;
                            if !as_tab {
                                actions.push(UiAction::SetOverlay(OverlayKind::Settings(id)));
                            }
                        }
                    }
                } else {
                    // Compact horizontal category switcher so small windows can access every section
                    let strip_r = Rect::from_min_size(
                        Pos2::new(full_r.left(), body_top),
                        egui::vec2(full_r.width(), 40.0),
                    );
                    body_top = strip_r.bottom();
                    ui.painter().line_segment(
                        [strip_r.left_bottom(), strip_r.right_bottom()],
                        Stroke::new(1.0, cp.hairline),
                    );
                    let mut strip_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(strip_r.shrink2(egui::vec2(10.0, 5.0)))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    egui::ScrollArea::horizontal()
                        .id_salt("compact_settings_tabs")
                        .show(&mut strip_ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (id, label, icon) in nav_items {
                                let selected = !searching && effective_tab == id;
                                let w = (label.len() as f32 * 6.8 + 34.0).max(74.0);
                                let (r, resp) =
                                    ui.allocate_exact_size(egui::vec2(w, 28.0), Sense::click());
                                ui.painter().rect_filled(
                                    r,
                                    CornerRadius::same(14),
                                    if selected {
                                        cp.nav_active_bg
                                    } else if resp.hovered() {
                                        cp.hover_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    },
                                );
                                draw_icon(
                                    ui.painter(),
                                    Pos2::new(r.left() + 14.0, r.center().y),
                                    13.5,
                                    icon,
                                    if selected { cp.nav_active_fg } else { cp.text_secondary },
                                );
                                ui.painter().text(
                                    Pos2::new(r.left() + 26.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    FontId::proportional(11.8),
                                    if selected { cp.nav_active_fg } else { cp.text_primary },
                                );
                                if resp.clicked() {
                                    state.search_query.clear();
                                    state.subpage = SettingsSubpage::None;
                                    state.active_tab = id;
                                    if !as_tab {
                                        actions.push(UiAction::SetOverlay(OverlayKind::Settings(id)));
                                    }
                                }
                            }
                        });
                }

                // 3. Centered Settings Content Column (`680px` max width)
                let avail_main_left = full_r.left() + rail_w + 18.0;
                let avail_main_w = (full_r.right() - 22.0 - avail_main_left).max(240.0);
                let col_w = avail_main_w.min(680.0);
                let col_x = avail_main_left + ((avail_main_w - col_w) * 0.5).max(0.0);
                let main_r = Rect::from_min_max(
                    Pos2::new(col_x, body_top + 4.0),
                    Pos2::new(col_x + col_w, full_r.bottom() - 8.0),
                );
                let mut main_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(main_r)
                        .layout(Layout::top_down(Align::LEFT)),
                );

                egui::ScrollArea::vertical()
                    .id_salt("chrome_settings_scroll")
                    .max_height(main_r.height())
                    .show(&mut main_ui, |ui| {
                        ui.set_width(col_w);

                        // Subpages (`cr-subpage` back navigation header)
                        if !searching && state.subpage != SettingsSubpage::None {
                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                if icon_button(
                                    ui,
                                    "subpage_back",
                                    IconKind::Back,
                                    28.0,
                                    cp.text_primary,
                                    cp.hover_bg,
                                    true,
                                    "Back",
                                )
                                .clicked()
                                {
                                    state.subpage = SettingsSubpage::None;
                                }
                                ui.add_space(6.0);
                                let sub_title = match state.subpage {
                                    SettingsSubpage::Services => "Privacy & Network Services",
                                    SettingsSubpage::Shortcuts => "Shortcuts",
                                    SettingsSubpage::None => "",
                                };
                                ui.label(
                                    egui::RichText::new(sub_title)
                                        .font(font_medium(15.0))
                                        .color(cp.text_primary),
                                );
                            });
                            ui.add_space(12.0);
                            match state.subpage {
                                SettingsSubpage::Services => {
                                    chrome_card(ui, &cp, |ui| {
                                        chrome_row(
                                            ui,
                                            "Built-in uBlock / tracker blocking",
                                            "Block third-party ads and trackers at the CEF network layer",
                                            &cp,
                                            |ui| {
                                                if chrome_toggle(ui, "sub_ubo", settings.ad_block_enabled, &cp).clicked() {
                                                    actions.push(UiAction::UpdateAdBlock(!settings.ad_block_enabled));
                                                }
                                            },
                                        );
                                        chrome_divider(ui, &cp);
                                        chrome_row(
                                            ui,
                                            "Search suggestions",
                                            "Fetch live search completions while typing in the address bar",
                                            &cp,
                                            |ui| {
                                                if chrome_toggle(ui, "sub_sugg", settings.search_suggestions_enabled, &cp).clicked() {
                                                    actions.push(UiAction::UpdateSearchSuggestions(!settings.search_suggestions_enabled));
                                                }
                                            },
                                        );
                                        chrome_divider(ui, &cp);
                                        chrome_row(
                                            ui,
                                            "Global Privacy Control",
                                            "Tell websites not to sell or share your personal data",
                                            &cp,
                                            |ui| {
                                                if chrome_toggle(ui, "sub_gpc", settings.global_privacy_control, &cp).clicked() {
                                                    actions.push(UiAction::UpdateGlobalPrivacyControl(!settings.global_privacy_control));
                                                }
                                            },
                                        );
                                        chrome_divider(ui, &cp);
                                        chrome_row(
                                            ui,
                                            "Send a \"Do Not Track\" request",
                                            "Include the DNT header with browsing traffic",
                                            &cp,
                                            |ui| {
                                                if chrome_toggle(ui, "sub_dnt", settings.do_not_track, &cp).clicked() {
                                                    actions.push(UiAction::UpdateDoNotTrack(!settings.do_not_track));
                                                }
                                            },
                                        );
                                    });
                                }
                                SettingsSubpage::Shortcuts => {
                                    chrome_card(ui, &cp, |ui| {
                                        let len = settings.shortcuts.len();
                                        for (idx, sc) in settings.shortcuts.iter().enumerate() {
                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                ui.set_min_height(30.0);
                                                ui.label(
                                                    egui::RichText::new(&sc.label)
                                                        .font(FontId::proportional(13.0))
                                                        .color(cp.text_primary),
                                                );
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    let chip_w = (sc.accelerator.len() as f32 * 6.8 + 16.0).max(52.0);
                                                    let (kr, _) = ui.allocate_exact_size(egui::vec2(chip_w, 22.0), Sense::hover());
                                                    draw_key_chip(ui.painter(), kr.left_center(), &sc.accelerator, pal);
                                                });
                                            });
                                            ui.add_space(6.0);
                                            if idx + 1 < len {
                                                chrome_divider(ui, &cp);
                                            }
                                        }
                                    });
                                }
                                SettingsSubpage::None => {}
                            }
                            ui.add_space(24.0);
                            return;
                        }

                        // 1. Profiles (focuses on local Profiles)
                        if (searching || effective_tab == SettingsTab::Profiles)
                            && matches_filter(&search_q, &["profile", "profiles", "avatar", "account", "space"])
                        {
                            chrome_section_title(ui, "Profiles", &cp);
                            chrome_card(ui, &cp, |ui| {
                                for (idx, p) in profiles.iter().enumerate() {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.set_min_height(36.0);
                                        let c = Color32::from_rgb(p.color[0], p.color[1], p.color[2]);
                                        let (dot_r, dot_resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                                        ui.painter().circle_filled(dot_r.center(), 7.5, c);
                                        if dot_resp.hovered() {
                                            ui.painter().circle_stroke(dot_r.center(), 10.0, Stroke::new(1.2, cp.hairline));
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if dot_resp.clicked() {
                                            let cur_i = PROFILE_SWATCHES.iter().position(|sw| *sw == p.color).unwrap_or(0);
                                            actions.push(UiAction::UpdateProfileColor {
                                                id: p.id.clone(),
                                                color: PROFILE_SWATCHES[(cur_i + 1) % PROFILE_SWATCHES.len()],
                                            });
                                        }
                                        dot_resp.on_hover_text("Cycle profile color");

                                        ui.label(
                                            egui::RichText::new(&p.name)
                                                .font(FontId::proportional(13.5))
                                                .color(cp.text_primary),
                                        );
                                        if p.is_default {
                                            ui.label(
                                                egui::RichText::new("Active")
                                                    .font(FontId::proportional(11.8))
                                                    .color(cp.text_secondary),
                                            );
                                        } else {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if chrome_outline_button(ui, "Remove", 74.0, true, &cp).clicked() {
                                                    actions.push(UiAction::DeleteProfile(p.id.clone()));
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(6.0);
                                    if idx + 1 < profiles.len() {
                                        chrome_divider(ui, &cp);
                                    }
                                }
                                chrome_divider(ui, &cp);
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    for &sw in PROFILE_SWATCHES {
                                        let sel = state.new_profile_color == sw;
                                        let (sr, sresp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
                                        ui.painter().circle_filled(
                                            sr.center(),
                                            if sel { 6.2 } else { 5.0 },
                                            Color32::from_rgb(sw[0], sw[1], sw[2]),
                                        );
                                        if sel {
                                            ui.painter().circle_stroke(sr.center(), 8.2, Stroke::new(1.4, cp.accent));
                                        }
                                        if sresp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if sresp.clicked() {
                                            state.new_profile_color = sw;
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let mut enter_submit = false;
                                    egui::Frame::NONE
                                        .fill(cp.search_bg)
                                        .corner_radius(CornerRadius::same(6))
                                        .stroke(Stroke::new(1.0, cp.hairline))
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            let te = ui.add(
                                                egui::TextEdit::singleline(&mut state.new_profile_name)
                                                    .frame(egui::Frame::NONE)
                                                    .hint_text("Profile name")
                                                    .desired_width(220.0),
                                            );
                                            if te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                                enter_submit = true;
                                            }
                                        });
                                    let can_add = !state.new_profile_name.trim().is_empty();
                                    let (add_r, add_resp) = ui.allocate_exact_size(egui::vec2(96.0, 30.0), Sense::click());
                                    ui.painter().rect(
                                        add_r,
                                        CornerRadius::same(15),
                                        if can_add { cp.accent } else { cp.search_bg },
                                        Stroke::new(1.0, cp.hairline),
                                        StrokeKind::Inside,
                                    );
                                    ui.painter().text(
                                        add_r.center(),
                                        Align2::CENTER_CENTER,
                                        "Add profile",
                                        font_medium(12.0),
                                        if can_add { cp.on_accent } else { cp.text_secondary },
                                    );
                                    if can_add && add_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if (add_resp.clicked() || enter_submit) && can_add {
                                        actions.push(UiAction::CreateProfile {
                                            name: state.new_profile_name.trim().to_string(),
                                            color: state.new_profile_color,
                                        });
                                        state.new_profile_name.clear();
                                    }
                                });
                                ui.add_space(10.0);
                            });
                        }

                        // 2. Appearance and Behavior
                        if (searching || effective_tab == SettingsTab::Appearance)
                            && matches_filter(
                                &search_q,
                                &[
                                    "appearance",
                                    "behavior",
                                    "layout",
                                    "sidebar",
                                    "rounded frame",
                                    "favorites",
                                    "theme",
                                    "dark",
                                    "light",
                                    "address bar",
                                    "material",
                                    "acrylic",
                                    "mica",
                                    "tabbed",
                                    "mru",
                                    "ctrl+tab",
                                    "new tab",
                                ],
                            )
                        {
                            chrome_section_title(ui, "Appearance", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Mode",
                                    "Follow system Dark/Light mode or choose explicitly",
                                    &cp,
                                    |ui| {
                                        if let Some(m) = dh_segmented(
                                            ui,
                                            "c_theme_seg",
                                            &[
                                                (ThemeMode::System, "System"),
                                                (ThemeMode::Dark, "Dark"),
                                                (ThemeMode::Light, "Light"),
                                            ],
                                            settings.theme,
                                            pal,
                                        ) {
                                            actions.push(UiAction::UpdateTheme(m));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                draw_layout_preview_cards(
                                    ui,
                                    settings.tab_layout,
                                    settings.sidebar_side,
                                    &cp,
                                    actions,
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Show a rounded frame around web contents",
                                    "Subtle 8px rounded corners around active web pages",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "c_rounded_tog", settings.rounded_web_frame, &cp).clicked() {
                                            actions.push(UiAction::UpdateRoundedWebFrame(!settings.rounded_web_frame));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Address bar placement",
                                    "Show the address bar pill inside the sidebar or top toolbar",
                                    &cp,
                                    |ui| {
                                        if let Some(p) = dh_segmented(
                                            ui,
                                            "c_addr_seg",
                                            &[
                                                (AddressBarPlacement::Sidebar, "Sidebar"),
                                                (AddressBarPlacement::Toolbar, "Toolbar"),
                                            ],
                                            settings.address_bar_placement,
                                            pal,
                                        ) {
                                            actions.push(UiAction::UpdateAddressBarPlacement(p));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Match favorites across spaces",
                                    "Keep the same pinned favorite tiles synced across all Spaces",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "c_shared_fav_tog", settings.shared_favorites_across_spaces, &cp).clicked() {
                                            actions.push(UiAction::UpdateSharedFavorites(!settings.shared_favorites_across_spaces));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Native window frame material",
                                    "Windows 11 DWM backdrop material behind translucent surfaces",
                                    &cp,
                                    |ui| {
                                        if let Some(v) = dh_segmented(
                                            ui,
                                            "c_vib_seg",
                                            &[
                                                (VibrancyMaterial::Acrylic, "Acrylic"),
                                                (VibrancyMaterial::Mica, "Mica"),
                                                (VibrancyMaterial::Tabbed, "Tabbed"),
                                            ],
                                            settings.vibrancy_material,
                                            pal,
                                        ) {
                                            actions.push(UiAction::UpdateVibrancy(v));
                                        }
                                    },
                                );
                            });

                            chrome_section_title(ui, "Behavior", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Open new tab next to active tab",
                                    "Insert newly opened tabs adjacent to your current tab",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "b_next_tab", settings.open_new_tab_next_to_active, &cp).clicked() {
                                            actions.push(UiAction::UpdateOpenNewTabNext(!settings.open_new_tab_next_to_active));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Cycle through tabs in recently used order with Ctrl+Tab",
                                    "Switch Ctrl+Tab between MRU history order and visual sidebar order",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "b_mru", settings.mru_tab_cycling, &cp).clicked() {
                                            actions.push(UiAction::UpdateMruTabCycling(!settings.mru_tab_cycling));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Translucent sidebar backdrop",
                                    "Allow subtle frame material tint through sidebar chrome",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "b_trans_sb", settings.translucent_sidebar, &cp).clicked() {
                                            actions.push(UiAction::UpdateTranslucentSidebar(!settings.translucent_sidebar));
                                        }
                                    },
                                );
                            });
                        }

                        // 3. Privacy and security
                        if (searching || effective_tab == SettingsTab::Privacy)
                            && matches_filter(
                                &search_q,
                                &["privacy", "security", "ad", "tracker", "block", "history", "clear", "dnt", "gpc", "services"],
                            )
                        {
                            chrome_section_title(ui, "Privacy and security", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Delete browsing data",
                                    &format!("{history_count} local history entries stored on device"),
                                    &cp,
                                    |ui| {
                                        if state.confirm_clear {
                                            ui.horizontal(|ui| {
                                                if chrome_outline_button(ui, "Cancel", 68.0, false, &cp).clicked() {
                                                    state.confirm_clear = false;
                                                }
                                                if chrome_outline_button(ui, "Confirm", 78.0, true, &cp).clicked() {
                                                    state.confirm_clear = false;
                                                    actions.push(UiAction::ClearHistoryRange(0));
                                                }
                                            });
                                        } else if chrome_outline_button(ui, "Delete data", 104.0, false, &cp).clicked() {
                                            state.confirm_clear = true;
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Built-in tracker and ad blocker",
                                    "Block third-party ad and analytics requests at the network layer",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "c_adblock_tog", settings.ad_block_enabled, &cp).clicked() {
                                            actions.push(UiAction::UpdateAdBlock(!settings.ad_block_enabled));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Global Privacy Control",
                                    "Tell websites not to sell or share your personal data",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "c_gpc_tog", settings.global_privacy_control, &cp).clicked() {
                                            actions.push(UiAction::UpdateGlobalPrivacyControl(!settings.global_privacy_control));
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                if chrome_link_row(
                                    ui,
                                    "priv_services_link",
                                    Some(IconKind::Shield),
                                    "Privacy & Network Services",
                                    "Manage network requests for search suggestions, filter lists, and headers",
                                    &cp,
                                )
                                .clicked()
                                {
                                    state.subpage = SettingsSubpage::Services;
                                }
                            });
                        }

                        // 4. Performance
                        if (searching || effective_tab == SettingsTab::Performance)
                            && matches_filter(&search_q, &["performance", "memory", "saver", "sleep", "hibernation", "ram"])
                        {
                            chrome_section_title(ui, "Performance", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Memory saver",
                                    "Frees up memory from inactive Today tabs after idle minutes",
                                    &cp,
                                    |ui| {
                                        if let Some(m) = dh_segmented(
                                            ui,
                                            "c_hib_seg",
                                            &[
                                                (10_u32, "10m"),
                                                (20, "20m"),
                                                (60, "60m"),
                                                (0, "Off"),
                                            ],
                                            settings.hibernation_minutes,
                                            pal,
                                        ) {
                                            actions.push(UiAction::UpdateHibernation(m));
                                        }
                                    },
                                );
                            });
                        }

                        // 5. Search engine
                        if (searching || effective_tab == SettingsTab::Search)
                            && matches_filter(&search_q, &["search", "google", "duckduckgo", "bing", "brave", "perplexity", "suggest"])
                        {
                            chrome_section_title(ui, "Search engine", &cp);
                            chrome_card(ui, &cp, |ui| {
                                let engines = [
                                    SearchEngineId::Google,
                                    SearchEngineId::DuckDuckGo,
                                    SearchEngineId::Bing,
                                    SearchEngineId::Brave,
                                    SearchEngineId::Perplexity,
                                ];
                                for (idx, id) in engines.iter().enumerate() {
                                    let eng = get_search_engine(*id);
                                    if chrome_radio_row(ui, eng.name, "", settings.search_engine == *id, &cp).clicked() {
                                        actions.push(UiAction::UpdateSearchEngine(*id));
                                    }
                                    if idx + 1 < engines.len() {
                                        chrome_divider(ui, &cp);
                                    }
                                }
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Improve search suggestions",
                                    "Show live autocomplete suggestions as you type in the command bar",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "c_sugg_tog", settings.search_suggestions_enabled, &cp).clicked() {
                                            actions.push(UiAction::UpdateSearchSuggestions(!settings.search_suggestions_enabled));
                                        }
                                    },
                                );
                            });
                        }

                        // 6. Default browser
                        if (searching || effective_tab == SettingsTab::DefaultBrowser)
                            && matches_filter(&search_q, &["default", "browser", "windows", "apps"])
                        {
                            chrome_section_title(ui, "Default browser", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Make Cranium your default browser",
                                    "Open Windows Default Apps to assign HTTP/HTTPS links to Cranium",
                                    &cp,
                                    |ui| {
                                        if chrome_outline_button(ui, "Make default", 104.0, false, &cp).clicked() {
                                            actions.push(UiAction::OpenDefaultAppsSettings);
                                        }
                                    },
                                );
                            });
                        }

                        // 7. On startup
                        if (searching || effective_tab == SettingsTab::General)
                            && matches_filter(&search_q, &["startup", "home", "url", "continue", "open", "specific page"])
                        {
                            chrome_section_title(ui, "On startup", &cp);
                            chrome_card(ui, &cp, |ui| {
                                if chrome_radio_row(
                                    ui,
                                    "Open the New Tab page",
                                    "",
                                    settings.startup_mode == StartupMode::NewTab,
                                    &cp,
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::UpdateStartupMode(StartupMode::NewTab));
                                }
                                chrome_divider(ui, &cp);
                                if chrome_radio_row(
                                    ui,
                                    "Continue where you left off",
                                    "Restore open Spaces, folders, and tabs on launch",
                                    settings.startup_mode == StartupMode::Continue,
                                    &cp,
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::UpdateStartupMode(StartupMode::Continue));
                                }
                                chrome_divider(ui, &cp);
                                if chrome_radio_row(
                                    ui,
                                    "Open a specific page or set of pages",
                                    "Uses your configured home page below",
                                    settings.startup_mode == StartupMode::SpecificPage,
                                    &cp,
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::UpdateStartupMode(StartupMode::SpecificPage));
                                }
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Home page URL",
                                    "Opened for new folder tabs and Specific Page startup",
                                    &cp,
                                    |ui| {
                                        egui::Frame::NONE
                                            .fill(cp.search_bg)
                                            .corner_radius(CornerRadius::same(6))
                                            .stroke(Stroke::new(1.0, cp.hairline))
                                            .inner_margin(egui::Margin::symmetric(10, 6))
                                            .show(ui, |ui| {
                                                let resp = ui.add(
                                                    egui::TextEdit::singleline(&mut settings.home_url)
                                                        .frame(egui::Frame::NONE)
                                                        .font(font_mono(12.0))
                                                        .desired_width(210.0),
                                                );
                                                let enter = resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                                if resp.lost_focus() || enter {
                                                    let trimmed = settings.home_url.trim().to_string();
                                                    let norm = if trimmed.is_empty() {
                                                        "https://www.google.com".to_string()
                                                    } else {
                                                        trimmed
                                                    };
                                                    settings.home_url = norm.clone();
                                                    actions.push(UiAction::UpdateHomeUrl(norm));
                                                }
                                            });
                                    },
                                );
                            });
                        }

                        // 8. Downloads
                        if (searching || effective_tab == SettingsTab::Downloads)
                            && matches_filter(&search_q, &["downloads", "folder", "save", "location", "ask"])
                        {
                            chrome_section_title(ui, "Downloads", &cp);
                            chrome_card(ui, &cp, |ui| {
                                let dl_dir_display = directories::UserDirs::new()
                                    .and_then(|u| u.download_dir().map(|p| p.display().to_string()))
                                    .unwrap_or_else(|| "Downloads".to_string());
                                chrome_row(
                                    ui,
                                    "Location",
                                    &dl_dir_display,
                                    &cp,
                                    |ui| {
                                        if chrome_outline_button(ui, "Open folder", 98.0, false, &cp).clicked() {
                                            actions.push(UiAction::OpenDownloadFolder);
                                        }
                                    },
                                );
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Ask where to save each file before downloading",
                                    "Prompt for file destination before saving downloads",
                                    &cp,
                                    |ui| {
                                        if chrome_toggle(ui, "dl_ask_tog", settings.ask_download_location, &cp).clicked() {
                                            actions.push(UiAction::UpdateAskDownloadLocation(!settings.ask_download_location));
                                        }
                                    },
                                );
                            });
                        }

                        // 9. System (incl. Shortcuts subpage entry)
                        if (searching || effective_tab == SettingsTab::System)
                            && matches_filter(&search_q, &["system", "shortcuts", "keyboard", "keybind", "hardware", "vibrancy"])
                        {
                            chrome_section_title(ui, "System", &cp);
                            chrome_card(ui, &cp, |ui| {
                                if chrome_link_row(
                                    ui,
                                    "sys_shortcuts_link",
                                    Some(IconKind::Keyboard),
                                    "Keyboard shortcuts",
                                    "View browser keybinds across tabs, Spaces, navigation, and split view",
                                    &cp,
                                )
                                .clicked()
                                {
                                    state.subpage = SettingsSubpage::Shortcuts;
                                }
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Use hardware-accelerated window backdrop",
                                    "Windows DWM Mica / Acrylic GPU composition",
                                    &cp,
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{:?}", settings.vibrancy_material))
                                                .font(FontId::proportional(12.2))
                                                .color(cp.text_secondary),
                                        );
                                    },
                                );
                            });
                        }

                        // 10. Reset settings
                        if (searching || effective_tab == SettingsTab::Reset)
                            && matches_filter(&search_q, &["reset", "restore", "defaults", "original"])
                        {
                            chrome_section_title(ui, "Reset settings", &cp);
                            chrome_card(ui, &cp, |ui| {
                                chrome_row(
                                    ui,
                                    "Restore settings to their original defaults",
                                    "Resets layout, theme, search engine, startup, and privacy toggles (keeps tabs and Spaces)",
                                    &cp,
                                    |ui| {
                                        if state.confirm_reset {
                                            ui.horizontal(|ui| {
                                                if chrome_outline_button(ui, "Cancel", 68.0, false, &cp).clicked() {
                                                    state.confirm_reset = false;
                                                }
                                                if chrome_outline_button(ui, "Reset settings", 112.0, true, &cp).clicked() {
                                                    state.confirm_reset = false;
                                                    actions.push(UiAction::ResetAllSettings);
                                                }
                                            });
                                        } else if chrome_outline_button(ui, "Reset settings", 112.0, false, &cp).clicked() {
                                            state.confirm_reset = true;
                                        }
                                    },
                                );
                            });
                        }

                        // 11. About Cranium
                        if (searching || effective_tab == SettingsTab::About)
                            && matches_filter(&search_q, &["about", "version", "cranium", "chromium", "cef"])
                        {
                            chrome_section_title(ui, "About Cranium", &cp);
                            chrome_card(ui, &cp, |ui| {
                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    let (logo_r, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), Sense::hover());
                                    draw_icon(ui.painter(), logo_r.center(), 26.0, IconKind::CraniumMark, cp.accent);
                                    ui.add_space(8.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new("Cranium Browser")
                                                .font(font_medium(15.5))
                                                .color(cp.text_primary),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Version {}  ·  Cranium Native Engine (Windows)",
                                                env!("CARGO_PKG_VERSION")
                                            ))
                                            .font(FontId::proportional(12.2))
                                            .color(cp.text_secondary),
                                        );
                                    });
                                });
                                ui.add_space(10.0);
                                chrome_divider(ui, &cp);
                                chrome_row(
                                    ui,
                                    "Engine & UI Architecture",
                                    "Rust + eframe/wgpu Cranium shell · Multi-threaded Embedded Browser Engine",
                                    &cp,
                                    |_| {},
                                );
                            });
                        }

                        ui.add_space(24.0);
                    });
            });
        });
    if !as_tab {
        crate::ui::record_overlay_cutout(ctx, area_resp.response.rect, corner_u8 as f32);
    }
}
