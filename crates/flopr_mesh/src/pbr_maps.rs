//! Procedural tangent-space normal and metallic-roughness PBR maps derived from `SurfacePattern3D`.

use crate::decal::encode_rgba_png;
use crate::spec::{MeshMaterialSpec, SurfacePattern3D};
use crate::uv_ao::pattern_mask;
use glam::Vec3;

fn supports_micro_surface(pattern: SurfacePattern3D) -> bool {
    !matches!(pattern, SurfacePattern3D::Solid | SurfacePattern3D::Gradient)
}

fn pattern_height_and_rough_delta(pattern: SurfacePattern3D, u: f32, v: f32, scale: f32) -> (f32, f32) {
    let mask = pattern_mask(pattern, u, v, scale);
    match pattern {
        SurfacePattern3D::Solid | SurfacePattern3D::Gradient => (0.5, 0.0),
        SurfacePattern3D::Brick => (1.0 - mask, (mask - 0.30) * 0.36),
        SurfacePattern3D::Wood => (mask, (0.50 - mask) * 0.24),
        SurfacePattern3D::Stone => (mask, (0.58 - mask) * 0.28),
        SurfacePattern3D::BrushedMetal => (mask, (0.50 - mask) * 0.14),
        SurfacePattern3D::Noise => (mask, (mask - 0.50) * 0.18),
        SurfacePattern3D::Fabric => (mask, (0.50 - mask) * 0.20),
        SurfacePattern3D::Leather => (mask, (0.50 - mask) * 0.26),
        SurfacePattern3D::Fur => (mask, (0.50 - mask) * 0.18),
        SurfacePattern3D::PanelLines => (1.0 - mask, (mask - 0.35) * 0.32),
        SurfacePattern3D::CarbonFiber => (mask, (0.50 - mask) * 0.22),
    }
}

fn bump_gain(pattern: SurfacePattern3D) -> f32 {
    match pattern {
        SurfacePattern3D::Solid | SurfacePattern3D::Gradient => 0.0,
        SurfacePattern3D::BrushedMetal => 0.06,
        SurfacePattern3D::Noise => 0.09,
        SurfacePattern3D::Fabric => 0.18,
        SurfacePattern3D::Leather => 0.22,
        SurfacePattern3D::CarbonFiber => 0.24,
        SurfacePattern3D::Wood => 0.28,
        SurfacePattern3D::Fur => 0.34,
        SurfacePattern3D::PanelLines => 0.55,
        SurfacePattern3D::Stone => 0.58,
        SurfacePattern3D::Brick => 0.95,
    }
}

pub fn generate_pattern_normal_png(mat: &MeshMaterialSpec) -> Option<Vec<u8>> {
    if mat.unlit || mat.texture_path.is_some() || !supports_micro_surface(mat.pattern) {
        return None;
    }
    let size = 256u32;
    let scale = mat.pattern_scale.max(0.5);
    let amount = mat.pattern_amount.clamp(0.0, 1.0);
    let gain = bump_gain(mat.pattern) * (0.35 + 0.65 * amount) / scale.sqrt().max(0.75);
    let step = 1.0 / size as f32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        for px in 0..size {
            let u = px as f32 * step;
            let v = py as f32 * step;
            let h_l = pattern_height_and_rough_delta(mat.pattern, (u - step).rem_euclid(1.0), v, scale).0;
            let h_r = pattern_height_and_rough_delta(mat.pattern, (u + step).rem_euclid(1.0), v, scale).0;
            let h_d = pattern_height_and_rough_delta(mat.pattern, u, (v - step).rem_euclid(1.0), scale).0;
            let h_u = pattern_height_and_rough_delta(mat.pattern, u, (v + step).rem_euclid(1.0), scale).0;
            // Calibrated tangent-space slope avoids over-tilted aluminum-foil distortion on brushed/matte PBR materials.
            let dh_du = ((h_r - h_l) * 0.5 * 8.5 * gain).clamp(-0.45, 0.45);
            let dh_dv = ((h_u - h_d) * 0.5 * 8.5 * gain).clamp(-0.45, 0.45);
            let n = Vec3::new(-dh_du, -dh_dv, 1.0).normalize();
            let idx = ((py * size + px) * 4) as usize;
            rgba[idx] = ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 1] = ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 2] = ((n.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 3] = 255;
        }
    }
    encode_rgba_png(&rgba, size, size)
}

pub fn generate_pattern_mr_png(mat: &MeshMaterialSpec) -> Option<Vec<u8>> {
    if mat.unlit || mat.texture_path.is_some() || !supports_micro_surface(mat.pattern) {
        return None;
    }
    let size = 256u32;
    let scale = mat.pattern_scale.max(0.5);
    let amount = mat.pattern_amount.clamp(0.0, 1.0);
    let base_rough = mat.roughness.clamp(0.04, 1.0);
    let mod_amp = 0.35 + 0.65 * amount;
    let step = 1.0 / size as f32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        for px in 0..size {
            let u = px as f32 * step;
            let v = py as f32 * step;
            let (_, r_delta) = pattern_height_and_rough_delta(mat.pattern, u, v, scale);
            let rough = (base_rough + r_delta * mod_amp).clamp(0.05, 0.98);
            // glTF 2.0 MR layout: G = roughness, B = metallic multiplier (1.0 preserves metallicFactor).
            let r_byte = (rough * 255.0).round().clamp(12.0, 252.0) as u8;
            let idx = ((py * size + px) * 4) as usize;
            rgba[idx] = 255;
            rgba[idx + 1] = r_byte;
            rgba[idx + 2] = 255;
            rgba[idx + 3] = 255;
        }
    }
    encode_rgba_png(&rgba, size, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uv_ao::generate_pattern_rgba;

    #[test]
    fn procedural_pbr_maps_generate_non_flat_normals_and_roughness() {
        for pat in [
            SurfacePattern3D::Fabric,
            SurfacePattern3D::Leather,
            SurfacePattern3D::Fur,
            SurfacePattern3D::Brick,
        ] {
            let mat = MeshMaterialSpec {
                color: String::from("#8b5a2b"),
                roughness: 0.6,
                pattern: pat,
                pattern_scale: 4.0,
                pattern_amount: 0.65,
                ..Default::default()
            };
            let nrm_png = generate_pattern_normal_png(&mat).expect("normal png");
            let mr_png = generate_pattern_mr_png(&mat).expect("mr png");
            let nrm_img = image::load_from_memory(&nrm_png).unwrap().into_rgba8();
            let mr_img = image::load_from_memory(&mr_png).unwrap().into_rgba8();
            let alb = generate_pattern_rgba(&mat, None, 64);
            assert!(!alb.is_empty());

            let (mut min_nx, mut max_nx) = (255u8, 0u8);
            for p in nrm_img.pixels() {
                min_nx = min_nx.min(p.0[0]);
                max_nx = max_nx.max(p.0[0]);
            }
            assert!(max_nx > min_nx + 10, "pattern {pat:?} normal map looks flat");

            let (mut min_g, mut max_g) = (255u8, 0u8);
            for p in mr_img.pixels() {
                min_g = min_g.min(p.0[1]);
                max_g = max_g.max(p.0[1]);
            }
            assert!(max_g > min_g + 4, "pattern {pat:?} MR roughness looks flat");
        }
    }
}
