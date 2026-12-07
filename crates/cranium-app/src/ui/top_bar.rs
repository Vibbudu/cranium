use cranium_core::{LibraryTab, OverlayKind, SettingsTab, Space, Tab};
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::favicons::FaviconCache;
use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_favicon_or_fallback, draw_icon, icon_button, IconKind};
use crate::ui::theme::{font_url, CraniumPalette};
use crate::ui::window_controls::{draw_windows_caption_controls, WindowButtonAction};

fn hostname_label(url: &str) -> String {
    if url.is_empty() || url == "about:blank" {
        return "New Tab".to_string();
    }
    let after = url.split("://").nth(1).unwrap_or(url);
    let host = after.split('/').next().unwrap_or(after);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

#[allow(clippy::too_many_arguments)]
pub fn draw_top_bar(
    ui: &mut Ui,
    pal: &CraniumPalette,
    rect: cranium_core::Rect,
    is_focused: bool,
    is_maximized: bool,
    is_collapsed_strip: bool,
    active_space: Option<&Space>,
    tabs: &[Tab],
    active_tab: Option<&Tab>,
    favicons: &mut FaviconCache,
    actions: &mut Vec<UiAction>,
) {
    let area_rect = Rect::from_min_size(Pos2::new(rect.x, rect.y), egui::vec2(rect.width, rect.height));
    // Seamless Space backdrop continuity (matches collapsed sidebar strip & pane toolbar)

    let cap_w = 138.0_f32.min(area_rect.width());
    let right_tools_w = 92.0_f32.min((area_rect.width() - cap_w - 60.0).max(0.0));
    let tools_rect = Rect::from_min_max(
        Pos2::new(
            (area_rect.right() - cap_w - 6.0 - right_tools_w).max(area_rect.left() + 8.0),
            area_rect.top() + 4.0,
        ),
        Pos2::new((area_rect.right() - cap_w - 6.0).max(area_rect.left() + 8.0), area_rect.bottom() - 4.0),
    );
    let inner_right = (tools_rect.left() - 6.0).max(area_rect.left() + 40.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(
                Pos2::new(area_rect.left() + 8.0, area_rect.top() + 4.0),
                Pos2::new(inner_right, area_rect.bottom() - 4.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let cap_parent = ui;
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 4.0;

    if is_collapsed_strip
        && icon_button(
            ui,
            "top_expand_sb",
            IconKind::SidebarToggle,
            26.0,
            pal.text_secondary,
            pal.hover_bg,
            true,
            "Show Sidebar (Ctrl+S)",
        )
        .clicked()
    {
        actions.push(UiAction::ToggleSidebar);
    }

    let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
    let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
    let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

    if icon_button(
        ui,
        "top_back",
        IconKind::Back,
        26.0,
        pal.text_secondary,
        pal.hover_bg,
        can_back,
        "Back (Alt+Left)",
    )
    .clicked()
    {
        actions.push(UiAction::GoBack);
    }
    if icon_button(
        ui,
        "top_fwd",
        IconKind::Forward,
        26.0,
        pal.text_secondary,
        pal.hover_bg,
        can_fwd,
        "Forward (Alt+Right)",
    )
    .clicked()
    {
        actions.push(UiAction::GoForward);
    }
    if icon_button(
        ui,
        "top_reload",
        if is_loading { IconKind::Stop } else { IconKind::Reload },
        26.0,
        pal.text_secondary,
        pal.hover_bg,
        true,
        if is_loading { "Stop" } else { "Reload (Ctrl+R)" },
    )
    .clicked()
    {
        if is_loading {
            actions.push(UiAction::StopLoad);
        } else {
            actions.push(UiAction::Reload { hard: false });
        }
    }

    // Horizontal Tab Strip when tabLayout == Top (leaves room for + New Tab and URL pill even at narrow widths)
    if !is_collapsed_strip {
        let space_id = active_space.map(|s| s.id.as_str()).unwrap_or("");
        let mut space_tabs: Vec<&Tab> = tabs.iter().filter(|t| t.space_id == space_id).collect();
        space_tabs.sort_by_key(|t| t.order);

        let min_reserved = 152.0; // + New Tab (30) + compact URL pill (100) + spacing
        let tabs_max_w = (ui.available_width() - min_reserved).max(0.0);
        if tabs_max_w >= 72.0 {
            egui::ScrollArea::horizontal()
                .max_width(tabs_max_w)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for tab in space_tabs {
                        let selected =
                            active_space.and_then(|s| s.active_tab_id.as_deref()) == Some(tab.id.as_str());
                        let label = if tab.title.is_empty() {
                            hostname_label(&tab.url)
                        } else {
                            tab.title.chars().take(18).collect()
                        };
                        let tab_w = if tabs_max_w < 220.0 { 104.0 } else { 138.0 };
                        let (tab_r, resp) =
                            ui.allocate_exact_size(egui::vec2(tab_w, 28.0), Sense::click());
                        let fill = if selected {
                            pal.active_bg
                        } else if resp.hovered() {
                            pal.hover_bg
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(1.0, pal.hairline)
                        } else {
                            Stroke::NONE
                        };
                        ui.painter()
                            .rect(tab_r, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);

                        let fav = favicons.texture_for_url_at(ui.ctx(), &tab.url, 14.0);
                        draw_favicon_or_fallback(
                            ui.painter(),
                            Pos2::new(tab_r.left() + 14.0, tab_r.center().y),
                            14.0,
                            fav.as_ref(),
                            if selected {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        let clip = Rect::from_min_max(
                            Pos2::new(tab_r.left() + 26.0, tab_r.top()),
                            Pos2::new(tab_r.right() - 8.0, tab_r.bottom()),
                        );
                        ui.painter().with_clip_rect(clip).text(
                            Pos2::new(clip.left(), tab_r.center().y),
                            Align2::LEFT_CENTER,
                            &label,
                            FontId::proportional(12.2),
                            if selected {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if resp.clicked() {
                            actions.push(UiAction::ActivateTab(tab.id.clone()));
                        }
                        if resp.middle_clicked() {
                            actions.push(UiAction::CloseTab(tab.id.clone()));
                        }
                    }
                    if icon_button(
                        ui,
                        "top_new_tab",
                        IconKind::Plus,
                        26.0,
                        pal.text_secondary,
                        pal.hover_bg,
                        true,
                        "New Tab (Ctrl+T)",
                    )
                    .clicked()
                    {
                        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                            initial_query: String::new(),
                        }));
                    }
                });
        } else if icon_button(
            ui,
            "top_new_tab_compact",
            IconKind::Plus,
            26.0,
            pal.text_secondary,
            pal.hover_bg,
            true,
            "New Tab (Ctrl+T)",
        )
        .clicked()
        {
            actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                initial_query: String::new(),
            }));
        }
    } else if icon_button(
        ui,
        "top_collapsed_new_tab",
        IconKind::Plus,
        26.0,
        pal.text_secondary,
        pal.hover_bg,
        true,
        "New Tab (Ctrl+T)",
    )
    .clicked()
    {
        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
            initial_query: String::new(),
        }));
    }

    // Centered URL Omnibox Pill (clamped strictly to remaining bar room before right tools)
    let avail_after_left = ui.available_width().max(56.0);
    let max_pill = if is_collapsed_strip { 320.0 } else { 220.0 };
    let pill_w = (avail_after_left - 24.0).clamp(56.0, max_pill).min(avail_after_left);
    let url_text = active_tab
        .map(|t| hostname_label(&t.url))
        .unwrap_or_else(|| "Search or Enter URL…".to_string());
    let (pill_rect, pill_resp) = ui.allocate_exact_size(egui::vec2(pill_w, 26.0), Sense::click());
    let pill_fill = if pill_resp.hovered() {
        pal.pill_hover_fill
    } else {
        pal.pill_fill
    };
    ui.painter().rect(
        pill_rect,
        CornerRadius::same(8),
        pill_fill,
        Stroke::new(1.0, pal.hairline),
        StrokeKind::Inside,
    );
    let insecure = active_tab.map(|t| !t.ssl.secure && !t.url.is_empty() && t.url != "about:blank").unwrap_or(false);
    let text_left = if insecure {
        draw_icon(
            ui.painter(),
            Pos2::new(pill_rect.left() + 14.0, pill_rect.center().y),
            12.0,
            IconKind::Warning,
            Color32::from_rgb(245, 175, 50),
        );
        pill_rect.left() + 26.0
    } else {
        pill_rect.left() + 11.0
    };
    ui.painter()
        .with_clip_rect(Rect::from_min_max(
            Pos2::new(text_left, pill_rect.top()),
            Pos2::new(pill_rect.right() - 10.0, pill_rect.bottom()),
        ))
        .text(
            Pos2::new(text_left, pill_rect.center().y),
            Align2::LEFT_CENTER,
            url_text,
            font_url(14.0),
            if active_tab.is_some() {
                pal.text_primary
            } else {
                pal.text_secondary
            },
        );
    if pill_resp.clicked() {
        actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
            initial_query: active_tab.map(|t| t.url.clone()).unwrap_or_default(),
        }));
    }

    // Empty drag area in the remaining space inside center child (native HTCAPTION + egui fallback)
    let drag_w = ui.available_width().max(8.0);
    let (drag_rect, drag_resp) =
        ui.allocate_exact_size(egui::vec2(drag_w, 28.0), Sense::click_and_drag());
    crate::win32_chrome::register_caption_drag_rect(drag_rect, ui.ctx().pixels_per_point());
    if drag_resp.drag_started() {
        actions.push(UiAction::StartWindowDrag);
    } else if drag_resp.double_clicked() {
        actions.push(UiAction::MaximizeToggleWindow);
    }

    // Dedicated pinned Right Tools bar (History, Downloads, Settings) — never displaced in small windows
    if right_tools_w >= 82.0 {
        let mut rt_ui = cap_parent.new_child(
            egui::UiBuilder::new()
                .max_rect(tools_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        rt_ui.spacing_mut().item_spacing.x = 2.0;
        if icon_button(
            &mut rt_ui,
            "top_settings",
            IconKind::Settings,
            26.0,
            pal.text_secondary,
            pal.hover_bg,
            true,
            "Settings (Ctrl+,)",
        )
        .clicked()
        {
            actions.push(UiAction::SetOverlay(OverlayKind::Settings(
                SettingsTab::Appearance,
            )));
        }
        if icon_button(
            &mut rt_ui,
            "top_dl",
            IconKind::Download,
            26.0,
            pal.text_secondary,
            pal.hover_bg,
            true,
            "Downloads (Ctrl+J)",
        )
        .clicked()
        {
            actions.push(UiAction::SetOverlay(OverlayKind::Downloads));
        }
        if icon_button(
            &mut rt_ui,
            "top_hist",
            IconKind::History,
            26.0,
            pal.text_secondary,
            pal.hover_bg,
            true,
            "History & Bookmarks (Ctrl+H)",
        )
        .clicked()
        {
            actions.push(UiAction::SetOverlay(OverlayKind::Library(
                LibraryTab::History,
            )));
        }
    }

    // Native Windows Caption Controls flush to exact top-right corner (`y = 0, x = right`)
    let cap_rect = Rect::from_min_max(
        Pos2::new((area_rect.right() - cap_w).max(area_rect.left()), area_rect.top()),
        area_rect.right_bottom(),
    );
    let mut cap_ui = cap_parent.new_child(
        egui::UiBuilder::new()
            .max_rect(cap_rect)
            .layout(Layout::right_to_left(Align::Min)),
    );
    match draw_windows_caption_controls(&mut cap_ui, pal, is_maximized, is_focused) {
        WindowButtonAction::Close => actions.push(UiAction::CloseWindow),
        WindowButtonAction::Minimize => actions.push(UiAction::MinimizeWindow),
        WindowButtonAction::MaximizeToggle => actions.push(UiAction::MaximizeToggleWindow),
        WindowButtonAction::None => {}
    }
}
