use cranium_core::{Folder, OverlayKind, Space, SplitOrientation, Tab, TabSection, FOLDER_GROUP_COLORS};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Order, Pos2, Rect, Sense, Stroke, Ui,
};

use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_icon, IconKind};
use crate::ui::sidebar::SidebarUiState;
use crate::ui::theme::CraniumPalette;

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarCtxTarget {
    AddressBar,
    Favorite(String),
    Tab(String),
    SplitPane(String),
    Folder(String),
    SpaceHeader(String),
    SpaceItem(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubmenuSection {
    None,
    MoveToFolder,
    MoveToSpace,
}

#[derive(Clone, Debug)]
struct SidebarCtxState {
    target: SidebarCtxTarget,
    anchor: Pos2,
    submenu: SubmenuSection,
    opened_pass: u64,
}

fn ctx_state_id() -> Id {
    Id::unique("cranium_sidebar_ctx_menu_state")
}

pub fn bind_context_menu(resp: &egui::Response, target: SidebarCtxTarget) {
    if resp.secondary_clicked() {
        let pos = resp
            .ctx
            .pointer_latest_pos()
            .unwrap_or_else(|| resp.rect.center());
        let pass = resp.ctx.cumulative_pass_nr();
        resp.ctx.data_mut(|d| {
            d.insert_temp(
                ctx_state_id(),
                SidebarCtxState {
                    target,
                    anchor: pos,
                    submenu: SubmenuSection::None,
                    opened_pass: pass,
                },
            );
        });
    }
}

pub fn close_context_menu(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<SidebarCtxState>(ctx_state_id());
    });
}

fn menu_row(
    ui: &mut Ui,
    pal: &CraniumPalette,
    _id_salt: &str,
    icon: Option<IconKind>,
    label: &str,
    trailing_chevron: Option<bool>,
    destructive: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 27.0), Sense::click());
    if resp.hovered() {
        let hover_fill = if destructive {
            Color32::from_rgba_unmultiplied(239, 68, 68, 34)
        } else {
            pal.hover_bg
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), hover_fill);
    }

    let ink = if destructive {
        if pal.is_dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(210, 42, 42)
        }
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_primary.gamma_multiply(0.92)
    };

    if let Some(ic) = icon {
        draw_icon(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            13.5,
            ic,
            if destructive {
                ink
            } else {
                pal.text_secondary
            },
        );
    }

    let text_left = if icon.is_some() {
        rect.left() + 28.0
    } else {
        rect.left() + 10.0
    };
    let text_right = if trailing_chevron.is_some() {
        rect.right() - 20.0
    } else {
        rect.right() - 8.0
    };
    let clip = Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new(text_right.max(text_left + 12.0), rect.bottom()),
    );
    ui.painter().with_clip_rect(clip).text(
        Pos2::new(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        ink,
    );

    if let Some(expanded) = trailing_chevron {
        draw_icon(
            ui.painter(),
            Pos2::new(rect.right() - 12.0, rect.center().y),
            12.0,
            if expanded {
                IconKind::ChevronDown
            } else {
                IconKind::ChevronRight
            },
            pal.text_secondary,
        );
    }

    resp.clicked()
}

fn draw_clipped_menu_header(ui: &mut Ui, pal: &CraniumPalette, raw_title: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), Sense::hover());
    let clip = Rect::from_min_max(
        Pos2::new(r.left() + 8.0, r.top()),
        Pos2::new((r.right() - 8.0).max(r.left() + 24.0), r.bottom()),
    );
    let font = FontId::proportional(11.5);
    let max_w = clip.width();
    let mut display = raw_title.to_string();
    let galley = ui
        .painter()
        .layout_no_wrap(display.clone(), font.clone(), pal.text_secondary);
    if galley.rect.width() > max_w {
        let chars: Vec<char> = raw_title.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let cand: String = chars[..mid].iter().collect::<String>() + "…";
            let g = ui
                .painter()
                .layout_no_wrap(cand, font.clone(), pal.text_secondary);
            if g.rect.width() <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        display = chars[..lo].iter().collect::<String>() + "…";
    }
    ui.painter().with_clip_rect(clip).text(
        Pos2::new(clip.left(), r.center().y),
        Align2::LEFT_CENTER,
        display,
        font,
        pal.text_secondary,
    );
}

fn menu_separator(ui: &mut Ui, pal: &CraniumPalette) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 7.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + 6.0, r.center().y),
            Pos2::new(r.right() - 6.0, r.center().y),
        ],
        Stroke::new(1.0, pal.hairline),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sidebar_context_menu(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    sidebar_rect: Rect,
    spaces: &[Space],
    active_space_id: &str,
    folders: &[Folder],
    tabs: &[Tab],
    state: &mut SidebarUiState,
    actions: &mut Vec<UiAction>,
) {
    let Some(mut menu) = ctx.data(|d| d.get_temp::<SidebarCtxState>(ctx_state_id())) else {
        return;
    };

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close_context_menu(ctx);
        return;
    }

    let menu_w = (sidebar_rect.width() - 14.0).clamp(178.0, 212.0);
    let est_h: f32 = match &menu.target {
        SidebarCtxTarget::AddressBar => 196.0,
        SidebarCtxTarget::Favorite(_) => 332.0,
        SidebarCtxTarget::SplitPane(_) => 162.0,
        SidebarCtxTarget::Folder(_) => 176.0,
        SidebarCtxTarget::SpaceHeader(_) => 108.0,
        SidebarCtxTarget::SpaceItem(_) => 104.0,
        SidebarCtxTarget::Tab(_) => {
            let base: f32 = 360.0;
            let extra: f32 = match menu.submenu {
                SubmenuSection::MoveToFolder => 96.0,
                SubmenuSection::MoveToSpace => 76.0,
                SubmenuSection::None => 0.0,
            };
            (base + extra).min((sidebar_rect.height() - 16.0).max(160.0))
        }
    };

    let min_x = sidebar_rect.left() + 7.0;
    let max_x = (sidebar_rect.right() - menu_w - 7.0).max(min_x);
    let min_y = sidebar_rect.top() + 8.0;
    let max_y = (sidebar_rect.bottom() - est_h - 8.0).max(min_y);
    let pos = Pos2::new(
        menu.anchor.x.clamp(min_x, max_x),
        menu.anchor.y.clamp(min_y, max_y),
    );

    let mut close_now = false;
    let mut submenu_toggle: Option<SubmenuSection> = None;

    let area_resp = egui::Area::new(Id::unique("cranium_sidebar_ctx_area"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.hairline))
                .corner_radius(CornerRadius::same(11))
                .inner_margin(egui::Margin::same(6))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 22,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 145 } else { 42 },
                    ),
                })
                .show(ui, |ui| {
                    ui.set_width(menu_w - 12.0);
                    ui.spacing_mut().item_spacing.y = 2.0;

                    match &menu.target {
                        SidebarCtxTarget::AddressBar => {
                            let active_url = tabs
                                .iter()
                                .find(|t| {
                                    spaces.iter().any(|s| {
                                        s.id == active_space_id
                                            && s.active_tab_id.as_deref() == Some(t.id.as_str())
                                    })
                                })
                                .map(|t| t.url.clone())
                                .unwrap_or_default();
                            if menu_row(ui, pal, "ctx_edit_url", Some(IconKind::Search), "Edit URL / Search…", None, false) {
                                actions.push(UiAction::SetOverlay(OverlayKind::CommandBar {
                                    initial_query: active_url,
                                }));
                                close_now = true;
                            }
                            if let Some(clip) = crate::win32_chrome::read_text_from_clipboard() {
                                let clean: String =
                                    clip.trim().chars().filter(|c| *c != '\r' && *c != '\n').collect();
                                if !clean.is_empty()
                                    && menu_row(ui, pal, "ctx_paste_go", Some(IconKind::Forward), "Paste & Go", None, false)
                                {
                                    actions.push(UiAction::Navigate {
                                        input: clean,
                                        tab_id: None,
                                    });
                                    close_now = true;
                                }
                            }
                            if menu_row(ui, pal, "ctx_copy", Some(IconKind::Link), "Copy Current URL", None, false) {
                                actions.push(UiAction::CopyCurrentUrl);
                                close_now = true;
                            }
                            if menu_row(ui, pal, "ctx_ssl", Some(IconKind::Shield), "Site & Security Info", None, false) {
                                actions.push(UiAction::SetOverlay(OverlayKind::SslPopover));
                                close_now = true;
                            }
                            menu_separator(ui, pal);
                            if menu_row(ui, pal, "ctx_set", Some(IconKind::Settings), "Browser Settings…", None, false) {
                                actions.push(UiAction::SetOverlay(OverlayKind::Settings(
                                    cranium_core::SettingsTab::Appearance,
                                )));
                                close_now = true;
                            }
                        }
                        SidebarCtxTarget::Favorite(tab_id) => {
                            if let Some(fav) = tabs.iter().find(|t| &t.id == tab_id) {
                                let title = if fav.title.is_empty() { &fav.url } else { &fav.title };
                                draw_clipped_menu_header(ui, pal, title);
                                menu_separator(ui, pal);

                                let mute_lbl = if fav.is_muted { "Unmute Tab" } else { "Mute Tab" };
                                let mute_ic = if fav.is_muted { IconKind::Volume } else { IconKind::Muted };
                                if menu_row(ui, pal, "f_mute", Some(mute_ic), mute_lbl, None, false) {
                                    actions.push(UiAction::ToggleMuteTab(fav.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_reload", Some(IconKind::Reload), "Reload Tab", None, false) {
                                    actions.push(UiAction::ReloadPane {
                                        tab_id: fav.id.clone(),
                                        hard: false,
                                    });
                                    close_now = true;
                                }
                                if !fav.origin_url.is_empty()
                                    && fav.origin_url != fav.url
                                    && menu_row(ui, pal, "f_rst", Some(IconKind::RotateCcw), "Reset to Origin URL", None, false)
                                {
                                    actions.push(UiAction::ResetPinnedTab(fav.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_split", Some(IconKind::SplitView), "Add to Split View", None, false) {
                                    actions.push(UiAction::SplitWithTab(fav.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_dup", Some(IconKind::Plus), "Duplicate Tab", None, false) {
                                    actions.push(UiAction::DuplicateTab(fav.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_pin", Some(IconKind::PinOutline), "Move to Pinned Tabs", None, false) {
                                    actions.push(UiAction::SetTabSection {
                                        tab_id: fav.id.clone(),
                                        section: TabSection::Pinned,
                                    });
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_today", Some(IconKind::Forward), "Move to Today Tabs", None, false) {
                                    actions.push(UiAction::SetTabSection {
                                        tab_id: fav.id.clone(),
                                        section: TabSection::Today,
                                    });
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_copy", Some(IconKind::Link), "Copy URL", None, false) {
                                    actions.push(UiAction::CopyTabUrl(fav.url.clone()));
                                    close_now = true;
                                }
                                menu_separator(ui, pal);
                                if menu_row(ui, pal, "f_sleep", Some(IconKind::Close), "Close / Sleep Tab", None, false) {
                                    actions.push(UiAction::CloseTab(fav.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "f_del", Some(IconKind::Trash), "Remove from Favorites", None, true) {
                                    actions.push(UiAction::DeleteTabPermanently(fav.id.clone()));
                                    close_now = true;
                                }
                            } else {
                                close_now = true;
                            }
                        }
                        SidebarCtxTarget::Tab(tab_id) => {
                            if let Some(tab) = tabs.iter().find(|t| &t.id == tab_id) {
                                let away_from_origin = tab.section == TabSection::Pinned
                                    && !tab.origin_url.is_empty()
                                    && tab.origin_url != tab.url;

                                if menu_row(ui, pal, "t_split", Some(IconKind::SplitView), "Add to Split View", None, false) {
                                    actions.push(UiAction::SplitWithTab(tab.id.clone()));
                                    close_now = true;
                                }
                                if tab.section == TabSection::Pinned {
                                    if menu_row(ui, pal, "t_unpin", Some(IconKind::Close), "Unpin to Today", None, false) {
                                        actions.push(UiAction::SetTabSection {
                                            tab_id: tab.id.clone(),
                                            section: TabSection::Today,
                                        });
                                        close_now = true;
                                    }
                                    if away_from_origin
                                        && menu_row(ui, pal, "t_rst", Some(IconKind::Reload), "Reset to Pinned URL", None, false)
                                    {
                                        actions.push(UiAction::ResetPinnedTab(tab.id.clone()));
                                        close_now = true;
                                    }
                                } else if menu_row(ui, pal, "t_pin", Some(IconKind::PinOutline), "Pin Tab", None, false) {
                                    actions.push(UiAction::SetTabSection {
                                        tab_id: tab.id.clone(),
                                        section: TabSection::Pinned,
                                    });
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "t_fav", Some(IconKind::StarOutline), "Add to Favorites", None, false) {
                                    actions.push(UiAction::SetTabSection {
                                        tab_id: tab.id.clone(),
                                        section: TabSection::Favorite,
                                    });
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "t_dup", Some(IconKind::Plus), "Duplicate Tab", None, false) {
                                    actions.push(UiAction::DuplicateTab(tab.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "t_copy", Some(IconKind::Link), "Copy URL", None, false) {
                                    actions.push(UiAction::CopyTabUrl(tab.url.clone()));
                                    close_now = true;
                                }

                                menu_separator(ui, pal);
                                if menu_row(ui, pal, "t_new_folder", Some(IconKind::FolderPlus), "New Folder…", None, false) {
                                    state.creating_folder = true;
                                    state.new_folder_name.clear();
                                    close_now = true;
                                }

                                let space_folders: Vec<&Folder> = folders
                                    .iter()
                                    .filter(|f| f.space_id == tab.space_id)
                                    .collect();
                                if !space_folders.is_empty() {
                                    let exp = menu.submenu == SubmenuSection::MoveToFolder;
                                    if menu_row(ui, pal, "t_mv_folder", Some(IconKind::Folder), "Move to Folder", Some(exp), false) {
                                        submenu_toggle = Some(if exp {
                                            SubmenuSection::None
                                        } else {
                                            SubmenuSection::MoveToFolder
                                        });
                                    }
                                    if exp {
                                        egui::Frame::NONE
                                            .fill(pal.pill_fill)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(egui::Margin::symmetric(4, 4))
                                            .show(ui, |ui| {
                                                if tab.folder_id.is_some()
                                                    && menu_row(ui, pal, "t_f_none", None, "Top Level", None, false)
                                                {
                                                    actions.push(UiAction::MoveTabToFolder {
                                                        tab_id: tab.id.clone(),
                                                        folder_id: None,
                                                    });
                                                    close_now = true;
                                                }
                                                for f in &space_folders {
                                                    let cur = tab.folder_id.as_deref() == Some(f.id.as_str());
                                                    if menu_row(
                                                        ui,
                                                        pal,
                                                        &f.id,
                                                        if cur { Some(IconKind::Check) } else { Some(IconKind::Folder) },
                                                        &f.title,
                                                        None,
                                                        false,
                                                    ) {
                                                        actions.push(UiAction::MoveTabToFolder {
                                                            tab_id: tab.id.clone(),
                                                            folder_id: Some(f.id.clone()),
                                                        });
                                                        close_now = true;
                                                    }
                                                }
                                            });
                                    }
                                }

                                if spaces.len() > 1 {
                                    let exp = menu.submenu == SubmenuSection::MoveToSpace;
                                    if menu_row(ui, pal, "t_mv_space", Some(IconKind::Forward), "Move to Space", Some(exp), false) {
                                        submenu_toggle = Some(if exp {
                                            SubmenuSection::None
                                        } else {
                                            SubmenuSection::MoveToSpace
                                        });
                                    }
                                    if exp {
                                        egui::Frame::NONE
                                            .fill(pal.pill_fill)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(egui::Margin::symmetric(4, 4))
                                            .show(ui, |ui| {
                                                for sp in spaces {
                                                    if sp.id != tab.space_id
                                                        && menu_row(ui, pal, &sp.id, Some(IconKind::Sparkles), &sp.name, None, false)
                                                    {
                                                        actions.push(UiAction::MoveTabToSpace {
                                                            tab_id: tab.id.clone(),
                                                            space_id: sp.id.clone(),
                                                        });
                                                        close_now = true;
                                                    }
                                                }
                                            });
                                    }
                                }

                                menu_separator(ui, pal);
                                if menu_row(
                                    ui,
                                    pal,
                                    "t_mute",
                                    Some(if tab.is_muted { IconKind::Volume } else { IconKind::Muted }),
                                    if tab.is_muted { "Unmute Tab" } else { "Mute Tab" },
                                    None,
                                    false,
                                ) {
                                    actions.push(UiAction::ToggleMuteTab(tab.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "t_hib", Some(IconKind::Moon), "Sleep Tab Now", None, false) {
                                    actions.push(UiAction::HibernateTab(tab.id.clone()));
                                    close_now = true;
                                }
                                if tab.section == TabSection::Pinned {
                                    if menu_row(ui, pal, "t_close_pin", Some(IconKind::Reload), "Unload Pinned Tab", None, false) {
                                        actions.push(UiAction::CloseTab(tab.id.clone()));
                                        close_now = true;
                                    }
                                    if menu_row(ui, pal, "t_del_pin", Some(IconKind::Trash), "Delete Pinned Tab", None, true) {
                                        actions.push(UiAction::DeleteTabPermanently(tab.id.clone()));
                                        close_now = true;
                                    }
                                } else if menu_row(ui, pal, "t_close", Some(IconKind::Close), "Close Tab", None, true) {
                                    actions.push(UiAction::CloseTab(tab.id.clone()));
                                    close_now = true;
                                }
                            } else {
                                close_now = true;
                            }
                        }
                        SidebarCtxTarget::SplitPane(tab_id) => {
                            if menu_row(ui, pal, "sp_swap", Some(IconKind::Reload), "Swap Split Panes", None, false) {
                                actions.push(UiAction::SwapSplitPanes);
                                close_now = true;
                            }
                            if menu_row(ui, pal, "sp_h", Some(IconKind::SplitView), "Side by Side", None, false) {
                                actions.push(UiAction::SetSplitOrientation(SplitOrientation::Horizontal));
                                close_now = true;
                            }
                            if menu_row(ui, pal, "sp_v", Some(IconKind::Layers), "Top & Bottom", None, false) {
                                actions.push(UiAction::SetSplitOrientation(SplitOrientation::Vertical));
                                close_now = true;
                            }
                            if menu_row(ui, pal, "sp_sep", Some(IconKind::Forward), "Separate Panes", None, false) {
                                actions.push(UiAction::ExitSplitView);
                                close_now = true;
                            }
                            menu_separator(ui, pal);
                            if menu_row(ui, pal, "sp_cls", Some(IconKind::Close), "Close This Pane", None, true) {
                                actions.push(UiAction::CloseSplitPane(tab_id.clone()));
                                close_now = true;
                            }
                        }
                        SidebarCtxTarget::Folder(folder_id) => {
                            if let Some(folder) = folders.iter().find(|f| &f.id == folder_id) {
                                if menu_row(ui, pal, "fl_new", Some(IconKind::Plus), "New Tab in Folder", None, false) {
                                    actions.push(UiAction::CreateTabInFolder {
                                        folder_id: folder.id.clone(),
                                    });
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "fl_ren", Some(IconKind::Sliders), "Rename Folder", None, false) {
                                    state.renaming_folder_id = Some(folder.id.clone());
                                    state.rename_folder_buf = folder.title.clone();
                                    close_now = true;
                                }
                                menu_separator(ui, pal);
                                ui.painter().text(
                                    Pos2::new(ui.cursor().min.x + 8.0, ui.cursor().min.y + 7.0),
                                    Align2::LEFT_CENTER,
                                    "Folder Color",
                                    FontId::proportional(11.0),
                                    pal.text_secondary,
                                );
                                ui.add_space(16.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(6.0);
                                    for &c in FOLDER_GROUP_COLORS {
                                        let (sr, sresp) =
                                            ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
                                        let fill = Color32::from_rgb(c[0], c[1], c[2]);
                                        ui.painter().circle_filled(sr.center(), 6.5, fill);
                                        if folder.color == Some(c) {
                                            ui.painter().circle_stroke(
                                                sr.center(),
                                                8.5,
                                                Stroke::new(1.5, pal.text_primary),
                                            );
                                        }
                                        if sresp.clicked() {
                                            actions.push(UiAction::SetFolderColor {
                                                folder_id: folder.id.clone(),
                                                color: c,
                                            });
                                            close_now = true;
                                        }
                                    }
                                });
                                menu_separator(ui, pal);
                                if menu_row(ui, pal, "fl_del", Some(IconKind::Trash), "Delete Folder", None, true) {
                                    actions.push(UiAction::DeleteFolder(folder.id.clone()));
                                    close_now = true;
                                }
                            } else {
                                close_now = true;
                            }
                        }
                        SidebarCtxTarget::SpaceHeader(space_id) => {
                            let sp = spaces.iter().find(|s| &s.id == space_id);
                            if menu_row(ui, pal, "sh_edit", Some(IconKind::Palette), "Edit Space Theme…", None, false) {
                                actions.push(UiAction::SetOverlay(OverlayKind::SpaceEditor { create_new: false }));
                                close_now = true;
                            }
                            if menu_row(ui, pal, "sh_nf", Some(IconKind::FolderPlus), "New Folder…", None, false) {
                                state.creating_folder = true;
                                state.new_folder_name.clear();
                                close_now = true;
                            }
                            if let Some(s) = sp {
                                let label = if s.pinned_collapsed {
                                    "Expand Pinned Tabs"
                                } else {
                                    "Collapse Pinned Tabs"
                                };
                                if menu_row(ui, pal, "sh_col", Some(IconKind::ChevronDown), label, None, false) {
                                    actions.push(UiAction::ToggleSpacePinnedCollapsed(s.id.clone()));
                                    close_now = true;
                                }
                            }
                        }
                        SidebarCtxTarget::SpaceItem(space_id) => {
                            if let Some(sp) = spaces.iter().find(|s| &s.id == space_id) {
                                if sp.id != active_space_id
                                    && menu_row(
                                        ui,
                                        pal,
                                        "si_sw",
                                        Some(IconKind::Forward),
                                        &format!("Switch to {}", sp.name),
                                        None,
                                        false,
                                    )
                                {
                                    actions.push(UiAction::SwitchSpace(sp.id.clone()));
                                    close_now = true;
                                }
                                if menu_row(ui, pal, "si_ed", Some(IconKind::Palette), "Edit Space Theme…", None, false) {
                                    actions.push(UiAction::SwitchSpace(sp.id.clone()));
                                    actions.push(UiAction::SetOverlay(OverlayKind::SpaceEditor { create_new: false }));
                                    close_now = true;
                                }
                                if spaces.len() > 1 {
                                    menu_separator(ui, pal);
                                    if menu_row(ui, pal, "si_del", Some(IconKind::Trash), "Delete Space", None, true) {
                                        actions.push(UiAction::DeleteSpace(sp.id.clone()));
                                        close_now = true;
                                    }
                                }
                            } else {
                                close_now = true;
                            }
                        }
                    }
                });
        });

    if let Some(next_sub) = submenu_toggle {
        menu.submenu = next_sub;
        ctx.data_mut(|d| d.insert_temp(ctx_state_id(), menu));
        return;
    }

    if close_now {
        close_context_menu(ctx);
        return;
    }

    let pass = ctx.cumulative_pass_nr();
    if pass > menu.opened_pass {
        let menu_rect = area_resp.response.rect;
        let clicked_outside = ctx.input(|i| {
            (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                && i.pointer
                    .interact_pos()
                    .map(|p| !menu_rect.contains(p))
                    .unwrap_or(true)
        });
        if clicked_outside {
            close_context_menu(ctx);
        }
    }
}
