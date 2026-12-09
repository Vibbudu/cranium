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
    seeded_hosts: HashSet<String>,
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
            seeded_hosts: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Accepts native favicon URLs reported by Chromium (`OnFaviconURLChange`),
    /// upgrading any missing or low-resolution (<64px) favicon with the site's actual SVG/HD icon.
    pub fn seed_favicon_urls(&mut self, page_url: &str, icon_urls: &[String]) {
        let Some(host) = Self::host_for_url(page_url) else {
            return;
        };
        if icon_urls.is_empty() || self.seeded_hosts.contains(&host) || self.in_flight.contains(&host) {
            return;
        }
        let already_hd = self
            .sources
            .get(&host)
            .and_then(|o| o.as_ref())
            .map(|img| img.width() >= 96 && img.height() >= 96)
            .unwrap_or(false);
        if already_hd {
            self.seeded_hosts.insert(host);
            return;
        }
        self.seeded_hosts.insert(host.clone());
        self.in_flight.insert(host.clone());

        let disk_path = self
            .cache_dir
            .join(format!("hd256_{}.png", sanitize_host(&host)));
        let tx = self.tx.clone();
        let mut urls: Vec<String> = icon_urls
            .iter()
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .cloned()
            .collect();
        urls.push(format!("https://{host}/apple-touch-icon.png"));
        let existing_best = self
            .sources
            .get(&host)
            .and_then(|o| o.as_ref())
            .map(|img| img.width().saturating_mul(img.height()))
            .unwrap_or(0);

        std::thread::spawn(move || {
            let agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(4)))
                .build()
                .new_agent();
            let mut best: Option<(Vec<u8>, RgbaImage)> = None;
            let mut best_area = existing_best;
            for u in urls {
                if let Ok(mut resp) = agent.get(&u).call() {
                    if let Ok(bytes) = resp.body_mut().read_to_vec() {
                        if let Some(img) = decode_rgba_image(&bytes) {
                            let area = img.width().saturating_mul(img.height());
                            if area > best_area {
                                best_area = area;
                                best = Some((bytes, img));
                                if best_area >= 128 * 128 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if let Some((_raw, img)) = best {
                if let Ok(png_out) = std::io::Cursor::new(Vec::new()).pipe_png(&img)
                {
                    let _ = fs::write(&disk_path, &png_out);
                }
                let _ = tx.send(DecodedSource {
                    host,
                    rgba_img: Some(Arc::new(img)),
                });
            } else {
                // Keep existing cached source if any; only clear in_flight cleanly on poll
                if existing_best == 0 {
                    let _ = tx.send(DecodedSource { host, rgba_img: None });
                }
            }
        });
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
    // Support vector SVG favicons directly via resvg at crisp 128x128!
    let trimmed = bytes
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(32)
        .collect::<Vec<u8>>();
    if trimmed.starts_with(b"<svg") || trimmed.starts_with(b"<?xml") {
        if let Ok(s) = std::str::from_utf8(bytes) {
            if s.contains("<svg") {
                let opt = resvg::usvg::Options::default();
                if let Ok(tree) = resvg::usvg::Tree::from_str(s, &opt) {
                    let px = 128_u32;
                    if let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(px, px) {
                        let sx = px as f32 / tree.size().width().max(1.0);
                        let sy = px as f32 / tree.size().height().max(1.0);
                        resvg::render(
                            &tree,
                            resvg::tiny_skia::Transform::from_scale(sx, sy),
                            &mut pixmap.as_mut(),
                        );
                        let mut rgba = Vec::with_capacity(pixmap.data().len());
                        for ch in pixmap.data().chunks_exact(4) {
                            let a = ch[3];
                            if a == 0 {
                                rgba.extend_from_slice(&[0, 0, 0, 0]);
                            } else {
                                let af = a as f32 / 255.0;
                                rgba.push(((ch[0] as f32 / af).min(255.0)).round() as u8);
                                rgba.push(((ch[1] as f32 / af).min(255.0)).round() as u8);
                                rgba.push(((ch[2] as f32 / af).min(255.0)).round() as u8);
                                rgba.push(a);
                            }
                        }
                        return RgbaImage::from_raw(px, px, rgba);
                    }
                }
            }
        }
    }
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(img)
}

trait PipePng: Sized {
    fn pipe_png(self, img: &RgbaImage) -> Result<Vec<u8>, ()>;
}

impl PipePng for std::io::Cursor<Vec<u8>> {
    fn pipe_png(mut self, img: &RgbaImage) -> Result<Vec<u8>, ()> {
        let dyn_img = image::DynamicImage::ImageRgba8(img.clone());
        dyn_img
            .write_to(&mut self, image::ImageFormat::Png)
            .map_err(|_| ())?;
        Ok(self.into_inner())
    }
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
