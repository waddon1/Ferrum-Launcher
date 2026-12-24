//! Pack icons: downloaded once, cached on disk, decoded off the UI thread.

use super::theme::{DIM, HOVER};
use crate::events::{self, Event};
use crate::modrinth;
use eframe::egui::{self, Align2, FontId};
use std::collections::{HashMap, VecDeque};
use tokio::runtime::Handle;

// ---- icons -----------------------------------------------------------------------------------

enum Slot {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

/// Downloads (once, cached on disk), decodes and draws pack icons without blocking the UI.
pub(super) struct IconCache {
    handle: Handle,
    slots: HashMap<String, Slot>,
    insertion_order: VecDeque<String>,
}

const MAX_RESIDENT_ICONS: usize = 128;

fn icon_cache_path(url: &str) -> std::path::PathBuf {
    use sha1::{Digest, Sha1};
    crate::util::root()
        .join("icons")
        .join(crate::util::hex(Sha1::digest(url.as_bytes())))
}

async fn load_icon(url: &str) -> Option<(usize, usize, Vec<u8>)> {
    let is_player_skin = reqwest::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("mc-heads.net")
            && u.path().starts_with("/avatar/")
    });
    let is_cape_texture = reqwest::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("textures.minecraft.net")
            && u.path().starts_with("/texture/")
    });
    let is_curseforge_icon = reqwest::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https" && u.host_str() == Some("media.forgecdn.net")
    });
    // Static, first-party game key art used by the Core Library cards.
    let is_game_artwork = reqwest::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && matches!(u.host_str(), Some("www.minecraft.net") | Some("cdn.akamai.steamstatic.com"))
            && u.path().ends_with(".jpg")
    });
    if !modrinth::icon_host_ok(url) && !is_player_skin && !is_cape_texture && !is_curseforge_icon && !is_game_artwork {
        return None;
    }
    let path = icon_cache_path(url);
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) if b.len() <= 8 * 1024 * 1024 => b,
        _ => {
            let b = crate::util::get_bytes_capped(url, 8 * 1024 * 1024)
                .await
                .ok()?;
            if let Some(parent) = path.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            // A cache write must never leave a truncated icon that looks like a valid cache hit.
            let mut tmp = path.clone().into_os_string();
            tmp.push(".part");
            let tmp = std::path::PathBuf::from(tmp);
            if tokio::fs::write(&tmp, &b).await.is_ok() {
                let _ = tokio::fs::rename(&tmp, &path).await;
            }
            b
        }
    };
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    tokio::task::spawn_blocking(move || {
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(256 * 1024 * 1024);
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        reader.limits(limits);
        let decode_size = if is_game_artwork { 512 } else { 128 };
        let img = reader.decode().ok()?.thumbnail(decode_size, decode_size).to_rgba8();
        Some((img.width() as usize, img.height() as usize, img.into_raw()))
    })
    .await
    .ok()
    .flatten()
}

impl IconCache {
    pub(super) fn new(handle: Handle) -> Self {
        Self {
            handle,
            slots: HashMap::new(),
            insertion_order: VecDeque::new(),
        }
    }

    /// Record the outcome of a background load: turn the decoded pixels into a texture, or note the failure.
    pub(super) fn finish(
        &mut self,
        ctx: &egui::Context,
        url: String,
        image: Option<(usize, usize, Vec<u8>)>,
    ) {
        let slot = match image {
            Some((w, h, rgba)) => {
                let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                Slot::Ready(ctx.load_texture(&url, ci, egui::TextureOptions::LINEAR))
            }
            None => Slot::Failed,
        };
        self.slots.insert(url, slot);
        // TextureHandles own image allocations; bound the resident cache so
        // visiting many pages cannot grow it without limit.
        while self.slots.len() > MAX_RESIDENT_ICONS {
            let Some(oldest) = self.insertion_order.pop_front() else { break };
            if !matches!(self.slots.get(&oldest), Some(Slot::Loading)) {
                self.slots.remove(&oldest);
            }
        }
    }

    fn request(&mut self, url: &str) {
        if !self.slots.contains_key(url) {
            self.insertion_order.push_back(url.to_string());
        }
        self.slots.insert(url.to_string(), Slot::Loading);
        let url = url.to_string();
        let h = self.handle.clone();
        h.spawn(async move {
            let image = load_icon(&url).await;
            events::emit(Event::Icon { url, image });
        });
    }

    /// Draw an official Minecraft cape texture without stretching its native aspect ratio.
    pub(super) fn show_cape(&mut self, ui: &mut egui::Ui, url: &str, size: f32) {
        if !url.is_empty() && !self.slots.contains_key(url) {
            self.request(url);
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        ui.painter().rect_filled(rect, 8.0, HOVER);
        if let Some(Slot::Ready(tex)) = self.slots.get(url) {
            let source = tex.size_vec2();
            let scale = ((size - 10.0) / source.x.max(1.0))
                .min((size - 10.0) / source.y.max(1.0));
            let draw_size = source * scale;
            let draw_rect = egui::Rect::from_center_size(rect.center(), draw_size);
            ui.painter().image(
                tex.id(),
                draw_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Cape",
                FontId::proportional(size * 0.2),
                DIM,
            );
        }
    }

    /// Draw wide game key art while preserving a readable fallback during loading or offline use.
    pub(super) fn show_banner(
        &mut self,
        ui: &mut egui::Ui,
        url: Option<&str>,
        name: &str,
        width: f32,
        height: f32,
    ) {
        let size = egui::vec2(width.max(1.0), height.max(1.0));
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(rect, 10.0, HOVER);
        if let Some(url) = url {
            if !self.slots.contains_key(url) {
                self.request(url);
            }
            if let Some(Slot::Ready(tex)) = self.slots.get(url) {
                let source = tex.size_vec2();
                let source_ratio = source.x / source.y.max(1.0);
                let target_ratio = size.x / size.y.max(1.0);
                let uv = if source_ratio > target_ratio {
                    let visible = target_ratio / source_ratio;
                    egui::Rect::from_min_max(
                        egui::pos2((1.0 - visible) * 0.5, 0.0),
                        egui::pos2((1.0 + visible) * 0.5, 1.0),
                    )
                } else {
                    let visible = source_ratio / target_ratio;
                    egui::Rect::from_min_max(
                        egui::pos2(0.0, (1.0 - visible) * 0.5),
                        egui::pos2(1.0, (1.0 + visible) * 0.5),
                    )
                };
                ui.painter().image(tex.id(), rect, uv, egui::Color32::WHITE);
                ui.painter().rect_stroke(
                    rect,
                    10.0,
                    egui::Stroke::new(1.0, HOVER),
                    egui::StrokeKind::Inside,
                );
                return;
            }
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(18.0),
            DIM,
        );
    }

    /// Draw the icon, or a rounded tile with the pack's first letter while it loads / if it has none.
    pub(super) fn show(&mut self, ui: &mut egui::Ui, url: Option<&str>, name: &str, size: f32) {
        let dim = egui::vec2(size, size);
        if let Some(url) = url {
            if !self.slots.contains_key(url) {
                self.request(url);
            }
            if let Some(Slot::Ready(tex)) = self.slots.get(url) {
                ui.add(
                    egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex))
                        .fit_to_exact_size(dim)
                        .corner_radius(12.0),
                );
                return;
            }
        }
        let (rect, _) = ui.allocate_exact_size(dim, egui::Sense::hover());
        ui.painter().rect_filled(rect, 12.0, HOVER);
        let letter = name
            .chars()
            .next()
            .map_or_default(|c| c.to_uppercase().to_string());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            letter,
            FontId::proportional(size * 0.45),
            DIM,
        );
    }
}
