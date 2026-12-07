use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use egui::{ColorImage, TextureFilter, TextureHandle, TextureOptions};
use image::{imageops::FilterType, RgbaImage};

fn favicon_tex_options() -> TextureOptions {
    TextureOptions {
        magnification: TextureFilter::Linear,
        minification: TextureFilter::Linear,
        mipmap_mode: None,
        ..Default::default()
    }
}

struct DecodedSource {
    host: String,
    rgba_img: Option<Arc<RgbaImage>>,
}

pub struct FaviconCache {
    cache_dir: PathBuf,
    sources: HashMap<String, Option<Arc<RgbaImage>>>,
    textures: HashMap<(String, u32), TextureHandle>,
    in_flight: HashSet<String>,
    tx: Sender<DecodedSource>,
    rx: Receiver<DecodedSource>,
}

impl FaviconCache {
    pub fn new(data_dir: &std::path::Path) -> Self {
        let cache_dir = data_dir.join("favicons");
        let _ = fs::create_dir_all(&cache_dir);
        let (tx, rx) = mpsc::channel();
        Self {
            cache_dir,
            sources: HashMap::new(),
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            tx,
            rx,
        }
    }

    pub fn host_for_url(url: &str) -> Option<String> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("about:")
            || trimmed.starts_with("chrome:")
            || trimmed.starts_with("cranium:")
        {
            return None;
        }
        let after = trimmed.split("://").nth(1).unwrap_or(trimmed);
        let host_port = after.split('/').next().unwrap_or(after);
        let host = host_port
            .split(':')
            .next()
            .unwrap_or(host_port)
            .trim()
            .to_ascii_lowercase();
        if host.is_empty() || !host.contains('.') || host == "localhost" {
            return None;
        }
        Some(host)
    }

    pub fn poll(&mut self, _ctx: &egui::Context) -> bool {
        let mut updated = false;
        while let Ok(item) = self.rx.try_recv() {
            self.in_flight.remove(&item.host);
            self.textures.retain(|(h, _), _| h != &item.host);
            self.sources.insert(item.host, item.rgba_img);
            updated = true;
        }
        updated
    }

    #[allow(dead_code)]
    pub fn texture_for_url(&mut self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        self.texture_for_url_at(ctx, url, 24.0)
    }

    /// Returns a 1:1 physical-pixel Lanczos3-downsampled favicon texture for crisp, zero-aliasing rendering on `wgpu`.
    pub fn texture_for_url_at(
        &mut self,
        ctx: &egui::Context,
        url: &str,
        logical_size: f32,
    ) -> Option<TextureHandle> {
        let host = Self::host_for_url(url)?;
        let ppp = ctx.pixels_per_point().max(1.0);
        let target_px = (logical_size * ppp).round().clamp(16.0, 256.0) as u32;

        if let Some(tex) = self.textures.get(&(host.clone(), target_px)) {
            return Some(tex.clone());
        }

        if let Some(src_opt) = self.sources.get(&host) {
            let src = src_opt.as_ref()?;
            let tex = build_crisp_texture(ctx, &host, src, target_px);
            self.textures.insert((host, target_px), tex.clone());
            return Some(tex);
        }

        if !self.in_flight.contains(&host) {
            self.in_flight.insert(host.clone());
            let disk_path = self
                .cache_dir
                .join(format!("hd256_{}.png", sanitize_host(&host)));
            if let Ok(bytes) = fs::read(&disk_path) {
                if let Some(img) = decode_rgba_image(&bytes) {
                    if img.width() >= 48 && img.height() >= 48 {
                        let img_arc = Arc::new(img);
                        let tex = build_crisp_texture(ctx, &host, &img_arc, target_px);
                        self.in_flight.remove(&host);
                        self.sources.insert(host.clone(), Some(img_arc));
                        self.textures.insert((host, target_px), tex.clone());
                        return Some(tex);
                    }
                }
            }

            let tx = self.tx.clone();
            let host_bg = host.clone();
            std::thread::spawn(move || {
                let agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(4)))
                    .build()
                    .new_agent();
                let candidates = [
                    format!("https://www.google.com/s2/favicons?domain={host_bg}&sz=256"),
                    format!("https://unavatar.io/{host_bg}?size=256"),
                    format!("https://icons.duckduckgo.com/ip3/{host_bg}.ico"),
                ];
                let mut best: Option<(Vec<u8>, RgbaImage)> = None;
                for url in candidates {
                    if let Ok(mut resp) = agent.get(&url).call() {
                        if let Ok(bytes) = resp.body_mut().read_to_vec() {
                            if let Some(img) = decode_rgba_image(&bytes) {
                                let area = img.width().saturating_mul(img.height());
                                let best_area = best
                                    .as_ref()
                                    .map(|(_, b)| b.width().saturating_mul(b.height()))
                                    .unwrap_or(0);
                                if area > best_area {
                                    best = Some((bytes, img));
                                }
                                if best.as_ref().map(|(_, b)| b.width() >= 96).unwrap_or(false) {
                                    break;
                                }
                            }
                        }
                    }
                }
                if let Some((bytes, img)) = best {
                    let _ = fs::write(&disk_path, &bytes);
                    let _ = tx.send(DecodedSource {
                        host: host_bg,
                        rgba_img: Some(Arc::new(img)),
                    });
                    return;
                }
                let _ = tx.send(DecodedSource {
                    host: host_bg,
                    rgba_img: None,
                });
            });
        }
        None
    }
}

fn sanitize_host(host: &str) -> String {
    host.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn decode_rgba_image(bytes: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(img)
}

fn build_crisp_texture(
    ctx: &egui::Context,
    host: &str,
    src: &RgbaImage,
    target_px: u32,
) -> TextureHandle {
    let resized = if src.width() == target_px && src.height() == target_px {
        src.clone()
    } else {
        image::imageops::resize(src, target_px, target_px, FilterType::Lanczos3)
    };
    let (w, h) = resized.dimensions();
    let mut raw = resized.into_raw();

    // Smooth subpixel anti-aliased squircle mask at exact physical output resolution
    let wf = w as f32;
    let hf = h as f32;
    let radius = (wf.min(hf) * 0.22).max(2.0);
    let half_w = wf * 0.5;
    let half_h = hf * 0.5;
    let inner_x = (half_w - radius).max(0.0);
    let inner_y = (half_h - radius).max(0.0);

    for y in 0..h {
        let py = (y as f32 + 0.5 - half_h).abs() - inner_y;
        for x in 0..w {
            let px = (x as f32 + 0.5 - half_w).abs() - inner_x;
            if px > 0.0 && py > 0.0 {
                let dist = (px * px + py * py).sqrt();
                let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
                let idx = ((y * w + x) * 4 + 3) as usize;
                raw[idx] = ((raw[idx] as f32) * cov).round() as u8;
            }
        }
    }

    let color_img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &raw);
    ctx.load_texture(
        format!("fav:{host}:{target_px}"),
        color_img,
        favicon_tex_options(),
    )
}
