//! Textured, rotatable Minecraft player preview rendered with egui meshes.
use eframe::egui::{self, Color32, Pos2, Rect, Sense, TextureHandle, TextureOptions, Vec2};
use eframe::epaint::{Mesh, Vertex};
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct SkinPreview {
    cached_path: Option<PathBuf>,
    texture: Option<TextureHandle>,
    yaw: f32,
    last_drag_delta: Vec2,
}

#[derive(Clone, Copy)]
struct Face {
    points: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    depth: f32,
}

fn face(points: [[f32; 3]; 4], rect: (f32, f32, f32, f32), yaw: f32) -> Face {
    let (u, v, w, h) = rect;
    let uv = [
        [u / 64.0, v / 64.0],
        [(u + w) / 64.0, v / 64.0],
        [(u + w) / 64.0, (v + h) / 64.0],
        [u / 64.0, (v + h) / 64.0],
    ];
    let depth = points.iter().map(|p| -p[0] * yaw.sin() + p[2] * yaw.cos()).sum::<f32>() / 4.0;
    Face { points, uv, depth }
}

fn cube(
    out: &mut Vec<Face>,
    bounds: (f32, f32, f32, f32, f32, f32),
    front: (f32, f32, f32, f32),
    back: (f32, f32, f32, f32),
    right: (f32, f32, f32, f32),
    left: (f32, f32, f32, f32),
    top: (f32, f32, f32, f32),
    yaw: f32,
) {
    let (x0, x1, y0, y1, z0, z1) = bounds;
    if yaw.cos() >= 0.0 {
        out.push(face([[x0,y1,z0],[x1,y1,z0],[x1,y0,z0],[x0,y0,z0]], front, yaw));
    } else {
        out.push(face([[x1,y1,z1],[x0,y1,z1],[x0,y0,z1],[x1,y0,z1]], back, yaw));
    }
    if yaw.sin() > 0.015 {
        out.push(face([[x1,y1,z0],[x1,y1,z1],[x1,y0,z1],[x1,y0,z0]], right, yaw));
    } else if yaw.sin() < -0.015 {
        out.push(face([[x0,y1,z1],[x0,y1,z0],[x0,y0,z0],[x0,y0,z1]], left, yaw));
    }
    out.push(face([[x0,y1,z1],[x1,y1,z1],[x1,y1,z0],[x0,y1,z0]], top, yaw));
}

fn project(p: [f32; 3], center: Pos2, scale: f32, yaw: f32, pitch: f32) -> Pos2 {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let x = p[0] * cy + p[2] * sy;
    let z = -p[0] * sy + p[2] * cy;
    let y = p[1] * cp + z * sp;
    Pos2::new(center.x + x * scale, center.y - y * scale)
}

fn build_faces(yaw: f32) -> Vec<Face> {
    let mut f = Vec::with_capacity(48);
    // Base skin layers.
    cube(&mut f, (-4.0,4.0,24.0,32.0,-2.0,2.0), (8.0,8.0,8.0,8.0), (24.0,8.0,8.0,8.0), (0.0,8.0,8.0,8.0), (16.0,8.0,8.0,8.0), (8.0,0.0,8.0,8.0), yaw);
    cube(&mut f, (-4.0,4.0,12.0,24.0,-2.0,2.0), (20.0,20.0,8.0,12.0), (32.0,20.0,8.0,12.0), (16.0,20.0,4.0,12.0), (28.0,20.0,4.0,12.0), (20.0,16.0,8.0,4.0), yaw);
    cube(&mut f, (4.0,8.0,12.0,24.0,-2.0,2.0), (44.0,20.0,4.0,12.0), (52.0,20.0,4.0,12.0), (40.0,20.0,4.0,12.0), (48.0,20.0,4.0,12.0), (44.0,16.0,4.0,4.0), yaw);
    cube(&mut f, (-8.0,-4.0,12.0,24.0,-2.0,2.0), (36.0,52.0,4.0,12.0), (44.0,52.0,4.0,12.0), (32.0,52.0,4.0,12.0), (40.0,52.0,4.0,12.0), (36.0,48.0,4.0,4.0), yaw);
    cube(&mut f, (-4.0,0.0,0.0,12.0,-2.0,2.0), (4.0,20.0,4.0,12.0), (12.0,20.0,4.0,12.0), (0.0,20.0,4.0,12.0), (8.0,20.0,4.0,12.0), (4.0,16.0,4.0,4.0), yaw);
    cube(&mut f, (0.0,4.0,0.0,12.0,-2.0,2.0), (20.0,52.0,4.0,12.0), (28.0,52.0,4.0,12.0), (16.0,52.0,4.0,12.0), (24.0,52.0,4.0,12.0), (20.0,48.0,4.0,4.0), yaw);

    // Transparent second layers: hat, jacket, sleeves and trousers.
    cube(&mut f, (-4.25,4.25,24.25,32.25,-2.25,2.25), (40.0,8.0,8.0,8.0), (56.0,8.0,8.0,8.0), (32.0,8.0,8.0,8.0), (48.0,8.0,8.0,8.0), (40.0,0.0,8.0,8.0), yaw);
    cube(&mut f, (-4.2,4.2,12.2,24.2,-2.2,2.2), (20.0,36.0,8.0,12.0), (32.0,36.0,8.0,12.0), (16.0,36.0,4.0,12.0), (28.0,36.0,4.0,12.0), (20.0,32.0,8.0,4.0), yaw);
    cube(&mut f, (3.8,8.2,12.2,24.2,-2.2,2.2), (44.0,36.0,4.0,12.0), (52.0,36.0,4.0,12.0), (40.0,36.0,4.0,12.0), (48.0,36.0,4.0,12.0), (44.0,32.0,4.0,4.0), yaw);
    cube(&mut f, (-8.2,-3.8,12.2,24.2,-2.2,2.2), (52.0,52.0,4.0,12.0), (60.0,52.0,4.0,12.0), (48.0,52.0,4.0,12.0), (56.0,52.0,4.0,12.0), (52.0,48.0,4.0,4.0), yaw);
    cube(&mut f, (-4.2,0.0,-0.2,12.2,-2.2,2.2), (4.0,36.0,4.0,12.0), (12.0,36.0,4.0,12.0), (0.0,36.0,4.0,12.0), (8.0,36.0,4.0,12.0), (4.0,32.0,4.0,4.0), yaw);
    cube(&mut f, (0.0,4.2,-0.2,12.2,-2.2,2.2), (20.0,52.0,4.0,12.0), (28.0,52.0,4.0,12.0), (16.0,52.0,4.0,12.0), (24.0,52.0,4.0,12.0), (20.0,48.0,4.0,4.0), yaw);

    f.sort_by(|a,b| b.depth.total_cmp(&a.depth));
    f
}

fn paint_model(ui: &mut egui::Ui, rect: Rect, texture: &TextureHandle, yaw: f32) {
    let pitch = 0.16_f32;
    let faces = build_faces(yaw);
    let origin = Pos2::new(0.0, 0.0);

    // Measure the actual projected geometry at this rotation. A fixed assumed
    // width/height makes the model unnecessarily small on narrow displays.
    let projected: Vec<Pos2> = faces
        .iter()
        .flat_map(|face| face.points.iter())
        .map(|point| project(*point, origin, 1.0, yaw, pitch))
        .collect();
    let min_x = projected.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let max_x = projected.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    let min_y = projected.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_y = projected.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
    let model_width = (max_x - min_x).max(1.0);
    let model_height = (max_y - min_y).max(1.0);

    let bounds = rect.shrink(12.0);
    let scale = (bounds.width() * 0.88 / model_width)
        .min(bounds.height() * 0.90 / model_height);
    let center = Pos2::new(
        bounds.center().x - (min_x + max_x) * 0.5 * scale,
        bounds.center().y - (min_y + max_y) * 0.5 * scale,
    );

    let mut mesh = Mesh::with_texture(texture.id());
    for face in faces {
        let base = mesh.vertices.len() as u32;
        for i in 0..4 {
            mesh.vertices.push(Vertex {
                pos: project(face.points[i], center, scale, yaw, pitch),
                uv: egui::pos2(face.uv[i][0], face.uv[i][1]),
                color: Color32::WHITE,
            });
        }
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    ui.painter().with_clip_rect(rect).add(mesh);
}
impl SkinPreview {
    fn load(&mut self, ctx: &egui::Context, path: &PathBuf) {
        if self.cached_path.as_ref() == Some(path) { return; }
        self.cached_path = Some(path.clone());
        self.texture = image::open(path).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture("minecraft-skin-3d-preview", color, TextureOptions::NEAREST)
        });
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, path: Option<PathBuf>) {
        let Some(path) = path else {
            ui.label("Import or select a saved skin to preview it.");
            return;
        };
        self.load(ui.ctx(), &path);
        let Some(texture) = self.texture.as_ref() else {
            ui.colored_label(Color32::LIGHT_RED, "Could not load this skin image.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("3D skin preview").strong());
            ui.label(egui::RichText::new("Drag to rotate").weak());
        });
        let available_width = ui.available_width().max(1.0);
        // Respect narrow Steam Deck side panels instead of forcing a 150pt minimum
        // that can overflow the content column. Use the full available width on desktop.
        let preview_width = available_width.min(340.0);
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(preview_width, 340.0),
            Sense::drag(),
        );
        if response.drag_started() {
            self.last_drag_delta = Vec2::ZERO;
        }
        if response.dragged() {
            let current = response.drag_delta();
            self.yaw += (current.x - self.last_drag_delta.x) * 0.012;
            self.last_drag_delta = current;
            self.yaw = self.yaw.rem_euclid(std::f32::consts::TAU);
        } else {
            self.last_drag_delta = Vec2::ZERO;
        }
        ui.painter().rect_filled(rect, 8.0, ui.visuals().faint_bg_color);
        paint_model(ui, rect.shrink(8.0), texture, self.yaw);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
}
