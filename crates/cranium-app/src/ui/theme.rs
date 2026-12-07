use cranium_core::{get_space_theme, OverlayKind, ThemeMode};
use egui::{
    epaint::{Mesh, Vertex},
    Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, Visuals,
};

use crate::ui::icons::ensure_icon_atlas;

/// Cranium typography helpers (`Geist Light`, `Geist`, `Geist Mono`, `Space Grotesk`).
#[allow(dead_code)]
pub fn font_light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("light".into()))
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn font_display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

/// Crisp Manrope 500 URL & Address Bar typography (never monospace).
pub fn font_url(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("url_manrope".into()))
}

#[allow(dead_code)]
pub fn font_url_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("url_manrope_semibold".into()))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Smooth cubic-out entrance curve (`0.0 -> 1.0`) for floating boxes, popovers, and modals.
pub fn box_open_t(ctx: &egui::Context, key: &str, open: bool) -> f32 {
    let raw = ctx.animate_bool_with_time(egui::Id::unique(("cranium_box_anim", key)), open, 0.16);
    let inv = 1.0 - raw.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Synchronizes open/close animation timers across all floating boxes every frame so `box_open_t`
/// always rises smoothly from `0.0 -> 1.0` when an overlay opens.
pub fn sync_box_animations(ctx: &egui::Context, active: &OverlayKind) {
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "command_bar")),
        matches!(active, OverlayKind::CommandBar { .. }),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "space_editor")),
        matches!(active, OverlayKind::SpaceEditor { .. }),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "downloads")),
        matches!(active, OverlayKind::Downloads),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "extensions")),
        matches!(active, OverlayKind::Extensions),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "settings")),
        matches!(active, OverlayKind::Settings(_)),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "library")),
        matches!(active, OverlayKind::Library(_)),
        0.16,
    );
    let _ = ctx.animate_bool_with_time(
        egui::Id::unique(("cranium_box_anim", "ssl")),
        matches!(active, OverlayKind::SslPopover),
        0.16,
    );
}

#[derive(Debug, Clone)]
pub struct CraniumPalette {
    pub is_dark: bool,
    pub bg_shell: Color32,
    pub bg_sidebar: Color32,
    pub bg_container: Color32,
    pub bg_container_high: Color32,
    pub bg_container_highest: Color32,
    pub border_variant: Color32,
    pub focus_ring: Color32,
    pub hairline: Color32,
    pub separator: Color32,
    pub surface_elevated: Color32,
    pub hover_bg: Color32,
    pub active_bg: Color32,
    pub pill_fill: Color32,
    pub pill_hover_fill: Color32,
    pub selected_fill: Color32,
    pub selected_text: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub today_clear: Color32,
    pub accent: Color32,
    pub gradient_start: Color32,
    pub gradient_mid: Color32,
    pub gradient_end: Color32,
    pub sidebar_tint: Color32,
    pub frame_tint: Color32,
    pub folder_tint: Color32,
    pub folder_fill: Color32,
    pub folder_back: Color32,
    pub toolbar_fg: Color32,
    pub toolbar_fg_dim: Color32,
    pub toolbar_hover: Color32,
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    ((a as f32) + ((b as f32) - (a as f32)) * t.clamp(0.0, 1.0)).round() as u8
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        lerp_u8(a.r(), b.r(), t),
        lerp_u8(a.g(), b.g(), t),
        lerp_u8(a.b(), b.b(), t),
        lerp_u8(a.a(), b.a(), t),
    )
}

impl CraniumPalette {
    pub fn resolve(theme_mode: ThemeMode, os_dark: bool, space_theme_id: &str) -> Self {
        let sp = get_space_theme(space_theme_id);
        let is_dark = match theme_mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => sp.prefers_dark || os_dark,
        };
        let accent = if sp.id == "cobalt" {
            if is_dark {
                Color32::from_rgb(0x90, 0xB1, 0xFF) // Cranium dark accent Primary70
            } else {
                Color32::from_rgb(0x35, 0x51, 0xD2) // Cranium light accent Primary40
            }
        } else {
            Color32::from_rgb(sp.accent[0], sp.accent[1], sp.accent[2])
        };
        if is_dark {
            // Cranium Dark Material Chrome Palette
            let hairline_col = Color32::from_rgba_unmultiplied(0xE3, 0xE3, 0xE3, 22);
            Self {
                is_dark: true,
                bg_shell: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                bg_sidebar: Color32::from_rgb(0x1B, 0x1C, 0x1E),
                bg_container: Color32::from_rgb(0x28, 0x28, 0x28),
                bg_container_high: Color32::from_rgb(0x34, 0x36, 0x3A),
                bg_container_highest: Color32::from_rgb(0x38, 0x3A, 0x3E),
                border_variant: hairline_col,
                focus_ring: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 190),
                hairline: hairline_col,
                separator: hairline_col,
                surface_elevated: Color32::from_rgb(0x28, 0x28, 0x28),
                hover_bg: Color32::from_rgba_unmultiplied(0xDE, 0xE1, 0xFF, 20),
                active_bg: Color32::from_rgb(0x22, 0x25, 0x37), // Secondary15
                pill_fill: Color32::from_rgba_unmultiplied(0x28, 0x28, 0x28, 0xCC),
                pill_hover_fill: Color32::from_rgb(0x34, 0x36, 0x3A),
                selected_fill: Color32::from_rgb(0x2C, 0x2F, 0x42), // Secondary20
                selected_text: Color32::from_rgb(0xE3, 0xE3, 0xE3),
                text_primary: Color32::from_rgb(0xE3, 0xE3, 0xE3),
                text_secondary: Color32::from_rgb(0xC4, 0xC7, 0xC4),
                text_tertiary: Color32::from_rgb(0x8E, 0x91, 0x8F),
                today_clear: Color32::from_rgb(0x8E, 0x91, 0x8F),
                accent,
                gradient_start: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                gradient_mid: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                gradient_end: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                sidebar_tint: Color32::from_rgb(0x1B, 0x1C, 0x1E),
                frame_tint: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                folder_tint: Color32::from_rgb(0xC4, 0xC7, 0xC4),
                folder_fill: Color32::from_rgba_unmultiplied(0xE3, 0xE3, 0xE3, 28),
                folder_back: Color32::from_rgba_unmultiplied(0xE3, 0xE3, 0xE3, 16),
                toolbar_fg: Color32::from_rgb(0xE3, 0xE3, 0xE3),
                toolbar_fg_dim: Color32::from_rgb(0xC4, 0xC7, 0xC4),
                toolbar_hover: Color32::from_rgba_unmultiplied(0xDE, 0xE1, 0xFF, 24),
            }
        } else {
            // Cranium Light Material Chrome Palette
            let hairline_col = Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 24);
            Self {
                is_dark: false,
                bg_shell: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                bg_sidebar: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                bg_container: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                bg_container_high: Color32::from_rgb(0xE8, 0xEA, 0xED),
                bg_container_highest: Color32::from_rgb(0xDA, 0xDC, 0xE0),
                border_variant: hairline_col,
                focus_ring: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 190),
                hairline: hairline_col,
                separator: hairline_col,
                surface_elevated: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                hover_bg: Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 14),
                active_bg: Color32::from_rgb(0xDF, 0xE1, 0xF9), // Secondary90
                pill_fill: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xCC),
                pill_hover_fill: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                selected_fill: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                selected_text: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                text_primary: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                text_secondary: Color32::from_rgb(0x5F, 0x63, 0x68),
                text_tertiary: Color32::from_rgb(0x74, 0x77, 0x75),
                today_clear: Color32::from_rgb(0x74, 0x77, 0x75),
                accent,
                gradient_start: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                gradient_mid: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                gradient_end: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                sidebar_tint: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                frame_tint: Color32::from_rgb(0xF1, 0xF3, 0xF4),
                folder_tint: Color32::from_rgb(0x5F, 0x63, 0x68),
                folder_fill: Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 22),
                folder_back: Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 12),
                toolbar_fg: Color32::from_rgb(0x1F, 0x1F, 0x1F),
                toolbar_fg_dim: Color32::from_rgb(0x5F, 0x63, 0x68),
                toolbar_hover: Color32::from_rgba_unmultiplied(0x1F, 0x1F, 0x1F, 14),
            }
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        if t <= 0.001 {
            return self.clone();
        }
        if t >= 0.999 {
            return other.clone();
        }
        let mut out = if t < 0.5 { self.clone() } else { other.clone() };
        out.bg_shell = lerp_color(self.bg_shell, other.bg_shell, t);
        out.bg_sidebar = lerp_color(self.bg_sidebar, other.bg_sidebar, t);
        out.bg_container = lerp_color(self.bg_container, other.bg_container, t);
        out.bg_container_high = lerp_color(self.bg_container_high, other.bg_container_high, t);
        out.border_variant = lerp_color(self.border_variant, other.border_variant, t);
        out.focus_ring = lerp_color(self.focus_ring, other.focus_ring, t);
        out.gradient_start = lerp_color(self.gradient_start, other.gradient_start, t);
        out.gradient_mid = lerp_color(self.gradient_mid, other.gradient_mid, t);
        out.gradient_end = lerp_color(self.gradient_end, other.gradient_end, t);
        out.sidebar_tint = lerp_color(self.sidebar_tint, other.sidebar_tint, t);
        out.frame_tint = lerp_color(self.frame_tint, other.frame_tint, t);
        out.accent = lerp_color(self.accent, other.accent, t);
        out
    }
}

/// Paints Cranium's smooth multi-stop Space Gradient backdrop across the chrome strips around
/// live Chromium child `HWND` holes (`hole_rects`), keeping every web viewport `alpha = 0`
/// so hardware-accelerated CEF pages render with 100% native contrast and zero color veil.
pub fn draw_space_gradient_backdrop(
    painter: &egui::Painter,
    rect: Rect,
    hole_rects: &[Rect],
    pal: &CraniumPalette,
    translucent_sidebar: bool,
) {
    let _ = translucent_sidebar;
    let mut xs = vec![rect.left(), rect.right()];
    let mut ys = vec![rect.top(), rect.bottom()];
    for h in hole_rects {
        let clipped = h.intersect(rect);
        if clipped.width() > 0.5 && clipped.height() > 0.5 {
            xs.push(clipped.left());
            xs.push(clipped.right());
            ys.push(clipped.top());
            ys.push(clipped.bottom());
        }
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.25);
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.25);

    let mut mesh = Mesh::default();
    let uv = Pos2::ZERO;
    for yw in ys.windows(2) {
        let (y0, y1) = (yw[0], yw[1]);
        if y1 - y0 < 0.25 {
            continue;
        }
        for xw in xs.windows(2) {
            let (x0, x1) = (xw[0], xw[1]);
            if x1 - x0 < 0.25 {
                continue;
            }
            let cx = (x0 + x1) * 0.5;
            let cy = (y0 + y1) * 0.5;
            let in_hole = hole_rects.iter().any(|h| h.contains(Pos2::new(cx, cy)));
            if in_hole {
                continue;
            }
            let base = Mesh::default();
            let _ = base;
            let p00 = Pos2::new(x0, y0);
            let p10 = Pos2::new(x1, y0);
            let p11 = Pos2::new(x1, y1);
            let p01 = Pos2::new(x0, y1);
    // 255 opaque chrome backdrop in normal mode; translucent when explicitly enabled
    let c = Color32::from_rgba_unmultiplied(
        pal.bg_shell.r(),
        pal.bg_shell.g(),
        pal.bg_shell.b(),
        if translucent_sidebar { 246 } else { 255 },
    );
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(Vertex { pos: p00, uv, color: c });
            mesh.vertices.push(Vertex { pos: p10, uv, color: c });
            mesh.vertices.push(Vertex { pos: p11, uv, color: c });
            mesh.vertices.push(Vertex { pos: p01, uv, color: c });
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }
    if !mesh.vertices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

pub fn apply_egui_visuals(ctx: &egui::Context, pal: &CraniumPalette) {
    ensure_icon_atlas(ctx);
    static LAST_SIG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sig = ((pal.is_dark as u64) << 63)
        | ((pal.accent.r() as u64) << 32)
        | ((pal.accent.g() as u64) << 24)
        | ((pal.accent.b() as u64) << 16)
        | ((pal.surface_elevated.r() as u64) << 8)
        | (pal.surface_elevated.g() as u64);
    let prev = LAST_SIG.swap(sig, std::sync::atomic::Ordering::Relaxed);
    if prev == sig {
        return;
    }

    let mut visuals = if pal.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.window_fill = pal.surface_elevated;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, pal.hairline);
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_fill = pal.hover_bg;
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = pal.active_bg;
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = pal.accent;
    visuals.selection.bg_fill = pal.accent.gamma_multiply(0.35);
    ctx.set_visuals(visuals);
}
