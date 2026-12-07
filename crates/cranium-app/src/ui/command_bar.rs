use cranium_core::{
    rank_command_results, BookmarkEntry, CommandItemKind, HistoryEntry, OverlayKind,
    SearchEngineId, Space, Tab, TabSection,
};
use egui::{
    Align2, Area, Color32, CornerRadius, FontId, Id, Key, Order, Pos2, Rect, Sense, Stroke,
};

use crate::favicons::FaviconCache;
use crate::suggest::SuggestClient;
use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_favicon_or_fallback, draw_icon, IconKind};
use crate::ui::theme::{box_open_t, font_semibold, font_url, CraniumPalette};
use crate::win32_chrome::{
    copy_text_to_clipboard, read_text_from_clipboard, take_host_edit_shortcuts, HostEditShortcut,
};

pub struct CommandBarUiState {
    pub query: String,
    pub initialized_for_open: bool,
    pub focus_requested: bool,
    pub select_all_pending: bool,
    pub selected_index: usize,
    pub last_suggest_query: String,
}

impl Default for CommandBarUiState {
    fn default() -> Self {
        Self {
            query: String::new(),
            initialized_for_open: false,
            focus_requested: false,
            select_all_pending: false,
            selected_index: 0,
            last_suggest_query: String::new(),
        }
    }
}

fn short_host(url: &str) -> &str {
    let no_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = no_scheme.split('/').next().unwrap_or(no_scheme);
    host.strip_prefix("www.").unwrap_or(host)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_command_bar(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    initial_query: &str,
    search_engine: SearchEngineId,
    search_suggestions_enabled: bool,
    _active_space: Option<&Space>,
    tabs: &[Tab],
    bookmarks: &[BookmarkEntry],
    history: &[HistoryEntry],
    suggest: &SuggestClient,
    favicons: &mut FaviconCache,
    state: &mut CommandBarUiState,
    actions: &mut Vec<UiAction>,
) {
    if !state.initialized_for_open {
        state.query = initial_query.to_string();
        state.selected_index = 0;
        state.initialized_for_open = true;
        state.focus_requested = false;
        state.select_all_pending = !state.query.is_empty();
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.initialized_for_open = false;
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    let trimmed = state.query.trim().to_string();
    if trimmed != state.last_suggest_query {
        state.last_suggest_query = trimmed.clone();
        if search_suggestions_enabled && trimmed.len() >= 2 && !trimmed.starts_with('>') {
            suggest.request_suggestions(trimmed.clone(), search_engine);
        }
    }

    let show_suggestions = !trimmed.is_empty();
    let suggestions = if search_suggestions_enabled
        && show_suggestions
        && trimmed.len() >= 2
        && !trimmed.starts_with('>')
    {
        suggest.latest_for(&trimmed)
    } else {
        Vec::new()
    };

    let items = if show_suggestions {
        rank_command_results(
            &state.query,
            search_engine,
            tabs,
            bookmarks,
            history,
            &suggestions,
        )
    } else {
        Vec::new()
    };
    if !items.is_empty() && state.selected_index >= items.len() {
        state.selected_index = items.len() - 1;
    }

    let open_t = box_open_t(ctx, "command_bar", true);
    let slide_y = ((1.0 - open_t) * -7.0).round();
    let screen = ctx.viewport_rect();
    let modal_w = 640.0_f32.min(screen.width() - 40.0).round();
    let modal_pos = Pos2::new(
        ((screen.width() - modal_w) * 0.5).round(),
        ((screen.height() * 0.22).clamp(58.0, 220.0) + slide_y).round(),
    );

    let panel_fill = pal.bg_sidebar;
    let rim_stroke = Stroke::new(1.0, pal.border_variant);

    let area_resp = Area::new(Id::unique("cmd_modal"))
        .fixed_pos(modal_pos)
        .movable(false)
        .interactable(true)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(panel_fill)
                .corner_radius(CornerRadius::same(14))
                .stroke(rim_stroke)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 155 } else { 40 },
                    ),
                });

            frame.show(ui, |ui| {
                ui.set_width(modal_w - 24.0);
                ui.spacing_mut().item_spacing.y = 5.0;

                // Spacious Cranium floating search pill row
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    let (ic_r, _) = ui.allocate_exact_size(egui::vec2(24.0, 42.0), Sense::hover());
                    let top_url = items
                        .get(state.selected_index)
                        .and_then(|it| it.url.as_deref())
                        .unwrap_or("");
                    let top_fav = if show_suggestions && !top_url.is_empty() {
                        favicons.texture_for_url_at(ctx, top_url, 19.0)
                    } else {
                        None
                    };
                    if let Some(tex) = top_fav {
                        draw_favicon_or_fallback(
                            ui.painter(),
                            ic_r.center(),
                            19.0,
                            Some(&tex),
                            pal.text_secondary,
                        );
                    } else {
                        draw_icon(
                            ui.painter(),
                            ic_r.center(),
                            19.0,
                            IconKind::Search,
                            pal.text_secondary,
                        );
                    }

                    ui.add_space(8.0);

                    let input_w = (ui.available_width() - 8.0).max(180.0);
                    let edit_id = Id::unique("cmd_input");
                    let edit = egui::TextEdit::singleline(&mut state.query)
                        .id(edit_id)
                        .frame(egui::Frame::NONE)
                        .font(font_url(16.0))
                        .text_color(pal.text_primary)
                        .hint_text(
                            egui::RichText::new("Search or enter URL")
                                .font(font_url(16.0))
                                .color(pal.text_tertiary),
                        )
                        .desired_width(input_w);
                    let mut out = edit.show(ui);
                    if !state.focus_requested {
                        out.response.request_focus();
                        if out.response.has_focus() {
                            state.focus_requested = true;
                        }
                    }
                    let has_ime = ctx.memory(|m| m.owns_ime_events(out.response.id));
                    if state.select_all_pending && (out.response.has_focus() || out.response.gained_focus()) && has_ime {
                        if !state.query.is_empty() {
                            let len = state.query.chars().count();
                            out.state.cursor.set_char_range(Some(
                                egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(len),
                                ),
                            ));
                            out.state.clone().store(ctx, out.response.id);
                        }
                        state.select_all_pending = false;
                    }

                    // Process raw Win32 Ctrl+A/C/X/V reliably regardless of winit modifier sync
                    let host_cmds = take_host_edit_shortcuts();
                    for cmd in host_cmds {
                        let char_len = state.query.chars().count();
                        let cur_range = out.state.cursor.char_range().map(|r| {
                            let pi: usize = r.primary.index.into();
                            let si: usize = r.secondary.index.into();
                            (pi.min(si).min(char_len), pi.max(si).min(char_len))
                        });
                        match cmd {
                            HostEditShortcut::SelectAll => {
                                out.response.request_focus();
                                out.state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(char_len),
                                    ),
                                ));
                                out.state.clone().store(ctx, out.response.id);
                                state.select_all_pending = false;
                            }
                            HostEditShortcut::Copy => {
                                if let Some((a, b)) = cur_range {
                                    if b > a {
                                        let selected: String =
                                            state.query.chars().skip(a).take(b - a).collect();
                                        copy_text_to_clipboard(&selected);
                                    } else if !state.query.is_empty() {
                                        copy_text_to_clipboard(&state.query);
                                    }
                                } else if !state.query.is_empty() {
                                    copy_text_to_clipboard(&state.query);
                                }
                            }
                            HostEditShortcut::Cut => {
                                if let Some((a, b)) = cur_range {
                                    if b > a {
                                        let selected: String =
                                            state.query.chars().skip(a).take(b - a).collect();
                                        copy_text_to_clipboard(&selected);
                                        let prefix: String = state.query.chars().take(a).collect();
                                        let suffix: String = state.query.chars().skip(b).collect();
                                        state.query = format!("{prefix}{suffix}");
                                        out.state.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(egui::text::CCursor::new(a)),
                                        ));
                                        out.state.clone().store(ctx, out.response.id);
                                        state.selected_index = 0;
                                    }
                                }
                            }
                            HostEditShortcut::Paste => {
                                out.response.request_focus();
                                if let Some(clip) = read_text_from_clipboard() {
                                    let clean: String =
                                        clip.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                                    if !clean.is_empty() {
                                        let (a, b) = cur_range.unwrap_or((char_len, char_len));
                                        let prefix: String = state.query.chars().take(a).collect();
                                        let suffix: String = state.query.chars().skip(b).collect();
                                        let new_pos = a + clean.chars().count();
                                        state.query = format!("{prefix}{clean}{suffix}");
                                        out.state.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::one(egui::text::CCursor::new(
                                                new_pos,
                                            )),
                                        ));
                                        out.state.clone().store(ctx, out.response.id);
                                        state.selected_index = 0;
                                        state.select_all_pending = false;
                                    }
                                }
                            }
                        }
                    }

                    let mut state_clone = out.state.clone();
                    out.response.context_menu(|ui| {
                        ui.set_min_width(148.0);
                        let char_len = state.query.chars().count();
                        let range = state_clone.cursor.char_range().map(|r| {
                            let pi: usize = r.primary.index.into();
                            let si: usize = r.secondary.index.into();
                            let a = pi.min(si).min(char_len);
                            let b = pi.max(si).min(char_len);
                            (a, b)
                        });
                        let has_sel = range.map(|(a, b)| b > a).unwrap_or(false);
                        if ui.add_enabled(has_sel, egui::Button::new("Cut")).clicked() {
                            if let Some((a, b)) = range {
                                let selected: String = state.query.chars().skip(a).take(b - a).collect();
                                copy_text_to_clipboard(&selected);
                                let prefix: String = state.query.chars().take(a).collect();
                                let suffix: String = state.query.chars().skip(b).collect();
                                state.query = format!("{prefix}{suffix}");
                                state_clone.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(a)),
                                ));
                                state_clone.clone().store(ctx, edit_id);
                                state.selected_index = 0;
                            }
                            ui.close();
                        }
                        if ui.add_enabled(!state.query.is_empty(), egui::Button::new("Copy")).clicked() {
                            if let Some((a, b)) = range {
                                if b > a {
                                    let selected: String = state.query.chars().skip(a).take(b - a).collect();
                                    copy_text_to_clipboard(&selected);
                                } else {
                                    copy_text_to_clipboard(&state.query);
                                }
                            } else {
                                copy_text_to_clipboard(&state.query);
                            }
                            ui.close();
                        }
                        let paste_clip = read_text_from_clipboard();
                        if ui.add_enabled(paste_clip.is_some(), egui::Button::new("Paste")).clicked() {
                            if let Some(clip) = paste_clip {
                                let clean: String = clip.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                                let (a, b) = range.unwrap_or((char_len, char_len));
                                let prefix: String = state.query.chars().take(a).collect();
                                let suffix: String = state.query.chars().skip(b).collect();
                                let new_pos = a + clean.chars().count();
                                state.query = format!("{prefix}{clean}{suffix}");
                                state_clone.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(new_pos)),
                                ));
                                state_clone.clone().store(ctx, edit_id);
                                ctx.memory_mut(|m| m.request_focus(edit_id));
                                state.selected_index = 0;
                                state.select_all_pending = false;
                            }
                            ui.close();
                        }
                        ui.separator();
                        if ui.add_enabled(!state.query.is_empty(), egui::Button::new("Select All")).clicked() {
                            state_clone.cursor.set_char_range(Some(
                                egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(char_len),
                                ),
                            ));
                            state_clone.store(ctx, edit_id);
                            ctx.memory_mut(|m| m.request_focus(edit_id));
                            ui.close();
                        }
                    });
                    if out.response.changed() {
                        state.selected_index = 0;
                    }
                });

                let key_down = ui.input(|i| i.key_pressed(Key::ArrowDown));
                let key_up = ui.input(|i| i.key_pressed(Key::ArrowUp));
                let key_enter = ui.input(|i| i.key_pressed(Key::Enter));

                if key_down && !items.is_empty() {
                    state.selected_index = (state.selected_index + 1) % items.len();
                }
                if key_up && !items.is_empty() {
                    state.selected_index = (state.selected_index + items.len() - 1) % items.len();
                }

                let mut chosen: Option<usize> = None;
                if key_enter && !items.is_empty() {
                    chosen = Some(state.selected_index);
                }

                // Suggestions & autofill appear cleanly ONLY after typing (6-item list with concentric 8px rows)
                if show_suggestions && !items.is_empty() {
                    ui.add_space(2.0);
                    let sep_r = Rect::from_min_size(
                        Pos2::new(ui.cursor().min.x + 6.0, ui.cursor().min.y),
                        egui::vec2((ui.available_width() - 12.0).max(20.0), 1.0),
                    );
                    ui.allocate_space(egui::vec2(ui.available_width(), 5.0));
                    ui.painter().rect_filled(sep_r, CornerRadius::ZERO, pal.hairline);

                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (idx, item) in items.iter().take(6).enumerate() {
                            let selected = idx == state.selected_index;
                            let (row_rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 38.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                state.selected_index = idx;
                            }
                            if selected {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(8),
                                    pal.bg_container_high,
                                );
                                let rail = Rect::from_center_size(
                                    Pos2::new(row_rect.left() + 4.0, row_rect.center().y),
                                    egui::vec2(2.5, 16.0),
                                );
                                ui.painter().rect_filled(
                                    rail,
                                    CornerRadius::same(2),
                                    pal.accent,
                                );
                            }

                            let icon_pos =
                                Pos2::new(row_rect.left() + 20.0, row_rect.center().y);
                            let fav = item
                                .url
                                .as_deref()
                                .filter(|u| {
                                    !u.is_empty() && item.kind != CommandItemKind::Suggestion
                                })
                                .and_then(|u| favicons.texture_for_url_at(ctx, u, 16.0));
                            if let Some(tex) = fav {
                                draw_favicon_or_fallback(
                                    ui.painter(),
                                    icon_pos,
                                    16.0,
                                    Some(&tex),
                                    pal.text_secondary,
                                );
                            } else {
                                let icon_kind = match item.kind {
                                    CommandItemKind::Bookmark => IconKind::StarOutline,
                                    CommandItemKind::History => IconKind::History,
                                    CommandItemKind::Command => IconKind::Sparkles,
                                    CommandItemKind::OpenTab => IconKind::Layers,
                                    CommandItemKind::Navigate => IconKind::Forward,
                                    _ => IconKind::Search,
                                };
                                draw_icon(
                                    ui.painter(),
                                    icon_pos,
                                    15.0,
                                    icon_kind,
                                    if selected {
                                        pal.text_primary
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                            }

                            let right_edge = row_rect.right() - 10.0;

                            let text_clip = Rect::from_min_max(
                                Pos2::new(row_rect.left() + 38.0, row_rect.top()),
                                Pos2::new(
                                    right_edge.max(row_rect.left() + 72.0),
                                    row_rect.bottom(),
                                ),
                            );
                            let subtitle_short = item
                                .url
                                .as_deref()
                                .map(short_host)
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&item.subtitle);

                            let title_galley = ui.painter().layout_no_wrap(
                                item.title.clone(),
                                if selected {
                                    font_semibold(13.5)
                                } else {
                                    FontId::proportional(13.5)
                                },
                                if selected {
                                    pal.text_primary
                                } else {
                                    pal.text_secondary
                                },
                            );
                            let title_w = title_galley.rect.width();
                            ui.painter().with_clip_rect(text_clip).galley(
                                Pos2::new(text_clip.left(), row_rect.center().y - title_galley.rect.height() * 0.5),
                                title_galley,
                                pal.text_primary,
                            );

                            if !subtitle_short.is_empty() && subtitle_short != item.title {
                                let sub_x = text_clip.left() + title_w + 8.0;
                                if sub_x < text_clip.right() - 24.0 {
                                    ui.painter().with_clip_rect(text_clip).text(
                                        Pos2::new(sub_x, row_rect.center().y),
                                        Align2::LEFT_CENTER,
                                        format!("·  {subtitle_short}"),
                                        font_url(12.5),
                                        pal.text_tertiary,
                                    );
                                }
                            }

                            if resp.clicked() {
                                chosen = Some(idx);
                            }
                        }
                }

                if let Some(idx) = chosen {
                    if let Some(item) = items.get(idx) {
                        state.initialized_for_open = false;
                        actions.push(UiAction::SetOverlay(OverlayKind::None));
                        match item.kind {
                            CommandItemKind::OpenTab => {
                                if let Some(tid) = &item.tab_id {
                                    actions.push(UiAction::ActivateTab(tid.clone()));
                                }
                            }
                            CommandItemKind::Command => {
                                if let Some(cid) = &item.command_id {
                                    match cid.as_str() {
                                        "new-tab" => actions.push(UiAction::CreateTab {
                                            url: "https://www.google.com".to_string(),
                                            section: TabSection::Today,
                                            activate: true,
                                            in_split: false,
                                        }),
                                        "toggle-sidebar" => actions.push(UiAction::ToggleSidebar),
                                        "split-view" => actions.push(UiAction::ToggleSplitView),
                                        "toggle-reader" => actions.push(UiAction::ToggleReaderMode),
                                        "open-downloads" => actions
                                            .push(UiAction::SetOverlay(OverlayKind::Downloads)),
                                        "open-history" => actions.push(UiAction::SetOverlay(
                                            OverlayKind::Library(cranium_core::LibraryTab::History),
                                        )),
                                        "open-bookmarks" => actions.push(UiAction::SetOverlay(
                                            OverlayKind::Library(cranium_core::LibraryTab::Bookmarks),
                                        )),
                                        "open-settings" => actions.push(UiAction::SetOverlay(
                                            OverlayKind::Settings(cranium_core::SettingsTab::Appearance),
                                        )),
                                        "toggle-devtools" => actions.push(UiAction::ToggleDevTools),
                                        "clear-today" => actions.push(UiAction::ClearTodayTabs),
                                        _ => {}
                                    }
                                }
                            }
                            _ => {
                                if let Some(url) = &item.url {
                                    if !initial_query.is_empty() {
                                        actions.push(UiAction::Navigate {
                                            input: url.clone(),
                                            tab_id: None,
                                        });
                                    } else {
                                        actions.push(UiAction::CreateTab {
                                            url: url.clone(),
                                            section: TabSection::Today,
                                            activate: true,
                                            in_split: false,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            });
        });

    let modal_rect = area_resp.response.rect;
    crate::ui::record_overlay_cutout(ctx, modal_rect, 14.0);
    if crate::ui::should_dismiss_outside(ctx, "command_bar", modal_rect) {
        state.initialized_for_open = false;
        actions.push(UiAction::SetOverlay(OverlayKind::None));
    }
}
