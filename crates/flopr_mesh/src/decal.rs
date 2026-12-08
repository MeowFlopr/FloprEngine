use crate::spec::{MeshMaterialSpec, SurfacePattern3D, resolve_color_srgb};
use crate::uv_ao::generate_pattern_rgba;
use glam::Vec3;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DECAL_CANVAS_SIZE: u32 = 1024;
pub const DECAL_CORNER_UV: [f32; 2] = [1.5 / 1024.0, 1.5 / 1024.0];
const DECAL_MIN_UV: f32 = 4.0 / 1024.0;
const DECAL_MAX_UV: f32 = 1020.0 / 1024.0;

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DecalProjection3D {
    #[default]
    #[serde(alias = "front", alias = "FrontPlanar", alias = "front_planar")]
    Front,
    #[serde(alias = "back")]
    Back,
    #[serde(alias = "left")]
    Left,
    #[serde(alias = "right")]
    Right,
    #[serde(alias = "top", alias = "TopPlanar", alias = "top_planar")]
    Top,
    #[serde(alias = "front_spherical", alias = "frontspherical", alias = "head_front")]
    FrontSpherical,
}

impl DecalProjection3D {
    const ALL: [Self; 6] = [
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::FrontSpherical,
    ];

    fn facing(self, normal: Vec3) -> f32 {
        match self {
            Self::Front | Self::FrontSpherical => normal.z,
            Self::Back => -normal.z,
            Self::Left => -normal.x,
            Self::Right => normal.x,
            Self::Top => normal.y,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DecalLayout {
    active: [bool; 6],
}

impl DecalLayout {
    pub(crate) fn new(projections: impl IntoIterator<Item = DecalProjection3D>) -> Self {
        let mut layout = Self::default();
        for projection in projections {
            layout.active[projection as usize] = true;
        }
        layout
    }

    fn tile_count(self) -> usize {
        self.active.into_iter().filter(|&active| active).count()
    }

    fn tile(self, projection: DecalProjection3D) -> usize {
        self.active[..projection as usize]
            .iter()
            .filter(|&&active| active)
            .count()
    }

    fn grid(self) -> [usize; 2] {
        match self.tile_count() {
            0 | 1 => [1, 1],
            2 => [2, 1],
            3 | 4 => [2, 2],
            _ => [3, 2],
        }
    }

    pub(crate) fn triangle_uvs(
        self,
        points: [Vec3; 3],
        min: Vec3,
        extent: Vec3,
        normal: Vec3,
    ) -> Option<[[f32; 2]; 3]> {
        if self.active == [false; 6] {
            return None;
        }
        let mut facing = 0.1;
        let mut chosen = None;
        for projection in DecalProjection3D::ALL {
            if self.active[projection as usize] {
                let score = projection.facing(normal);
                if score > facing {
                    facing = score;
                    chosen = Some(projection);
                }
            }
        }
        let [cols, rows] = self.grid();
        let Some(projection) = chosen else {
            let [u, v] = DECAL_CORNER_UV;
            return Some([[u / cols as f32, v / rows as f32]; 3]);
        };
        let tile = self.tile(projection);
        let tile_x = tile % cols;
        let tile_y = tile / cols;
        Some(points.map(|point| {
            let [u, v] = project_decal_uv(point, min, extent, projection);
            [(u + tile_x as f32) / cols as f32, (v + tile_y as f32) / rows as f32]
        }))
    }

    fn encode(self, canvases: &[Vec<u8>]) -> Option<Vec<u8>> {
        let size = DECAL_CANVAS_SIZE as usize;
        if let [canvas] = canvases {
            return encode_rgba_png(canvas, DECAL_CANVAS_SIZE, DECAL_CANVAS_SIZE);
        }
        let [cols, rows] = self.grid();
        let width = cols * size;
        let height = rows * size;
        let mut atlas = vec![0; width * height * 4];
        let row_bytes = size * 4;
        for (tile, canvas) in canvases.iter().enumerate() {
            let x = tile % cols * size;
            let y = tile / cols * size;
            for (row, src) in canvas.chunks_exact(row_bytes).enumerate() {
                let start = ((y + row) * width + x) * 4;
                atlas[start..start + row_bytes].copy_from_slice(src);
            }
        }
        encode_rgba_png(&atlas, width as u32, height as u32)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialDecalSpec {
    pub texture_path: String,
    #[serde(default)]
    pub projection: DecalProjection3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_one")]
    pub opacity: f32,
}

impl MaterialDecalSpec {
    pub fn resolved_rect(&self) -> [f32; 4] {
        if let Some(r) = self.rect {
            let u0 = r[0].min(r[2]);
            let v0 = r[1].min(r[3]);
            let u1 = r[0].max(r[2]).max(u0 + 1e-4);
            let v1 = r[1].max(r[3]).max(v0 + 1e-4);
            return [u0, v0, u1, v1];
        }
        let c = self.center.unwrap_or([0.5, 0.5]);
        let s = self.size.unwrap_or([1.0, 1.0]);
        let hw = s[0].abs().max(1e-4) * 0.5;
        let hh = s[1].abs().max(1e-4) * 0.5;
        [c[0] - hw, c[1] - hh, c[0] + hw, c[1] + hh]
    }
}

pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

pub fn is_triangle_facing(proj: DecalProjection3D, normal: Vec3) -> bool {
    proj.facing(normal) > 0.1
}

pub fn project_decal_uv(
    pos: Vec3,
    bmin: Vec3,
    raw_ext: Vec3,
    proj: DecalProjection3D,
) -> [f32; 2] {
    let nx = ((pos.x - bmin.x) / raw_ext.x).clamp(0.0, 1.0);
    let ny = (1.0 - (pos.y - bmin.y) / raw_ext.y).clamp(0.0, 1.0);
    let nz = ((pos.z - bmin.z) / raw_ext.z).clamp(0.0, 1.0);
    let (u, v) = match proj {
        DecalProjection3D::Front => (nx, ny),
        DecalProjection3D::Back => (1.0 - nx, ny),
        DecalProjection3D::Right => (1.0 - nz, ny),
        DecalProjection3D::Left => (nz, ny),
        DecalProjection3D::Top => (nx, nz),
        DecalProjection3D::FrontSpherical => {
            let center = bmin + raw_ext * 0.5;
            let half = (raw_ext * 0.5).max(Vec3::splat(1e-4));
            let rel = (pos - center) / half;
            let az = rel.x.atan2(rel.z.max(0.05));
            let el = rel.y.atan2((rel.x * rel.x + rel.z * rel.z).sqrt().max(0.05));
            (
                0.5 + az / std::f32::consts::PI,
                0.5 - el / std::f32::consts::PI,
            )
        }
    };
    [
        u.clamp(DECAL_MIN_UV, DECAL_MAX_UV),
        v.clamp(DECAL_MIN_UV, DECAL_MAX_UV),
    ]
}

pub fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut png_bytes = Vec::new();
    let encoder = PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(rgba, width.max(1), height.max(1), image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(png_bytes)
}

fn resolve_texture_path(rel_or_abs: &str, project_root: Option<&Path>) -> Option<PathBuf> {
    let trimmed = rel_or_abs.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        Some(p.to_path_buf())
    } else if let Some(root) = project_root {
        Some(root.join(p))
    } else {
        Some(p.to_path_buf())
    }
}

pub fn load_material_texture_png(
    rel_or_abs: &str,
    project_root: Option<&Path>,
) -> Option<Vec<u8>> {
    let resolved = resolve_texture_path(rel_or_abs, project_root)?;
    let bytes = std::fs::read(&resolved).ok()?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(bytes);
    }
    let rgba = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    encode_rgba_png(rgba.as_raw(), w, h)
}

pub fn load_image_rgba(rel_or_abs: &str, project_root: Option<&Path>) -> Option<RgbaImage> {
    let resolved = resolve_texture_path(rel_or_abs, project_root)?;
    let bytes = std::fs::read(&resolved).ok()?;
    image::load_from_memory(&bytes).ok().map(|i| i.into_rgba8())
}

fn sample_premul_linear(img: &RgbaImage, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return [0.0; 4];
    }
    let sx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let sy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = sx.floor() as u32;
    let y0 = sy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;

    let read_premul = |x: u32, y: u32| -> [f32; 4] {
        let px = img.get_pixel(x, y).0;
        let a = px[3] as f32 / 255.0;
        [
            srgb_to_linear(px[0] as f32 / 255.0) * a,
            srgb_to_linear(px[1] as f32 / 255.0) * a,
            srgb_to_linear(px[2] as f32 / 255.0) * a,
            a,
        ]
    };

    let c00 = read_premul(x0, y0);
    let c10 = read_premul(x1, y0);
    let c01 = read_premul(x0, y1);
    let c11 = read_premul(x1, y1);

    let mut out = [0.0_f32; 4];
    for k in 0..4 {
        let top = c00[k] + (c10[k] - c00[k]) * fx;
        let bot = c01[k] + (c11[k] - c01[k]) * fx;
        out[k] = top + (bot - top) * fy;
    }
    out
}

fn stamp_decal_onto_canvas(canvas: &mut [u8], size: u32, decal: &MaterialDecalSpec, img: &RgbaImage) {
    let opacity = decal.opacity.clamp(0.0, 1.0);
    if opacity <= 1e-4 {
        return;
    }
    let [u0, v0, u1, v1] = decal.resolved_rect();
    let cx = (u0 + u1) * 0.5;
    let cy = (v0 + v1) * 0.5;
    let w = (u1 - u0).max(1e-4);
    let h = (v1 - v0).max(1e-4);
    let (sin_t, cos_t) = decal.rotation_deg.to_radians().sin_cos();

    let half_diag = 0.5 * (w * w + h * h).sqrt();
    let min_px = (((cx - half_diag) * size as f32).floor() as i32 - 2).clamp(0, size as i32 - 1) as u32;
    let max_px = (((cx + half_diag) * size as f32).ceil() as i32 + 2).clamp(0, size as i32 - 1) as u32;
    let min_py = (((cy - half_diag) * size as f32).floor() as i32 - 2).clamp(0, size as i32 - 1) as u32;
    let max_py = (((cy + half_diag) * size as f32).ceil() as i32 + 2).clamp(0, size as i32 - 1) as u32;

    for py in min_py..=max_py {
        for px in min_px..=max_px {
            let u = (px as f32 + 0.5) / size as f32;
            let v = (py as f32 + 0.5) / size as f32;
            let dx = u - cx;
            let dy = v - cy;
            let rx = dx * cos_t + dy * sin_t;
            let ry = -dx * sin_t + dy * cos_t;
            let du = rx / w + 0.5;
            let dv = ry / h + 0.5;
            if !(0.0..=1.0).contains(&du) || !(0.0..=1.0).contains(&dv) {
                continue;
            }
            let src = sample_premul_linear(img, du, dv);
            let sa = (src[3] * opacity).clamp(0.0, 1.0);
            if sa <= 1e-4 {
                continue;
            }
            let idx = ((py * size + px) * 4) as usize;
            let dst_a = canvas[idx + 3] as f32 / 255.0;
            let inv_sa = 1.0 - sa;
            let out_a = (sa + dst_a * inv_sa).clamp(0.0, 1.0);
            for c in 0..3 {
                let dst_lin = srgb_to_linear(canvas[idx + c] as f32 / 255.0) * dst_a;
                let out_premul = src[c] * opacity + dst_lin * inv_sa;
                let out_lin = if out_a > 1e-5 { out_premul / out_a } else { 0.0 };
                canvas[idx + c] = (linear_to_srgb(out_lin) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            canvas[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

pub fn composite_material_texture_png(
    mat_name: &str,
    mat: &MeshMaterialSpec,
    palette: Option<&str>,
    project_root: Option<&Path>,
) -> (Option<Vec<u8>>, Vec<String>) {
    let mut warnings = Vec::new();
    if mat.decals.is_empty() {
        if let Some(tp) = mat.texture_path.as_deref() {
            if let Some(png) = load_material_texture_png(tp, project_root) {
                return (Some(png), warnings);
            }
            warnings.push(format!(
                "Material '{mat_name}' could not load texture_path '{tp}'"
            ));
        }
        return (crate::uv_ao::generate_pattern_png(mat, palette), warnings);
    }

    let size = DECAL_CANVAS_SIZE;
    let base_col = resolve_color_srgb(&mat.color, palette);
    let base_px = [
        (base_col[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (base_col[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (base_col[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (base_col[3].clamp(0.0, 1.0) * 255.0).round() as u8,
    ];

    let canvas = if let Some(tp) = mat.texture_path.as_deref() {
        if let Some(img) = load_image_rgba(tp, project_root) {
            image::imageops::resize(&img, size, size, FilterType::Triangle).into_raw()
        } else {
            warnings.push(format!(
                "Material '{mat_name}' could not load texture_path '{tp}'"
            ));
            generate_pattern_rgba(mat, palette, size)
        }
    } else if mat.pattern != SurfacePattern3D::Solid {
        generate_pattern_rgba(mat, palette, size)
    } else {
        let mut buf = vec![0u8; (size * size * 4) as usize];
        for px in buf.chunks_exact_mut(4) {
            px.copy_from_slice(&base_px);
        }
        buf
    };

    let corner_px = [canvas[0], canvas[1], canvas[2], canvas[3]];
    let layout = DecalLayout::new(mat.decals.iter().map(|decal| decal.projection));
    let mut canvases = vec![canvas; layout.tile_count()];
    for decal in &mat.decals {
        if let Some(img) = load_image_rgba(&decal.texture_path, project_root) {
            stamp_decal_onto_canvas(&mut canvases[layout.tile(decal.projection)], size, decal, &img);
        } else {
            warnings.push(format!(
                "Material '{mat_name}' could not load decal texture '{}'",
                decal.texture_path
            ));
        }
    }

    for py in 0..4u32 {
        for px in 0..4u32 {
            let idx = ((py * size + px) * 4) as usize;
            canvases[0][idx..idx + 4].copy_from_slice(&corner_px);
        }
    }

    (layout.encode(&canvases), warnings)
}
