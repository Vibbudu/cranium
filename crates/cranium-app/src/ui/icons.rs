use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use egui::{
    Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke,
    TextureFilter, TextureHandle, TextureOptions, Ui,
};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    Back,
    Forward,
    Reload,
    Stop,
    SidebarToggle,
    Lock,
    Warning,
    StarOutline,
    StarFilled,
    Copy,
    Check,
    SplitView,
    Reader,
    Folder,
    FolderPlus,
    Plus,
    Close,
    PinOutline,
    PinFilled,
    Volume,
    Muted,
    Download,
    History,
    Settings,
    Search,
    Sparkles,
    Palette,
    Sprout,
    Briefcase,
    Code,
    Compass,
    Moon,
    Flame,
    Music,
    Library,
    Link,
    Sliders,
    Ellipsis,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Trash,
    Shield,
    Pause,
    Play,
    Explorer,
    Globe,
    Keyboard,
    Users,
    Layers,
    CraniumMark,
    Gauge,
    Power,
    RotateCcw,
    Info,
    Puzzle,
}

pub fn space_icon_kind(name: &str) -> IconKind {
    match name {
        "palette" => IconKind::Palette,
        "sprout" | "leaf" => IconKind::Sprout,
        "briefcase" | "◆" => IconKind::Briefcase,
        "code" | "⌘" => IconKind::Code,
        "compass" | "⚡" => IconKind::Compass,
        "moon" => IconKind::Moon,
        "flame" => IconKind::Flame,
        "music" => IconKind::Music,
        "globe" => IconKind::Globe,
        _ => IconKind::Sparkles,
    }
}

static ICON_ATLAS: OnceLock<Mutex<HashMap<(IconKind, u32), TextureHandle>>> = OnceLock::new();
static LAST_ATLAS_PPP_X100: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn rasterize_svg_rgba(svg: &str, px: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let view_w = tree.size().width().max(1.0);
    let view_h = tree.size().height().max(1.0);
    let scale_x = px as f32 / view_w;
    let scale_y = px as f32 / view_h;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale_x, scale_y),
        &mut pixmap.as_mut(),
    );
    let data = pixmap.data();
    // Un-premultiply tiny_skia RGBA -> straight RGBA
    let mut rgba = Vec::with_capacity(data.len());
    for chunk in data.chunks_exact(4) {
        let a = chunk[3];
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let af = a as f32 / 255.0;
            rgba.push(((chunk[0] as f32 / af).min(255.0)).round() as u8);
            rgba.push(((chunk[1] as f32 / af).min(255.0)).round() as u8);
            rgba.push(((chunk[2] as f32 / af).min(255.0)).round() as u8);
            rgba.push(a);
        }
    }
    Some(rgba)
}

/// Generates a crisp 128x128 vector-rendered Cranium Browser application emblem for the Windows taskbar & window icon.
pub fn cranium_app_icon_data() -> Option<std::sync::Arc<egui::IconData>> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#1E293B"/>
      <stop offset="55%" stop-color="#0F172A"/>
      <stop offset="100%" stop-color="#090D16"/>
    </linearGradient>
    <linearGradient id="cranium_grad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#7DD3FC"/>
      <stop offset="50%" stop-color="#3B82F6"/>
      <stop offset="100%" stop-color="#6366F1"/>
    </linearGradient>
    <radialGradient id="glow" cx="38%" cy="32%" r="65%">
      <stop offset="0%" stop-color="#38BDF8" stop-opacity="0.35"/>
      <stop offset="100%" stop-color="#0F172A" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect x="6" y="6" width="116" height="116" rx="28" fill="url(#bg)"/>
  <rect x="6" y="6" width="116" height="116" rx="28" fill="url(#glow)"/>
  <rect x="7.5" y="7.5" width="113" height="113" rx="26.5" fill="none" stroke="rgba(255,255,255,0.16)" stroke-width="2.5"/>
  <path d="M 86 42 A 30 30 0 1 0 86 86" fill="none" stroke="url(#cranium_grad)" stroke-width="14" stroke-linecap="round"/>
  <circle cx="88" cy="64" r="6.5" fill="#7DD3FC"/>
</svg>"##;
    let rgba = rasterize_svg_rgba(svg, 128)?;
    Some(std::sync::Arc::new(egui::IconData {
        rgba,
        width: 128,
        height: 128,
    }))
}

fn svg_inner(kind: IconKind) -> (&'static str, bool) {
    // Returns (SVG inner geometry on 24x24 viewBox, fill_solid)
    match kind {
        IconKind::Back => (r#"<path d="M14.5 17.5 9 12l5.5-5.5"/>"#, false),
        IconKind::Forward => (r#"<path d="M9.5 17.5 15 12 9.5 6.5"/>"#, false),
        IconKind::Reload => (
            r#"<path d="M20 12a8 8 0 1 1-2.34-5.66L20 8.5"/><path d="M20 3.75v4.75h-4.75"/>"#,
            false,
        ),
        IconKind::Stop => (r#"<rect width="10" height="10" x="7" y="7" rx="2"/>"#, true),
        IconKind::SidebarToggle => (
            r#"<rect width="17.5" height="15.5" x="3.25" y="4.25" rx="3"/><path d="M9 4.5v15"/>"#,
            false,
        ),
        IconKind::Lock => (
            r#"<rect width="14" height="9.5" x="5" y="10.5" rx="2.2"/><path d="M8.5 10.5V7.75a3.5 3.5 0 0 1 7 0v2.75"/>"#,
            false,
        ),
        IconKind::Warning => (
            r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"/><path d="M12 9v4"/><path d="M12 17h.01"/>"#,
            false,
        ),
        IconKind::StarOutline => (
            r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#,
            false,
        ),
        IconKind::StarFilled => (
            r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#,
            true,
        ),
        IconKind::Copy => (
            r#"<rect width="11.5" height="11.5" x="8.75" y="8.75" rx="2.2"/><path d="M5.25 15.25h-.5a2 2 0 0 1-2-2V5.75a2 2 0 0 1 2-2h7.5a2 2 0 0 1 2 2v.5"/>"#,
            false,
        ),
        IconKind::Check => (r#"<path d="m19 7-9.2 9.5L5.5 12"/>"#, false),
        IconKind::SplitView => (
            r#"<rect width="17.5" height="15.5" x="3.25" y="4.25" rx="3"/><path d="M12 4.5v15"/>"#,
            false,
        ),
        IconKind::Reader => (
            r#"<path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/>"#,
            false,
        ),
        IconKind::Folder => (
            r#"<path d="M3.75 19.25h16.5a1.75 1.75 0 0 0 1.75-1.75V8.75A1.75 1.75 0 0 0 20.25 7h-7.4a1.75 1.75 0 0 1-1.45-.78l-.75-1.14A1.75 1.75 0 0 0 9.2 4.3H3.75A1.75 1.75 0 0 0 2 6.05v11.45c0 .97.78 1.75 1.75 1.75Z"/>"#,
            false,
        ),
        IconKind::FolderPlus => (
            r#"<path d="M12 10.5v5"/><path d="M9.5 13h5"/><path d="M20.25 19.25A1.75 1.75 0 0 0 22 17.5V8.75A1.75 1.75 0 0 0 20.25 7h-7.4a1.75 1.75 0 0 1-1.45-.78l-.75-1.14A1.75 1.75 0 0 0 9.2 4.3H3.75A1.75 1.75 0 0 0 2 6.05v11.45c0 .97.78 1.75 1.75 1.75Z"/>"#,
            false,
        ),
        IconKind::Plus => (r#"<path d="M5.5 12h13"/><path d="M12 5.5v13"/>"#, false),
        IconKind::Close => (r#"<path d="M17.25 6.75 6.75 17.25"/><path d="m6.75 6.75 10.5 10.5"/>"#, false),
        IconKind::PinOutline => (
            r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#,
            false,
        ),
        IconKind::PinFilled => (
            r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#,
            true,
        ),
        IconKind::Volume => (
            r#"<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/>"#,
            false,
        ),
        IconKind::Muted => (
            r#"<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" x2="16" y1="9" y2="15"/><line x1="16" x2="22" y1="9" y2="15"/>"#,
            false,
        ),
        IconKind::Download => (
            r#"<path d="M20 15.25v3a1.75 1.75 0 0 1-1.75 1.75H5.75A1.75 1.75 0 0 1 4 18.25v-3"/><path d="m7.75 10.5 4.25 4.25 4.25-4.25"/><path d="M12 14.5V4"/>"#,
            false,
        ),
        IconKind::History => (
            r#"<path d="M3.75 12a8.25 8.25 0 1 0 2.42-5.83L3.75 8.5"/><path d="M3.75 4v4.5h4.5"/><path d="M12 7.5v4.75l3.25 1.75"/>"#,
            false,
        ),
        IconKind::Settings => (
            r#"<path d="M12.22 2.5h-.44a1.8 1.8 0 0 0-1.8 1.8v.16a1.8 1.8 0 0 1-.9 1.56l-.4.22a1.8 1.8 0 0 1-1.8 0l-.14-.07a1.8 1.8 0 0 0-2.46.66l-.2.34a1.8 1.8 0 0 0 .66 2.46l.14.09a1.8 1.8 0 0 1 .9 1.55v.46a1.8 1.8 0 0 1-.9 1.57l-.14.08a1.8 1.8 0 0 0-.66 2.46l.2.34a1.8 1.8 0 0 0 2.46.66l.14-.07a1.8 1.8 0 0 1 1.8 0l.4.22a1.8 1.8 0 0 1 .9 1.56v.16a1.8 1.8 0 0 0 1.8 1.8h.44a1.8 1.8 0 0 0 1.8-1.8v-.16a1.8 1.8 0 0 1 .9-1.56l.4-.22a1.8 1.8 0 0 1 1.8 0l.14.07a1.8 1.8 0 0 0 2.46-.66l.2-.35a1.8 1.8 0 0 0-.66-2.46l-.14-.07a1.8 1.8 0 0 1-.9-1.57v-.45a1.8 1.8 0 0 1 .9-1.57l.14-.08a1.8 1.8 0 0 0 .66-2.46l-.2-.34a1.8 1.8 0 0 0-2.46-.66l-.14.07a1.8 1.8 0 0 1-1.8 0l-.4-.22a1.8 1.8 0 0 1-.9-1.56V4.3a1.8 1.8 0 0 0-1.8-1.8Z"/><circle cx="12" cy="12" r="2.75"/>"#,
            false,
        ),
        IconKind::Search => (
            r#"<circle cx="11" cy="11" r="7.5"/><path d="m21 21-4.3-4.3"/>"#,
            false,
        ),
        IconKind::Sparkles => (
            r#"<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/>"#,
            false,
        ),
        IconKind::Palette => (
            r#"<circle cx="13.5" cy="6.5" r="1"/><circle cx="17.5" cy="10.5" r="1"/><circle cx="8.5" cy="7.5" r="1"/><circle cx="6.5" cy="12.5" r="1"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"/>"#,
            false,
        ),
        IconKind::Sprout => (
            r#"<path d="M7 20h10"/><path d="M10 20c5.5-2.5.8-6.4 3-10"/><path d="M9.5 9.4c1.1.8 1.8 2.2 2.3 3.7-2 .4-3.5.4-4.8-.3-1.2-.6-2.3-1.9-3-4.2 2.8-.5 4.4 0 5.5.8z"/><path d="M14.1 6a7 7 0 0 0-1.1 4c1.9-.1 3.3-.6 4.3-1.4 1-1 1.6-2.3 1.7-4.6-2.7.1-4 1-4.9 2z"/>"#,
            false,
        ),
        IconKind::Briefcase => (
            r#"<rect width="20" height="14" x="2" y="6" rx="2"/><path d="M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16"/>"#,
            false,
        ),
        IconKind::Code => (r#"<path d="m18 16 4-4-4-4"/><path d="m6 8-4 4 4 4"/><path d="m14.5 4-5 16"/>"#, false),
        IconKind::Compass => (
            r#"<circle cx="12" cy="12" r="10"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/>"#,
            false,
        ),
        IconKind::Moon => (r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#, false),
        IconKind::Flame => (
            r#"<path d="M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z"/>"#,
            false,
        ),
        IconKind::Music => (
            r#"<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>"#,
            false,
        ),
        IconKind::Library => (
            r#"<rect width="20" height="5" x="2" y="3" rx="1"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>"#,
            false,
        ),
        IconKind::Link => (
            r#"<path d="M9 17H7A5 5 0 0 1 7 7h2"/><path d="M15 7h2a5 5 0 1 1 0 10h-2"/><line x1="8" x2="16" y1="12" y2="12"/>"#,
            false,
        ),
        IconKind::Sliders => (
            r#"<line x1="21" x2="14" y1="4" y2="4"/><line x1="10" x2="3" y1="4" y2="4"/><line x1="21" x2="12" y1="12" y2="12"/><line x1="8" x2="3" y1="12" y2="12"/><line x1="21" x2="16" y1="20" y2="20"/><line x1="12" x2="3" y1="20" y2="20"/><line x1="14" x2="14" y1="2" y2="6"/><line x1="8" x2="8" y1="10" y2="14"/><line x1="16" x2="16" y1="18" y2="22"/>"#,
            false,
        ),
        IconKind::Ellipsis => (
            r#"<circle cx="12" cy="12" r="1.15"/><circle cx="18" cy="12" r="1.15"/><circle cx="6" cy="12" r="1.15"/>"#,
            true,
        ),
        IconKind::ChevronUp => (r#"<path d="m18 15-6-6-6 6"/>"#, false),
        IconKind::ChevronDown => (r#"<path d="m6 9 6 6 6-6"/>"#, false),
        IconKind::ChevronRight => (r#"<path d="m9 18 6-6-6-6"/>"#, false),
        IconKind::Trash => (
            r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>"#,
            false,
        ),
        IconKind::Shield => (
            r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>"#,
            false,
        ),
        IconKind::Pause => (
            r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#,
            true,
        ),
        IconKind::Play => (r#"<polygon points="6 3 20 12 6 21 6 3"/>"#, true),
        IconKind::Explorer => (
            r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>"#,
            false,
        ),
        IconKind::Globe => (
            r#"<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>"#,
            false,
        ),
        IconKind::Keyboard => (
            r#"<rect width="20" height="16" x="2" y="4" rx="2"/><path d="M6 8h.01"/><path d="M10 8h.01"/><path d="M14 8h.01"/><path d="M18 8h.01"/><path d="M8 12h.01"/><path d="M12 12h.01"/><path d="M16 12h.01"/><path d="M7 16h10"/>"#,
            false,
        ),
        IconKind::Users => (
            r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>"#,
            false,
        ),
        IconKind::Layers => (
            r#"<path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>"#,
            false,
        ),
        IconKind::CraniumMark => (
            r#"<g transform="scale(0.428571)"><path d="M33.3232 52.0297L28 56L22.6768 52.0297L25.0958 33.0855L10.0649 44.6731L4 42L4.74054 35.3577L22.1898 28L4.74054 20.6423L4 14L10.0649 11.3269L25.0958 22.9145L22.6768 3.97031L28 0L33.3232 3.97031L30.9042 22.9145L45.9351 11.3269L52 14L51.2595 20.6423L33.8102 28L51.2595 35.3577L52 42L45.9351 44.6731L30.9042 33.0855L33.3232 52.0297Z"/></g>"#,
            true,
        ),
        IconKind::Gauge => (
            r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#,
            false,
        ),
        IconKind::Power => (
            r#"<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>"#,
            false,
        ),
        IconKind::RotateCcw => (
            r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"#,
            false,
        ),
        IconKind::Info => (
            r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#,
            false,
        ),
        IconKind::Puzzle => (
            r#"<path d="M19.439 7.85c-.049.322.059.648.289.878l1.568 1.568c.47.47.706 1.087.706 1.704s-.235 1.233-.706 1.704l-1.611 1.611a.98.98 0 0 1-.837.276c-.47-.07-.802-.48-.968-.925a2.501 2.501 0 1 0-3.214 3.214c.446.166.855.497.925.968a.979.979 0 0 1-.276.837l-1.61 1.61a2.404 2.404 0 0 1-1.705.707 2.402 2.402 0 0 1-1.704-.706l-1.568-1.568a1.026 1.026 0 0 0-.877-.29c-.493.074-.84.504-1.02.968a2.5 2.5 0 1 1-3.237-3.237c.464-.18.894-.527.967-1.02a1.026 1.026 0 0 0-.289-.877l-1.568-1.568A2.402 2.402 0 0 1 1.998 12c0-.617.236-1.234.706-1.704L4.23 8.77c.24-.24.581-.353.917-.303.515.077.877.528 1.073 1.01a2.5 2.5 0 1 0 3.259-3.259c-.482-.196-.933-.558-1.01-1.073-.05-.336.062-.676.303-.917l1.525-1.525A2.402 2.402 0 0 1 12 1.998c.617 0 1.234.236 1.704.706l1.568 1.568c.23.23.556.338.877.29.493-.074.84-.504 1.02-.968a2.5 2.5 0 1 1 3.237 3.237c-.464.18-.894.527-.967 1.02Z"/>"#,
            false,
        ),
    }
}

fn rasterize_lucide(kind: IconKind, logical_s: f32, tex_px: u32) -> Option<ColorImage> {
    let (inner, filled) = svg_inner(kind);
    let desired_stroke = if logical_s <= 13.5 {
        1.45
    } else if logical_s <= 16.5 {
        1.55
    } else {
        1.68
    };
    let stroke_w = format!("{:.2}", desired_stroke * (24.0 / logical_s.max(10.0)));
    let svg = if filled {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="white" stroke="white" stroke-width="{stroke_w}" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#
        )
    } else {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="{stroke_w}" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"#
        )
    };
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(&svg, &opt).ok()?;
    // 3x CPU supersampling downsampled cleanly to exact 1:1 physical pixels (`tex_px`),
    // avoiding GPU minification aliasing when `egui-wgpu` has no mipmaps.
    let ss = 3_u32;
    let hi_px = tex_px * ss;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(hi_px, hi_px)?;
    let scale = hi_px as f32 / 24.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let data = pixmap.data();
    let mut rgba = Vec::with_capacity((tex_px * tex_px * 4) as usize);
    let stride = hi_px as usize;
    for oy in 0..(tex_px as usize) {
        for ox in 0..(tex_px as usize) {
            let mut sum_a = 0u32;
            for sy in 0..(ss as usize) {
                for sx in 0..(ss as usize) {
                    let idx = ((oy * (ss as usize) + sy) * stride + (ox * (ss as usize) + sx)) * 4 + 3;
                    sum_a += data[idx] as u32;
                }
            }
            let a = ((sum_a + 4) / (ss * ss)).min(255) as u8;
            rgba.push(255);
            rgba.push(255);
            rgba.push(255);
            rgba.push(a);
        }
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [tex_px as usize, tex_px as usize],
        &rgba,
    ))
}

const ALL_ICONS: &[IconKind] = &[
    IconKind::Back,
    IconKind::Forward,
    IconKind::Reload,
    IconKind::Stop,
    IconKind::SidebarToggle,
    IconKind::Lock,
    IconKind::Warning,
    IconKind::StarOutline,
    IconKind::StarFilled,
    IconKind::Copy,
    IconKind::Check,
    IconKind::SplitView,
    IconKind::Reader,
    IconKind::Folder,
    IconKind::FolderPlus,
    IconKind::Plus,
    IconKind::Close,
    IconKind::PinOutline,
    IconKind::PinFilled,
    IconKind::Volume,
    IconKind::Muted,
    IconKind::Download,
    IconKind::History,
    IconKind::Settings,
    IconKind::Search,
    IconKind::Sparkles,
    IconKind::Palette,
    IconKind::Sprout,
    IconKind::Briefcase,
    IconKind::Code,
    IconKind::Compass,
    IconKind::Moon,
    IconKind::Flame,
    IconKind::Music,
    IconKind::Library,
    IconKind::Link,
    IconKind::Sliders,
    IconKind::Ellipsis,
    IconKind::ChevronUp,
    IconKind::ChevronDown,
    IconKind::ChevronRight,
    IconKind::Trash,
    IconKind::Shield,
    IconKind::Pause,
    IconKind::Play,
    IconKind::Explorer,
    IconKind::Globe,
    IconKind::Keyboard,
    IconKind::Users,
    IconKind::Layers,
    IconKind::CraniumMark,
    IconKind::Gauge,
    IconKind::Power,
    IconKind::RotateCcw,
    IconKind::Info,
];

fn icon_tex_options() -> TextureOptions {
    TextureOptions {
        magnification: TextureFilter::Linear,
        minification: TextureFilter::Linear,
        mipmap_mode: None,
        ..Default::default()
    }
}

/// Pre-warms exact 1:1 physical-pixel crisp SVG icon textures matching current monitor DPI (`ppp`).
pub fn ensure_icon_atlas(ctx: &egui::Context) {
    let ppp = ctx.pixels_per_point().max(1.0);
    let ppp_x100 = (ppp * 100.0).round() as u32;
    let prev = LAST_ATLAS_PPP_X100.load(std::sync::atomic::Ordering::Relaxed);
    if prev == ppp_x100 {
        return;
    }
    LAST_ATLAS_PPP_X100.store(ppp_x100, std::sync::atomic::Ordering::Relaxed);
    let map = ICON_ATLAS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        for &logical_s in &[12_u32, 14_u32, 15_u32, 16_u32, 18_u32, 20_u32] {
            let phys_px = ((logical_s as f32) * ppp).round().clamp(12.0, 96.0) as u32;
            for &kind in ALL_ICONS {
                if !guard.contains_key(&(kind, phys_px)) {
                    if let Some(img) = rasterize_lucide(kind, logical_s as f32, phys_px) {
                        let handle = ctx.load_texture(
                            format!("cranium_svg_{kind:?}_{phys_px}"),
                            img,
                            icon_tex_options(),
                        );
                        guard.insert((kind, phys_px), handle);
                    }
                }
            }
        }
    }
}

/// Pure vector 4x-MSAA animated folder icon with crisp lid/flap transition (`open_t`: 0..1).
pub fn draw_animated_folder(
    painter: &Painter,
    c: Pos2,
    s: f32,
    tint: Color32,
    fill: Color32,
    back: Color32,
    open_t: f32,
) {
    let t = open_t.clamp(0.0, 1.0);
    let w = s * 0.92;
    let h = s * 0.74;
    let x0 = c.x - w * 0.5;
    let y0 = c.y - h * 0.48;

    // Back tab silhouette
    let tab_r = Rect::from_min_size(Pos2::new(x0, y0), egui::vec2(w * 0.44, h * 0.34));
    painter.rect_filled(tab_r, CornerRadius::same(2), back);

    let back_body = Rect::from_min_size(
        Pos2::new(x0, y0 + h * 0.14),
        egui::vec2(w, h * 0.86),
    );
    painter.rect(
        back_body,
        CornerRadius::same(3),
        back,
        Stroke::new(1.0, tint.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );

    // Subtle crisp inner page peek when opening
    if t > 0.04 {
        let peek = t * 1.8;
        let sheet_r = Rect::from_min_size(
            Pos2::new(x0 + w * 0.14, y0 + h * 0.17 - peek),
            egui::vec2(w * 0.72, h * 0.32),
        );
        painter.rect_filled(
            sheet_r,
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(255, 255, 255, (140.0 * t) as u8),
        );
    }

    // Animated tilting front pocket
    let flap_top = y0 + h * (0.28 + t * 0.11);
    let slant = t * 1.4;
    let pocket_pts = vec![
        Pos2::new(x0 + slant, flap_top),
        Pos2::new(x0 + w - slant, flap_top),
        Pos2::new(x0 + w, y0 + h),
        Pos2::new(x0, y0 + h),
    ];
    painter.add(egui::Shape::convex_polygon(
        pocket_pts,
        fill,
        Stroke::new(1.15, tint.gamma_multiply(0.85)),
    ));
}

/// Crisp `expand_more` chevron rotating smoothly `0° (open, v)` ↔ `-90° (collapsed, >)`.
pub fn draw_rotated_chevron(painter: &Painter, c: Pos2, s: f32, color: Color32, open_t: f32) {
    let angle = (open_t.clamp(0.0, 1.0) - 1.0) * std::f32::consts::FRAC_PI_2;
    let (sin_a, cos_a) = angle.sin_cos();
    let r = s * 0.25;
    // Down-pointing chevron in local coordinates (`expand_more`)
    let pts_local = [
        egui::vec2(-r * 1.15, -r * 0.55),
        egui::vec2(0.0, r * 0.65),
        egui::vec2(r * 1.15, -r * 0.55),
    ];
    let rotated: Vec<Pos2> = pts_local
        .iter()
        .map(|v| {
            Pos2::new(
                c.x + v.x * cos_a - v.y * sin_a,
                c.y + v.x * sin_a + v.y * cos_a,
            )
        })
        .collect();
    painter.add(egui::Shape::line(
        rotated,
        Stroke::new(1.5, color),
    ));
}

/// Draws any slim physical-pixel SVG icon rotated around its center (`angle_rad`).
pub fn draw_icon_rotated(
    painter: &Painter,
    c: Pos2,
    s: f32,
    kind: IconKind,
    color: Color32,
    angle_rad: f32,
) {
    if angle_rad.abs() < 0.005 {
        draw_icon(painter, c, s, kind, color);
        return;
    }
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    // Use clean 2x supersample (no mipmap blur) only during active rotation so diagonal spinning edges stay silky
    let phys_px = (s * ppp * 2.0).round().clamp(24.0, 128.0) as u32;
    let map = ICON_ATLAS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        let tex = guard.entry((kind, phys_px + 100_000)).or_insert_with(|| {
            let img = rasterize_lucide(kind, s, phys_px).unwrap_or_else(|| {
                ColorImage::filled([phys_px as usize, phys_px as usize], Color32::TRANSPARENT)
            });
            painter.ctx().load_texture(
                format!("cranium_svgrot_{kind:?}_{phys_px}"),
                img,
                icon_tex_options(),
            )
        });
        let h = s * 0.5;
        let (sin_a, cos_a) = angle_rad.sin_cos();
        let rot = |dx: f32, dy: f32| -> Pos2 {
            Pos2::new(c.x + dx * cos_a - dy * sin_a, c.y + dx * sin_a + dy * cos_a)
        };
        let mut mesh = egui::epaint::Mesh::with_texture(tex.id());
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rot(-h, -h),
            uv: Pos2::new(0.0, 0.0),
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rot(h, -h),
            uv: Pos2::new(1.0, 0.0),
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rot(h, h),
            uv: Pos2::new(1.0, 1.0),
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rot(-h, h),
            uv: Pos2::new(0.0, 1.0),
            color,
        });
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Crisp animated Download icon: circular live progress ring when active, check pulse on completion.
pub fn draw_animated_download_icon(
    painter: &Painter,
    c: Pos2,
    s: f32,
    color: Color32,
    accent: Color32,
    active_progress: Option<f32>,
    complete_pulse: f32,
) {
    if let Some(p) = active_progress {
        let r = s * 0.64;
        painter.circle_stroke(c, r, Stroke::new(1.6, color.gamma_multiply(0.24)));
        let segs = 28;
        let end = (p.clamp(0.04, 1.0) * segs as f32).round() as usize;
        let mut pts = Vec::with_capacity(end + 1);
        for i in 0..=end {
            let ang = -std::f32::consts::FRAC_PI_2
                + (i as f32 / segs as f32) * std::f32::consts::TAU;
            pts.push(Pos2::new(c.x + r * ang.cos(), c.y + r * ang.sin()));
        }
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(pts, Stroke::new(1.8, accent)));
        }
        draw_icon(painter, c, s * 0.86, IconKind::Download, accent);
    } else if complete_pulse > 0.01 {
        let ring_r = s * (0.58 + (1.0 - complete_pulse) * 0.28);
        painter.circle_stroke(
            c,
            ring_r,
            Stroke::new(1.6, Color32::from_rgb(76, 195, 138).gamma_multiply(complete_pulse)),
        );
        draw_icon(
            painter,
            c,
            s,
            IconKind::Check,
            Color32::from_rgb(76, 195, 138),
        );
    } else {
        draw_icon(painter, c, s, IconKind::Download, color);
    }
}

pub fn draw_favicon_or_fallback(
    painter: &Painter,
    center: Pos2,
    size: f32,
    texture: Option<&egui::TextureHandle>,
    fallback_color: Color32,
) {
    if let Some(tex) = texture {
        let ppp = painter.ctx().pixels_per_point().max(1.0);
        let tex_w = (tex.resolution()[0] as f32 / ppp).max(8.0);
        let half = tex_w * 0.5;
        let min_x = ((center.x - half) * ppp).round() / ppp;
        let min_y = ((center.y - half) * ppp).round() / ppp;
        let rect = Rect::from_min_size(Pos2::new(min_x, min_y), egui::vec2(tex_w, tex_w));
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        draw_icon(painter, center, size * 0.92, IconKind::Globe, fallback_color);
    }
}

pub fn icon_button(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    kind: IconKind,
    size: f32,
    icon_color: Color32,
    hover_bg: Color32,
    enabled: bool,
    tooltip: &str,
) -> Response {
    let box_size = egui::vec2(size, size);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, _) = ui.allocate_exact_size(box_size, Sense::hover());
    let resp = ui.interact(rect, ui.scope_id().with(id_salt), sense);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(7), hover_bg);
    }
    let col = if enabled {
        icon_color
    } else {
        icon_color.gamma_multiply(0.32)
    };
    draw_icon(ui.painter(), rect.center(), size * 0.56, kind, col);
    resp.on_hover_text(tooltip)
}

pub fn draw_icon(painter: &Painter, c: Pos2, s: f32, kind: IconKind, color: Color32) {
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    // Exact 1:1 physical pixels rasterized via 3x CPU supersampling for razor-sharp edges without wgpu minification shimmer
    let phys_px = (s * ppp).round().clamp(12.0, 128.0) as u32;
    let map = ICON_ATLAS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        let tex = guard.entry((kind, phys_px)).or_insert_with(|| {
            let img = rasterize_lucide(kind, s, phys_px).unwrap_or_else(|| {
                ColorImage::filled([phys_px as usize, phys_px as usize], Color32::TRANSPARENT)
            });
            painter.ctx().load_texture(
                format!("cranium_svg_{kind:?}_{phys_px}"),
                img,
                icon_tex_options(),
            )
        });
        let actual_w = (phys_px as f32) / ppp;
        let half = actual_w * 0.5;
        let min_x = ((c.x - half) * ppp).round() / ppp;
        let min_y = ((c.y - half) * ppp).round() / ppp;
        let rect = Rect::from_min_size(Pos2::new(min_x, min_y), egui::vec2(actual_w, actual_w));
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            color,
        );
        return;
    }
    painter.circle_stroke(c, s * 0.35, Stroke::new(1.3, color));
}
