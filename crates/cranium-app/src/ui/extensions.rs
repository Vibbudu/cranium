use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use cranium_core::{OverlayKind, SidebarSide, TabSection};
use egui::{
    Align, Align2, Area, Color32, ColorImage, CornerRadius, FontId, Id, Layout, Order, Pos2, Rect,
    Sense, Stroke, StrokeKind, TextureFilter, TextureHandle, TextureOptions,
};

use crate::ui::actions::UiAction;
use crate::ui::icons::{draw_icon, IconKind};
use crate::ui::theme::{box_open_t, font_medium, font_semibold, font_url, CraniumPalette};

#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub icon_path: Option<PathBuf>,
    pub popup_url: Option<String>,
    pub path: PathBuf,
}

static EXT_ICON_CACHE: OnceLock<Mutex<HashMap<(String, u32), Option<TextureHandle>>>> =
    OnceLock::new();

fn load_extension_icon(
    ctx: &egui::Context,
    ext: &InstalledExtension,
    logical_size: f32,
) -> Option<TextureHandle> {
    let ppp = ctx.pixels_per_point().max(1.0);
    let target_px = (logical_size * ppp).round().clamp(16.0, 128.0) as u32;
    let cache = EXT_ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.get(&(ext.id.clone(), target_px)) {
            return entry.clone();
        }
    }
    let loaded = ext.icon_path.as_ref().and_then(|p| {
        let bytes = std::fs::read(p).ok()?;
        let src = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let resized = if src.width() == target_px && src.height() == target_px {
            src
        } else {
            image::imageops::resize(
                &src,
                target_px,
                target_px,
                image::imageops::FilterType::Lanczos3,
            )
        };
        let size = [resized.width() as usize, resized.height() as usize];
        let color_img = ColorImage::from_rgba_unmultiplied(size, resized.as_raw());
        Some(ctx.load_texture(
            format!("ext_icon_{}_{}", ext.id, target_px),
            color_img,
            TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                mipmap_mode: None,
                ..Default::default()
            },
        ))
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert((ext.id.clone(), target_px), loaded.clone());
    }
    loaded
}

fn resolve_i18n_msg(ext_ver_dir: &Path, raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(key) = trimmed
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))
    {
        for locale in ["en", "en_US", "en_GB"] {
            let msg_path = ext_ver_dir.join("_locales").join(locale).join("messages.json");
            if let Ok(text) = std::fs::read_to_string(&msg_path) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(map) = json.as_object() {
                        for (k, v) in map {
                            if k.eq_ignore_ascii_case(key) {
                                if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
                                    return msg.to_string();
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    trimmed.to_string()
}

fn resolve_icon_path(ver_dir: &Path, manifest: &serde_json::Value) -> Option<PathBuf> {
    let pick_from_map = |val: &serde_json::Value| -> Option<PathBuf> {
        if let Some(s) = val.as_str() {
            let p = ver_dir.join(s.trim_start_matches('/'));
            if p.exists() {
                return Some(p);
            }
        }
        if let Some(obj) = val.as_object() {
            for sz in ["128", "96", "64", "48", "32", "24", "16"] {
                if let Some(s) = obj.get(sz).and_then(|v| v.as_str()) {
                    let p = ver_dir.join(s.trim_start_matches('/'));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
            for (_, v) in obj {
                if let Some(s) = v.as_str() {
                    let p = ver_dir.join(s.trim_start_matches('/'));
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        None
    };

    manifest
        .get("icons")
        .and_then(pick_from_map)
        .or_else(|| {
            manifest
                .get("action")
                .and_then(|a| a.get("default_icon"))
                .and_then(pick_from_map)
        })
        .or_else(|| {
            manifest
                .get("browser_action")
                .and_then(|a| a.get("default_icon"))
                .and_then(pick_from_map)
        })
}

fn resolve_popup_url(ext_id: &str, manifest: &serde_json::Value) -> Option<String> {
    let rel = manifest
        .get("action")
        .and_then(|a| a.get("default_popup"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            manifest
                .get("browser_action")
                .and_then(|a| a.get("default_popup"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| {
            manifest
                .get("options_ui")
                .and_then(|o| o.get("page"))
                .and_then(|v| v.as_str())
        })
        .or_else(|| manifest.get("options_page").and_then(|v| v.as_str()))?;
    let clean = rel.trim().trim_start_matches('/');
    if clean.is_empty() {
        None
    } else {
        Some(format!("chrome-extension://{ext_id}/{clean}"))
    }
}

pub fn discover_installed_extensions(data_dir: &Path) -> Vec<InstalledExtension> {
    let mut roots = vec![
        data_dir.join("cef-cache").join("Default").join("Extensions"),
        data_dir.join("cef-cache").join("Extensions"),
    ];
    if let Ok(entries) = std::fs::read_dir(data_dir.join("cef-cache")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("profile-") {
                roots.push(e.path().join("Extensions"));
                roots.push(e.path().join("Default").join("Extensions"));
            }
        }
    }

    let mut found = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    for root in roots {
        let Ok(ext_dirs) = std::fs::read_dir(&root) else {
            continue;
        };
        for ext_entry in ext_dirs.flatten() {
            if !ext_entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let ext_id = ext_entry.file_name().to_string_lossy().to_string();
            if ext_id == "Temp" || !seen_ids.insert(ext_id.clone()) {
                continue;
            }
            let Ok(ver_dirs) = std::fs::read_dir(ext_entry.path()) else {
                continue;
            };
            let mut versions: Vec<PathBuf> = ver_dirs
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("manifest.json").exists())
                .collect();
            versions.sort();
            let Some(ver_dir) = versions.pop() else {
                continue;
            };
            let Ok(manifest_text) = std::fs::read_to_string(ver_dir.join("manifest.json")) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&manifest_text) else {
                continue;
            };
            let raw_name = manifest
                .get("short_name")
                .or_else(|| manifest.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(&ext_id);
            let name = resolve_i18n_msg(&ver_dir, raw_name);
            let version = manifest
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("1.0")
                .to_string();
            let raw_desc = manifest
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let description = resolve_i18n_msg(&ver_dir, raw_desc);
            let icon_path = resolve_icon_path(&ver_dir, &manifest);
            let popup_url = resolve_popup_url(&ext_id, &manifest);
            found.push(InstalledExtension {
                id: ext_id,
                name,
                version,
                description,
                icon_path,
                popup_url,
                path: ver_dir,
            });
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

fn short_ext_label(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.chars().count() <= 13 {
        return trimmed.to_string();
    }
    let first_word = trimmed.split([' ', '-', '—', ':']).next().unwrap_or(trimmed);
    if first_word.chars().count() >= 4 && first_word.chars().count() <= 13 {
        first_word.to_string()
    } else {
        let mut s: String = trimmed.chars().take(12).collect();
        s.push('…');
        s
    }
}

pub fn draw_extensions_popover(
    ctx: &egui::Context,
    pal: &CraniumPalette,
    extensions: &[InstalledExtension],
    use_top_bar: bool,
    sidebar_side: SidebarSide,
    actions: &mut Vec<UiAction>,
) {
    let screen = ctx.viewport_rect();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
        return;
    }

    let query_id = Id::unique("ext_popover_search_q");
    let mut query: String = ctx.data(|d| d.get_temp(query_id)).unwrap_or_default();

    let pop_w = 344.0;
    let pop_x = if !use_top_bar && sidebar_side == SidebarSide::Left {
        14.0
    } else {
        (screen.width() - pop_w - 16.0).max(14.0)
    };
    let pop_y = if use_top_bar { 46.0 } else { 86.0 };
    let open_t = box_open_t(ctx, "extensions", true);
    let slide_y = (1.0 - open_t) * -7.0;

    let area_resp = Area::new(Id::unique("ext_popover"))
        .fixed_pos(Pos2::new(pop_x.round(), (pop_y + slide_y).round()))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(open_t.clamp(0.15, 1.0));
            let frame = egui::Frame::NONE
                .fill(pal.surface_elevated)
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.0, pal.border_variant))
                .inner_margin(egui::Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        if pal.is_dark { 155 } else { 36 },
                    ),
                });

            frame.show(ui, |ui| {
                let inner_w = pop_w - 32.0;
                ui.set_width(inner_w);

                // Clean header: "Extensions" left, "Store ›" right
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Extensions")
                            .font(font_semibold(14.5))
                            .color(pal.text_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (more_r, more_resp) =
                            ui.allocate_exact_size(egui::vec2(56.0, 22.0), Sense::click());
                        ui.painter().text(
                            more_r.right_center(),
                            Align2::RIGHT_CENTER,
                            "Store ›",
                            font_medium(12.5),
                            if more_resp.hovered() {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if more_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if more_resp.clicked() {
                            actions.push(UiAction::SetOverlay(OverlayKind::None));
                            actions.push(UiAction::CreateTab {
                                url: "https://chromewebstore.google.com".to_string(),
                                section: TabSection::Today,
                                activate: true,
                                in_split: false,
                            });
                        }
                    });
                });

                ui.add_space(12.0);

                let q_low = query.trim().to_ascii_lowercase();
                let filtered: Vec<&InstalledExtension> = extensions
                    .iter()
                    .filter(|e| {
                        q_low.is_empty()
                            || e.name.to_ascii_lowercase().contains(&q_low)
                            || e.description.to_ascii_lowercase().contains(&q_low)
                    })
                    .collect();

                // Clean 3-column high-res icon tile grid (reference design)
                egui::ScrollArea::vertical().max_height(228.0).show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.add_space(16.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(if extensions.is_empty() {
                                    "No extensions installed"
                                } else {
                                    "No matching extensions"
                                })
                                .font(font_medium(13.0))
                                .color(pal.text_secondary),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                egui::RichText::new("Install from Chrome Web Store via Store ›")
                                    .font(FontId::proportional(11.5))
                                    .color(pal.text_tertiary),
                            );
                        });
                        ui.add_space(16.0);
                    } else {
                        let cols = 3usize;
                        let gap = 8.0_f32;
                        let tile_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        let tile_h = 84.0_f32;

                        for chunk in filtered.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for ext in chunk {
                                    let (tile_r, resp) = ui.allocate_exact_size(
                                        egui::vec2(tile_w, tile_h),
                                        Sense::click(),
                                    );
                                    let fill = if resp.hovered() {
                                        pal.bg_container_high
                                    } else {
                                        pal.bg_container
                                    };
                                    let stroke = if resp.hovered() {
                                        Stroke::new(1.0, pal.border_variant)
                                    } else {
                                        Stroke::new(
                                            1.0,
                                            Color32::from_rgba_unmultiplied(
                                                pal.hairline.r(),
                                                pal.hairline.g(),
                                                pal.hairline.b(),
                                                if pal.is_dark { 18 } else { 14 },
                                            ),
                                        )
                                    };
                                    ui.painter().rect(
                                        tile_r,
                                        CornerRadius::same(12),
                                        fill,
                                        stroke,
                                        StrokeKind::Inside,
                                    );

                                    // Crisp high-res Lanczos3 1:1 physical-pixel extension PNG icon
                                    let icon_c = Pos2::new(tile_r.left() + 26.0, tile_r.top() + 26.0);
                                    if let Some(tex) = load_extension_icon(ctx, ext, 28.0) {
                                        crate::ui::icons::draw_favicon_or_fallback(
                                            ui.painter(),
                                            icon_c,
                                            28.0,
                                            Some(&tex),
                                            pal.accent,
                                        );
                                    } else {
                                        draw_icon(
                                            ui.painter(),
                                            icon_c,
                                            20.0,
                                            IconKind::Puzzle,
                                            pal.accent,
                                        );
                                    }

                                    // Crisp Manrope Medium short label at bottom-left of tile
                                    let lbl_clip = Rect::from_min_max(
                                        Pos2::new(tile_r.left() + 10.0, tile_r.bottom() - 28.0),
                                        Pos2::new(tile_r.right() - 8.0, tile_r.bottom() - 6.0),
                                    );
                                    ui.painter().with_clip_rect(lbl_clip).text(
                                        Pos2::new(lbl_clip.left() + 2.0, lbl_clip.center().y),
                                        Align2::LEFT_CENTER,
                                        short_ext_label(&ext.name),
                                        font_medium(12.2),
                                        pal.text_primary,
                                    );

                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        let target_url = ext.popup_url.clone().unwrap_or_else(|| {
                                            format!("https://chromewebstore.google.com/detail/{}", ext.id)
                                        });
                                        actions.push(UiAction::SetOverlay(OverlayKind::None));
                                        actions.push(UiAction::CreateTab {
                                            url: target_url,
                                            section: TabSection::Today,
                                            activate: true,
                                            in_split: false,
                                        });
                                    } else if resp.secondary_clicked() {
                                        actions.push(UiAction::ShowInExplorer(
                                            ext.path.to_string_lossy().to_string(),
                                        ));
                                    }
                                    resp.on_hover_text(format!(
                                        "{} v{}\nClick to open extension · Right-click for folder",
                                        ext.name, ext.version
                                    ));
                                }
                            });
                            ui.add_space(gap);
                        }
                    }
                });

                ui.add_space(10.0);

                // Clean bottom filter input pill matching reference card
                egui::Frame::NONE
                    .fill(pal.bg_container)
                    .corner_radius(CornerRadius::same(11))
                    .stroke(Stroke::new(1.0, pal.border_variant))
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(egui::vec2(14.0, 18.0), Sense::hover());
                            draw_icon(
                                ui.painter(),
                                ic_r.center(),
                                13.5,
                                IconKind::Search,
                                pal.text_tertiary,
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut query)
                                    .id(Id::unique("ext_filter_edit"))
                                    .frame(egui::Frame::NONE)
                                    .font(font_url(13.0))
                                    .text_color(pal.text_primary)
                                    .hint_text(
                                        egui::RichText::new("Filter extensions…")
                                            .font(font_url(13.0))
                                            .color(pal.text_tertiary),
                                    )
                                    .desired_width(ui.available_width() - 6.0),
                            );
                        });
                    });
            });
        });

    ctx.data_mut(|d| d.insert_temp(query_id, query));

    let pop_rect = area_resp.response.rect;
    crate::ui::record_overlay_cutout(ctx, pop_rect, 18.0);
    if crate::ui::should_dismiss_outside(ctx, "extensions", pop_rect) {
        actions.push(UiAction::SetOverlay(OverlayKind::None));
    }
}
