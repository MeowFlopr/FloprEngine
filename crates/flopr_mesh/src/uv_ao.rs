use crate::decal::{DecalLayout, DecalProjection3D, encode_rgba_png};
use crate::rig_skin::{SkinBindSpec, VertexSkinWeights};
use crate::spec::{AoMode, MeshMaterialSpec, SurfacePattern3D, UvProjection3D, resolve_color_srgb};
use crate::surface_nets::RawMesh3D;
use glam::{Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy)]
pub struct MeshVertexFull {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tangent: [f32; 4],
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct ExtraMeshPrimitive {
    pub material_name: String,
    pub vertices: Vec<MeshVertexFull>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct ProcessedPartMesh {
    pub name: String,
    pub parent: Option<String>,
    pub pivot: [f32; 3],
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub material_name: String,
    pub skin_bind: Option<SkinBindSpec>,
    pub vertices: Vec<MeshVertexFull>,
    pub indices: Vec<u32>,
    pub extra_primitives: Vec<ExtraMeshPrimitive>,
    pub exact_skin_weights: Option<Vec<VertexSkinWeights>>,
}

fn hash3(ix: i32, iy: i32, iz: i32) -> f32 {
    let mut h = (ix.wrapping_mul(374761393))
        .wrapping_add(iy.wrapping_mul(668265263))
        .wrapping_add(iz.wrapping_mul(2147483647)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn value_noise_2d_tile(u: f32, v: f32, px: i32, py: i32) -> f32 {
    let px = px.max(1);
    let py = py.max(1);
    let x = u.rem_euclid(1.0) * px as f32;
    let y = v.rem_euclid(1.0) * py as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let ix0 = ix.rem_euclid(px);
    let ix1 = (ix + 1).rem_euclid(px);
    let iy0 = iy.rem_euclid(py);
    let iy1 = (iy + 1).rem_euclid(py);
    let a = hash3(ix0, iy0, 0);
    let b = hash3(ix1, iy0, 0);
    let c = hash3(ix0, iy1, 0);
    let d = hash3(ix1, iy1, 0);
    let x0 = a + (b - a) * ux;
    let x1 = c + (d - c) * ux;
    x0 + (x1 - x0) * uy
}

fn fbm_2d_tile(u: f32, v: f32, px: i32, py: i32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut mx = px.max(1);
    let mut my = py.max(1);
    for _ in 0..4 {
        sum += amp * value_noise_2d_tile(u, v, mx, my);
        mx *= 2;
        my *= 2;
        amp *= 0.5;
    }
    sum
}

fn cell_grain_2d_tile(u: f32, v: f32, px: i32, py: i32) -> f32 {
    let px = px.max(2);
    let py = py.max(2);
    let x = u.rem_euclid(1.0) * px as f32;
    let y = v.rem_euclid(1.0) * py as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let mut d1 = 8.0_f32;
    let mut d2 = 8.0_f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx_i = (ix + dx).rem_euclid(px);
            let cy_i = (iy + dy).rem_euclid(py);
            let cx = dx as f32 + hash3(cx_i, cy_i, 11) * 0.78 + 0.11;
            let cy = dy as f32 + hash3(cx_i, cy_i, 37) * 0.78 + 0.11;
            let d = ((cx - fx).powi(2) + (cy - fy).powi(2)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    ((d2 - d1) * 1.45).clamp(0.0, 1.0)
}

pub(crate) fn pattern_mask(pattern: SurfacePattern3D, u: f32, v: f32, scale: f32) -> f32 {
    let u = u.rem_euclid(1.0);
    let v = v.rem_euclid(1.0);
    let p = |mult: f32| -> i32 { (scale * mult).round().max(2.0) as i32 };
    match pattern {
        SurfacePattern3D::Solid => 0.0,
        SurfacePattern3D::Noise => fbm_2d_tile(u, v, p(3.0), p(3.0)),
        SurfacePattern3D::Wood => {
            let warp = fbm_2d_tile(u, v, p(1.5), p(4.0)) * 1.4;
            let freq = p(6.0) as f32;
            let rings = ((u * freq + warp) * PI).sin() * 0.5 + 0.5;
            rings * 0.75 + value_noise_2d_tile(u, v, p(8.0), p(2.0)) * 0.25
        }
        SurfacePattern3D::Stone => {
            let n1 = fbm_2d_tile(u, v, p(3.0), p(3.0));
            let speck = value_noise_2d_tile(u, v, p(14.0), p(14.0));
            (n1 * 0.65 + speck * 0.35).clamp(0.0, 1.0)
        }
        SurfacePattern3D::BrushedMetal => {
            let streak = value_noise_2d_tile(u, v, p(1.5), p(32.0));
            streak * 0.78 + fbm_2d_tile(u, v, p(1.0), p(8.0)) * 0.22
        }
        SurfacePattern3D::Brick => {
            let rows = (p(3.0).max(2) / 2 * 2) as f32;
            let cols = p(2.0) as f32;
            let row = (v * rows).floor();
            let offset = if (row as i32) % 2 == 0 { 0.0 } else { 0.5 };
            let bx = (u * cols + offset).fract();
            let by = (v * rows).fract();
            let du = bx.min(1.0 - bx);
            let dv = by.min(1.0 - by);
            if du < 0.032 || dv < 0.042 {
                0.95
            } else {
                fbm_2d_tile(u, v, p(4.0), p(4.0)) * 0.35
            }
        }
        SurfacePattern3D::Gradient => v.clamp(0.0, 1.0),
        SurfacePattern3D::Fabric => {
            let cells = (p(36.0) / 2 * 2).max(2) as f32;
            let wu = u * cells;
            let wv = v * cells;
            let weave = 0.5 + 0.45 * (wu * PI).sin() * (wv * PI).sin();
            (0.26 + weave * 0.58 + fbm_2d_tile(u, v, p(4.0), p(4.0)) * 0.16).clamp(0.0, 1.0)
        }
        SurfacePattern3D::Leather => {
            let pebbles = cell_grain_2d_tile(u, v, p(13.0), p(13.0));
            let macro_crease = fbm_2d_tile(u, v, p(3.5), p(3.5));
            (0.42 + pebbles * 0.38 + macro_crease * 0.20).clamp(0.0, 1.0)
        }
        SurfacePattern3D::Fur => {
            let flow = fbm_2d_tile(u, v, p(3.0), p(2.0)) * 0.12;
            let tuft = fbm_2d_tile(u + flow, v, p(8.0), p(20.0));
            let fine = value_noise_2d_tile(u + flow, v, p(24.0), p(44.0));
            (tuft * 0.65 + fine * 0.35).clamp(0.0, 1.0)
        }
        SurfacePattern3D::PanelLines => {
            let cols = p(1.0).max(2);
            let rows = p(1.0).max(2);
            let cu = (u * cols as f32).fract();
            let cv = (v * rows as f32).fract();
            let cid_u = (u * cols as f32).floor() as i32 % cols;
            let cid_v = (v * rows as f32).floor() as i32 % rows;
            let seam_w = 0.032;
            let du = cu.min(1.0 - cu);
            let dv = cv.min(1.0 - cv);
            let in_seam = du < seam_w || dv < seam_w;
            let r_dist = ((cu - 0.10).powi(2) + (cv - 0.10).powi(2)).sqrt()
                .min(((cu - 0.90).powi(2) + (cv - 0.10).powi(2)).sqrt())
                .min(((cu - 0.10).powi(2) + (cv - 0.90).powi(2)).sqrt())
                .min(((cu - 0.90).powi(2) + (cv - 0.90).powi(2)).sqrt());
            let plate_tint = 0.25 + 0.22 * hash3(cid_u, cid_v, 73);
            if in_seam {
                0.92
            } else if r_dist < 0.032 {
                0.76
            } else {
                (plate_tint + fbm_2d_tile(u, v, p(4.0), p(4.0)) * 0.08).clamp(0.0, 1.0)
            }
        }
        SurfacePattern3D::CarbonFiber => {
            let cells = (p(16.0) / 4 * 4).max(4) as f32;
            let diag = 0.5 + 0.5 * ((u - v) * cells * std::f32::consts::FRAC_PI_2).sin();
            let su = (u * cells * PI).sin().abs().powf(0.6);
            let sv = (v * cells * PI).sin().abs().powf(0.6);
            (0.24 + 0.62 * (diag * su + (1.0 - diag) * sv)).clamp(0.0, 1.0)
        }
    }
}

pub fn generate_pattern_rgba(
    mat: &MeshMaterialSpec,
    palette: Option<&str>,
    size: u32,
) -> Vec<u8> {
    let base = resolve_color_srgb(&mat.color, palette);
    let sec = mat
        .pattern_color
        .as_deref()
        .map(|s| resolve_color_srgb(s, palette))
        .unwrap_or([
            (base[0] * 0.68).clamp(0.0, 1.0),
            (base[1] * 0.65).clamp(0.0, 1.0),
            (base[2] * 0.62).clamp(0.0, 1.0),
            base[3],
        ]);
    let scale = mat.pattern_scale.max(0.5);
    let amount = mat.pattern_amount.clamp(0.0, 1.0);
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        for px in 0..size {
            let u = px as f32 / size as f32;
            let v = py as f32 / size as f32;
            let mask = pattern_mask(mat.pattern, u, v, scale);
            let t = (mask * amount).clamp(0.0, 1.0);
            let idx = ((py * size + px) * 4) as usize;
            for c in 0..3 {
                let col = base[c] * (1.0 - t) + sec[c] * t;
                rgba[idx + c] = (col.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            rgba[idx + 3] = (base[3].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    rgba
}

pub fn generate_pattern_png(mat: &MeshMaterialSpec, palette: Option<&str>) -> Option<Vec<u8>> {
    if mat.pattern == SurfacePattern3D::Solid {
        return None;
    }
    let size = 256u32;
    let rgba = generate_pattern_rgba(mat, palette, size);
    encode_rgba_png(&rgba, size, size)
}

struct TriBvhNode {
    min: Vec3,
    max: Vec3,
    left: Option<Box<TriBvhNode>>,
    right: Option<Box<TriBvhNode>>,
    tris: Vec<[Vec3; 3]>,
}

impl TriBvhNode {
    fn build(mut tris: Vec<[Vec3; 3]>, depth: usize) -> Option<Box<Self>> {
        if tris.is_empty() {
            return None;
        }
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for t in &tris {
            for &p in t {
                bmin = bmin.min(p);
                bmax = bmax.max(p);
            }
        }
        bmin -= Vec3::splat(1e-4);
        bmax += Vec3::splat(1e-4);
        if tris.len() <= 8 || depth >= 14 {
            return Some(Box::new(Self {
                min: bmin,
                max: bmax,
                left: None,
                right: None,
                tris,
            }));
        }
        let ext = bmax - bmin;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };
        tris.sort_by(|a, b| {
            let ca = (a[0] + a[1] + a[2])[axis];
            let cb = (b[0] + b[1] + b[2])[axis];
            ca.total_cmp(&cb)
        });
        let mid = tris.len() / 2;
        let right_tris = tris.split_off(mid);
        let left = Self::build(tris, depth + 1);
        let right = Self::build(right_tris, depth + 1);
        Some(Box::new(Self {
            min: bmin,
            max: bmax,
            left,
            right,
            tris: Vec::new(),
        }))
    }

    fn hits_aabb(&self, origin: Vec3, inv_dir: Vec3, max_t: f32) -> bool {
        let t0 = (self.min - origin) * inv_dir;
        let t1 = (self.max - origin) * inv_dir;
        let tmin = t0.min(t1).max_element().max(0.0);
        let tmax = t0.max(t1).min_element().min(max_t);
        tmax >= tmin
    }

    fn occluded(&self, origin: Vec3, dir: Vec3, inv_dir: Vec3, max_t: f32) -> bool {
        if !self.hits_aabb(origin, inv_dir, max_t) {
            return false;
        }
        for t in &self.tris {
            if ray_triangle_dist(origin, dir, t[0], t[1], t[2], 1e-4, max_t).is_some() {
                return true;
            }
        }
        if let Some(ref l) = self.left
            && l.occluded(origin, dir, inv_dir, max_t)
        {
            return true;
        }
        if let Some(ref r) = self.right
            && r.occluded(origin, dir, inv_dir, max_t)
        {
            return true;
        }
        false
    }

    fn closest_hit(
        &self,
        origin: Vec3,
        dir: Vec3,
        inv_dir: Vec3,
        min_t: f32,
        best_t: &mut f32,
    ) -> bool {
        if !self.hits_aabb(origin, inv_dir, *best_t) {
            return false;
        }
        let mut hit = false;
        for t in &self.tris {
            if let Some(dist) = ray_triangle_dist(origin, dir, t[0], t[1], t[2], min_t, *best_t) {
                *best_t = dist;
                hit = true;
            }
        }
        if let Some(ref l) = self.left
            && l.closest_hit(origin, dir, inv_dir, min_t, best_t)
        {
            hit = true;
        }
        if let Some(ref r) = self.right
            && r.closest_hit(origin, dir, inv_dir, min_t, best_t)
        {
            hit = true;
        }
        hit
    }
}

fn ray_triangle_dist(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    min_t: f32,
    max_t: f32,
) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-6 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = origin - v0;
    let u = s.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t > min_t && t < max_t {
        Some(t)
    } else {
        None
    }
}

fn build_hemisphere_rays(count: usize) -> Vec<Vec3> {
    // Cosine-weighted Fibonacci hemisphere (Malley projection) naturally emphasizes upward lobes.
    let golden = PI * (3.0 - 5.0_f32.sqrt());
    let mut hemi = Vec::with_capacity(count);
    for k in 0..count {
        let u = (k as f32 + 0.5) / count as f32;
        let r = (u * 0.92).sqrt();
        let z = (1.0 - r * r).max(0.06).sqrt();
        let phi = golden * k as f32;
        hemi.push(Vec3::new(phi.cos() * r, phi.sin() * r, z));
    }
    hemi
}

fn append_bvh_tris(
    vertices: &[MeshVertexFull],
    indices: &[u32],
    wm: Mat4,
    tris: &mut Vec<[Vec3; 3]>,
    bmin: &mut Vec3,
    bmax: &mut Vec3,
) {
    let vlen = vertices.len();
    for c in indices.chunks_exact(3) {
        let (a, b, d) = (c[0] as usize, c[1] as usize, c[2] as usize);
        if a < vlen && b < vlen && d < vlen {
            let va = wm.transform_point3(Vec3::from_array(vertices[a].pos));
            let vb = wm.transform_point3(Vec3::from_array(vertices[b].pos));
            let vd = wm.transform_point3(Vec3::from_array(vertices[d].pos));
            *bmin = bmin.min(va).min(vb).min(vd);
            *bmax = bmax.max(va).max(vb).max(vd);
            tris.push([va, vb, vd]);
        }
    }
}

fn bake_vertices_ao_into(
    vertices: &mut [MeshVertexFull],
    indices: &[u32],
    wm: Mat4,
    nrm_mat: Mat4,
    bvh: &TriBvhNode,
    hemi: &[Vec3],
    eps: f32,
    min_t: f32,
    max_dist: f32,
    strength: f32,
    min_ao: f32,
) {
    let n = vertices.len();
    if n == 0 {
        return;
    }
    let mut cache: HashMap<([i32; 3], [i32; 3]), f32> = HashMap::with_capacity(n);
    let ray_count = hemi.len().max(1) as f32;
    let mut raw_ao = vec![1.0_f32; n];
    for (vi, v) in vertices.iter().enumerate() {
        let qp = [
            (v.pos[0] * 10_000.0).round() as i32,
            (v.pos[1] * 10_000.0).round() as i32,
            (v.pos[2] * 10_000.0).round() as i32,
        ];
        let qn = [
            (v.normal[0] * 1_000.0).round() as i32,
            (v.normal[1] * 1_000.0).round() as i32,
            (v.normal[2] * 1_000.0).round() as i32,
        ];
        raw_ao[vi] = *cache.entry((qp, qn)).or_insert_with(|| {
            let p = wm.transform_point3(Vec3::from_array(v.pos));
            let nrm = nrm_mat
                .transform_vector3(Vec3::from_array(v.normal))
                .normalize_or_zero();
            if nrm.length_squared() < 0.5 {
                return 1.0;
            }
            let up = if nrm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            let t = up.cross(nrm).normalize();
            let b = nrm.cross(t);
            let origin = p + nrm * eps;
            let mut occ_acc = 0.0_f32;
            for &local_dir in hemi {
                let dir = (t * local_dir.x + b * local_dir.y + nrm * local_dir.z).normalize();
                let inv_dir = Vec3::new(
                    if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { 1e6 },
                    if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { 1e6 },
                    if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { 1e6 },
                );
                let mut best_t = max_dist;
                if bvh.closest_hit(origin, dir, inv_dir, min_t, &mut best_t) {
                    let falloff = (1.0 - best_t / max_dist).clamp(0.0, 1.0);
                    occ_acc += falloff.powf(1.35);
                }
            }
            (1.0 - (occ_acc / ray_count) * strength).clamp(min_ao, 1.0)
        });
    }

    // 1-pass normal-weighted smoothing suppresses ray aliasing across smooth lobes without bleeding past hard creases.
    let mut accum = vec![0.0_f32; n];
    let mut weight_sum = vec![0.0_f32; n];
    for (i, &val) in raw_ao.iter().enumerate() {
        accum[i] = val * 1.5;
        weight_sum[i] = 1.5;
    }
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let na = Vec3::from_array(vertices[a].normal).normalize_or_zero();
        let nb = Vec3::from_array(vertices[b].normal).normalize_or_zero();
        let nc = Vec3::from_array(vertices[c].normal).normalize_or_zero();
        for &(u, v, nu, nv) in &[(a, b, na, nb), (b, c, nb, nc), (c, a, nc, na)] {
            let align = nu.dot(nv);
            if align > 0.6 {
                let w = align * align;
                accum[u] += raw_ao[v] * w;
                weight_sum[u] += w;
                accum[v] += raw_ao[u] * w;
                weight_sum[v] += w;
            }
        }
    }
    for (i, v) in vertices.iter_mut().enumerate() {
        let aov = (accum[i] / weight_sum[i].max(1e-5)).clamp(min_ao, 1.0);
        v.color[0] *= aov;
        v.color[1] *= aov;
        v.color[2] *= aov;
    }
}

pub(crate) fn bake_assembled_contact_ao(
    parts: &mut [ProcessedPartMesh],
    world_mats: &[Mat4],
    is_unlit: &[bool],
    is_transparent: &[bool],
    mode: AoMode,
    character_hint: bool,
) {
    let total_verts: usize = parts
        .iter()
        .map(|p| p.vertices.len() + p.extra_primitives.iter().map(|e| e.vertices.len()).sum::<usize>())
        .sum();
    let eff_mode = match mode {
        AoMode::Off => return,
        AoMode::Fast => AoMode::Fast,
        AoMode::Quality => AoMode::Quality,
        AoMode::Auto => {
            if character_hint || total_verts > 4000 {
                AoMode::Fast
            } else {
                AoMode::Quality
            }
        }
    };

    let mut tris = Vec::new();
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for (pi, part) in parts.iter().enumerate() {
        if is_transparent.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let wm = world_mats.get(pi).copied().unwrap_or(Mat4::IDENTITY);
        append_bvh_tris(&part.vertices, &part.indices, wm, &mut tris, &mut bmin, &mut bmax);
        for ep in &part.extra_primitives {
            append_bvh_tris(&ep.vertices, &ep.indices, wm, &mut tris, &mut bmin, &mut bmax);
        }
    }
    let Some(bvh) = TriBvhNode::build(tris, 0) else {
        return;
    };
    let diag = (bmax - bmin).length().max(0.2);
    let (ray_count, max_dist, strength, min_ao) = match eff_mode {
        AoMode::Fast => (12usize, diag * 0.24, 0.66_f32, 0.34_f32),
        _ => (24usize, diag * 0.36, 0.68_f32, 0.30_f32),
    };
    let eps = (diag * 0.0035).clamp(0.001, 0.012);
    let min_t = eps * 0.45;
    let hemi = build_hemisphere_rays(ray_count);

    for (pi, part) in parts.iter_mut().enumerate() {
        if is_unlit.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let wm = world_mats.get(pi).copied().unwrap_or(Mat4::IDENTITY);
        let nrm_mat = wm.inverse().transpose();
        bake_vertices_ao_into(
            &mut part.vertices,
            &part.indices,
            wm,
            nrm_mat,
            &bvh,
            &hemi,
            eps,
            min_t,
            max_dist,
            strength,
            min_ao,
        );
        for ep in &mut part.extra_primitives {
            bake_vertices_ao_into(
                &mut ep.vertices,
                &ep.indices,
                wm,
                nrm_mat,
                &bvh,
                &hemi,
                eps,
                min_t,
                max_dist,
                strength,
                min_ao,
            );
        }
    }
}

fn compute_ao_factors(positions: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32]) -> Vec<f32> {
    let n = positions.len();
    if n == 0 || indices.len() < 3 {
        return vec![1.0; n];
    }
    let mut tris = Vec::with_capacity(indices.len() / 3);
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for c in indices.chunks_exact(3) {
        let (a, b, d) = (c[0] as usize, c[1] as usize, c[2] as usize);
        if a < n && b < n && d < n {
            let va = Vec3::from_array(positions[a]);
            let vb = Vec3::from_array(positions[b]);
            let vd = Vec3::from_array(positions[d]);
            bmin = bmin.min(va).min(vb).min(vd);
            bmax = bmax.max(va).max(vb).max(vd);
            tris.push([va, vb, vd]);
        }
    }
    let diag = (bmax - bmin).length().max(0.2);
    let max_dist = diag * 0.45;
    let eps = diag * 0.004;
    let Some(bvh) = TriBvhNode::build(tris, 0) else {
        return vec![1.0; n];
    };

    const RAY_COUNT: usize = 12;
    let golden = PI * (3.0 - 5.0_f32.sqrt());
    let mut hemi = Vec::with_capacity(RAY_COUNT);
    for k in 0..RAY_COUNT {
        let z = ((k as f32 + 0.5) / RAY_COUNT as f32).clamp(0.12, 0.98);
        let r = (1.0 - z * z).sqrt();
        let phi = golden * k as f32;
        hemi.push(Vec3::new(phi.cos() * r, phi.sin() * r, z));
    }

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = Vec3::from_array(positions[i]);
        let nrm = Vec3::from_array(normals[i]).normalize_or_zero();
        if nrm.length_squared() < 0.5 {
            out.push(1.0);
            continue;
        }
        let up = if nrm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let t = up.cross(nrm).normalize();
        let b = nrm.cross(t);
        let origin = p + nrm * eps;
        let mut hits = 0usize;
        for &local_dir in &hemi {
            let dir = (t * local_dir.x + b * local_dir.y + nrm * local_dir.z).normalize();
            let inv_dir = Vec3::new(
                if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { 1e6 },
                if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { 1e6 },
                if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { 1e6 },
            );
            if bvh.occluded(origin, dir, inv_dir, max_dist) {
                hits += 1;
            }
        }
        let occ = 1.0 - (hits as f32 / RAY_COUNT as f32) * 0.58;
        out.push(occ.clamp(0.38, 1.0));
    }
    out
}

fn unwrap_azimuth_tri_uvs(raw: [([f32; 2], bool); 3]) -> [[f32; 2]; 3] {
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut non_pole_count = 0usize;
    for &(uv, is_pole) in &raw {
        if !is_pole {
            min_u = min_u.min(uv[0]);
            max_u = max_u.max(uv[0]);
            non_pole_count += 1;
        }
    }
    let wrap = non_pole_count > 0 && (max_u - min_u) > 0.5;
    let mut u_vals = [0.0_f32; 3];
    let mut sum_u = 0.0_f32;
    for k in 0..3 {
        let mut u = raw[k].0[0];
        if !raw[k].1 {
            if wrap && u < 0.5 {
                u += 1.0;
            }
            sum_u += u;
        }
        u_vals[k] = u;
    }
    let avg_u = if non_pole_count > 0 {
        sum_u / non_pole_count as f32
    } else {
        0.5
    };
    let mut out = [[0.0_f32; 2]; 3];
    for k in 0..3 {
        out[k] = [
            if raw[k].1 { avg_u } else { u_vals[k] },
            raw[k].0[1],
        ];
    }
    out
}

fn compute_triangle_uvs(
    pts: [Vec3; 3],
    nrms: [Vec3; 3],
    bmin: Vec3,
    bmax: Vec3,
    raw_ext: Vec3,
    inv_scale: f32,
    uv_projection: UvProjection3D,
    decal_layout: DecalLayout,
) -> [[f32; 2]; 3] {
    let geo_n = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize_or_zero();
    let face_n = if geo_n.length_squared() > 1e-6 {
        geo_n
    } else {
        let avg = (nrms[0] + nrms[1] + nrms[2]).normalize_or_zero();
        if avg.length_squared() > 1e-6 { avg } else { Vec3::Y }
    };

    if let Some(uvs) = decal_layout.triangle_uvs(pts, bmin, raw_ext, face_n) {
        return uvs;
    }

    match uv_projection {
        UvProjection3D::FrontPlanar => [
            [
                ((pts[0].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                (1.0 - (pts[0].y - bmin.y) / raw_ext.y).clamp(0.0, 1.0),
            ],
            [
                ((pts[1].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                (1.0 - (pts[1].y - bmin.y) / raw_ext.y).clamp(0.0, 1.0),
            ],
            [
                ((pts[2].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                (1.0 - (pts[2].y - bmin.y) / raw_ext.y).clamp(0.0, 1.0),
            ],
        ],
        UvProjection3D::TopPlanar => [
            [
                ((pts[0].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                ((pts[0].z - bmin.z) / raw_ext.z).clamp(0.0, 1.0),
            ],
            [
                ((pts[1].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                ((pts[1].z - bmin.z) / raw_ext.z).clamp(0.0, 1.0),
            ],
            [
                ((pts[2].x - bmin.x) / raw_ext.x).clamp(0.0, 1.0),
                ((pts[2].z - bmin.z) / raw_ext.z).clamp(0.0, 1.0),
            ],
        ],
        UvProjection3D::Triplanar => {
            let nr = face_n.abs();
            let axis = if nr.y >= nr.x && nr.y >= nr.z {
                1
            } else if nr.x >= nr.z {
                0
            } else {
                2
            };
            let mut out = [[0.0_f32; 2]; 3];
            for k in 0..3 {
                let p = (pts[k] - bmin) * inv_scale;
                out[k] = match axis {
                    1 => [p.x, p.z],
                    0 => [p.z, p.y],
                    _ => [p.x, p.y],
                };
            }
            out
        }
        UvProjection3D::Cylindrical => {
            let cx = (bmin.x + bmax.x) * 0.5;
            let cz = (bmin.z + bmax.z) * 0.5;
            let mut raw = [([0.0_f32; 2], false); 3];
            for k in 0..3 {
                let dx = pts[k].x - cx;
                let dz = pts[k].z - cz;
                let is_pole = dx * dx + dz * dz < 1e-10;
                let u = (dx.atan2(dz) + PI) / TAU;
                let v = (1.0 - (pts[k].y - bmin.y) / raw_ext.y).clamp(0.0, 1.0);
                raw[k] = ([u, v], is_pole);
            }
            unwrap_azimuth_tri_uvs(raw)
        }
        UvProjection3D::Spherical => {
            let center = (bmin + bmax) * 0.5;
            let half_ext = (raw_ext * 0.5).max(Vec3::splat(1e-4));
            let mut raw = [([0.0_f32; 2], false); 3];
            for k in 0..3 {
                let d = ((pts[k] - center) / half_ext).normalize_or_zero();
                let is_pole = d.x * d.x + d.z * d.z < 1e-8;
                let u = (d.x.atan2(d.z) + PI) / TAU;
                let v = (d.y.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 1.0);
                raw[k] = ([u, v], is_pole);
            }
            unwrap_azimuth_tri_uvs(raw)
        }
    }
}

pub fn finalize_part_mesh(
    raw: &RawMesh3D,
    name: String,
    parent: Option<String>,
    pivot: [f32; 3],
    position: [f32; 3],
    rotation_deg: [f32; 3],
    scale: [f32; 3],
    material_name: String,
    uv_projection: UvProjection3D,
    bake_ao: bool,
) -> ProcessedPartMesh {
    finalize_part_mesh_ex(
        raw,
        name,
        parent,
        pivot,
        position,
        rotation_deg,
        scale,
        material_name,
        uv_projection,
        None,
        None,
        bake_ao,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn finalize_part_mesh_ex(
    raw: &RawMesh3D,
    name: String,
    parent: Option<String>,
    pivot: [f32; 3],
    position: [f32; 3],
    rotation_deg: [f32; 3],
    scale: [f32; 3],
    material_name: String,
    uv_projection: UvProjection3D,
    decal_projection: Option<DecalProjection3D>,
    skin_bind: Option<SkinBindSpec>,
    bake_ao: bool,
) -> ProcessedPartMesh {
    finalize_part_mesh_with_decals(
        raw,
        name,
        parent,
        pivot,
        position,
        rotation_deg,
        scale,
        material_name,
        uv_projection,
        DecalLayout::new(decal_projection),
        skin_bind,
        bake_ao,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_part_mesh_with_decals(
    raw: &RawMesh3D,
    name: String,
    parent: Option<String>,
    pivot: [f32; 3],
    position: [f32; 3],
    rotation_deg: [f32; 3],
    scale: [f32; 3],
    material_name: String,
    uv_projection: UvProjection3D,
    decal_layout: DecalLayout,
    skin_bind: Option<SkinBindSpec>,
    bake_ao: bool,
) -> ProcessedPartMesh {
    finalize_part_mesh_full(
        raw,
        name,
        parent,
        pivot,
        position,
        rotation_deg,
        scale,
        material_name,
        uv_projection,
        decal_layout,
        skin_bind,
        bake_ao,
        None,
        None,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn finalize_part_mesh_full(
    raw: &RawMesh3D,
    name: String,
    parent: Option<String>,
    pivot: [f32; 3],
    position: [f32; 3],
    rotation_deg: [f32; 3],
    scale: [f32; 3],
    material_name: String,
    uv_projection: UvProjection3D,
    decal_layout: DecalLayout,
    skin_bind: Option<SkinBindSpec>,
    bake_ao: bool,
    vertex_colors: Option<&[[f32; 4]]>,
    exact_skin_weights: Option<&[VertexSkinWeights]>,
    extra_raw: &[(&str, &RawMesh3D, Option<&[[f32; 4]]>, DecalLayout)],
) -> ProcessedPartMesh {
    let (vertices, indices, split_weights) = finalize_primitive_vertices(
        raw,
        pivot,
        uv_projection,
        decal_layout,
        bake_ao,
        vertex_colors,
        exact_skin_weights,
    );
    let mut extra_primitives = Vec::with_capacity(extra_raw.len());
    for (mat_name, eraw, ecols, edecals) in extra_raw {
        let (everts, eidx, _) = finalize_primitive_vertices(
            eraw,
            pivot,
            uv_projection,
            *edecals,
            bake_ao,
            *ecols,
            None,
        );
        if !everts.is_empty() && eidx.len() >= 3 {
            extra_primitives.push(ExtraMeshPrimitive {
                material_name: (*mat_name).to_string(),
                vertices: everts,
                indices: eidx,
            });
        }
    }

    ProcessedPartMesh {
        name,
        parent,
        pivot,
        position: [
            position[0] + pivot[0],
            position[1] + pivot[1],
            position[2] + pivot[2],
        ],
        rotation_deg,
        scale,
        material_name,
        skin_bind,
        vertices,
        indices,
        extra_primitives,
        exact_skin_weights: split_weights,
    }
}

fn finalize_primitive_vertices(
    raw: &RawMesh3D,
    pivot: [f32; 3],
    uv_projection: UvProjection3D,
    decal_layout: DecalLayout,
    bake_ao: bool,
    vertex_colors: Option<&[[f32; 4]]>,
    exact_skin_weights: Option<&[VertexSkinWeights]>,
) -> (Vec<MeshVertexFull>, Vec<u32>, Option<Vec<VertexSkinWeights>>) {
    let n = raw.positions.len();
    let piv = Vec3::from_array(pivot);
    let shifted_pos: Vec<[f32; 3]> = raw
        .positions
        .iter()
        .map(|&p| (Vec3::from_array(p) - piv).to_array())
        .collect();
    let normals = if raw.normals.len() == n {
        raw.normals.clone()
    } else {
        vec![[0.0, 1.0, 0.0]; n]
    };

    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in &shifted_pos {
        let v = Vec3::from_array(p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    if !bmin.x.is_finite() {
        bmin = Vec3::ZERO;
        bmax = Vec3::ZERO;
    }
    let raw_ext = (bmax - bmin).max(Vec3::splat(1e-4));
    let extent = (bmax - bmin).max(Vec3::splat(0.1));
    let inv_scale = 1.0 / extent.max_element();

    let ao = if bake_ao {
        compute_ao_factors(&shifted_pos, &normals, &raw.indices)
    } else {
        vec![1.0; n]
    };

    let use_sw = exact_skin_weights.filter(|sw| sw.len() == n);
    let mut split_cache: HashMap<(usize, i32, i32), u32> = HashMap::with_capacity(n);
    let mut split_pos: Vec<[f32; 3]> = Vec::with_capacity(n);
    let mut split_nrm: Vec<[f32; 3]> = Vec::with_capacity(n);
    let mut split_uv: Vec<[f32; 2]> = Vec::with_capacity(n);
    let mut split_ao: Vec<f32> = Vec::with_capacity(n);
    let mut split_col: Vec<[f32; 4]> = Vec::with_capacity(n);
    let mut split_sw: Vec<VertexSkinWeights> = Vec::with_capacity(if use_sw.is_some() { n } else { 0 });
    let mut split_indices: Vec<u32> = Vec::with_capacity(raw.indices.len());

    for tri in raw.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let pts = [
            Vec3::from_array(shifted_pos[a]),
            Vec3::from_array(shifted_pos[b]),
            Vec3::from_array(shifted_pos[c]),
        ];
        let nrms = [
            Vec3::from_array(normals[a]),
            Vec3::from_array(normals[b]),
            Vec3::from_array(normals[c]),
        ];
        let tri_uvs = compute_triangle_uvs(
            pts,
            nrms,
            bmin,
            bmax,
            raw_ext,
            inv_scale,
            uv_projection,
            decal_layout,
        );
        for (k, &orig_vi) in [a, b, c].iter().enumerate() {
            let uv = tri_uvs[k];
            let qu = (uv[0] * 100_000.0).round() as i32;
            let qv = (uv[1] * 100_000.0).round() as i32;
            let mapped = *split_cache.entry((orig_vi, qu, qv)).or_insert_with(|| {
                let id = split_pos.len() as u32;
                split_pos.push(shifted_pos[orig_vi]);
                split_nrm.push(normals[orig_vi]);
                split_uv.push(uv);
                split_ao.push(ao[orig_vi]);
                let base_c = vertex_colors
                    .and_then(|vc| vc.get(orig_vi))
                    .copied()
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                split_col.push(base_c);
                if let Some(sws) = use_sw {
                    split_sw.push(sws[orig_vi]);
                }
                id
            });
            split_indices.push(mapped);
        }
    }

    let m = split_pos.len();
    let mut tan_acc = vec![Vec3::ZERO; m];
    let mut bit_acc = vec![Vec3::ZERO; m];
    for tri in split_indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= m || b >= m || c >= m {
            continue;
        }
        let p0 = Vec3::from_array(split_pos[a]);
        let p1 = Vec3::from_array(split_pos[b]);
        let p2 = Vec3::from_array(split_pos[c]);
        let uv0 = Vec2::from_array(split_uv[a]);
        let uv1 = Vec2::from_array(split_uv[b]);
        let uv2 = Vec2::from_array(split_uv[c]);
        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let d1 = uv1 - uv0;
        let d2 = uv2 - uv0;
        let det = d1.x * d2.y - d2.x * d1.y;
        if det.abs() > 1e-6 {
            let inv = 1.0 / det;
            let t = (e1 * d2.y - e2 * d1.y) * inv;
            let bt = (e2 * d1.x - e1 * d2.x) * inv;
            for &vi in &[a, b, c] {
                tan_acc[vi] += t;
                bit_acc[vi] += bt;
            }
        }
    }

    let mut vertices = Vec::with_capacity(m);
    for i in 0..m {
        let nrm = Vec3::from_array(split_nrm[i]).normalize_or_zero();
        let t_raw = tan_acc[i];
        let mut t_ortho = t_raw - nrm * nrm.dot(t_raw);
        if t_ortho.length_squared() < 1e-6 {
            let up = if nrm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            t_ortho = up.cross(nrm);
        }
        t_ortho = t_ortho.normalize_or_zero();
        let w = if nrm.cross(t_ortho).dot(bit_acc[i]) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let aov = split_ao[i];
        let bc = split_col[i];
        vertices.push(MeshVertexFull {
            pos: split_pos[i],
            normal: split_nrm[i],
            uv: split_uv[i],
            tangent: [t_ortho.x, t_ortho.y, t_ortho.z, w],
            color: [bc[0] * aov, bc[1] * aov, bc[2] * aov, bc[3]],
        });
    }

    let sw_out = if use_sw.is_some() { Some(split_sw) } else { None };
    (vertices, split_indices, sw_out)
}

fn apply_curvature_to_primitive(
    vertices: &mut [MeshVertexFull],
    indices: &[u32],
    edge_wear: f32,
    cavity_strength: f32,
) {
    if vertices.is_empty() || indices.len() < 3 || (edge_wear <= 1e-4 && cavity_strength <= 1e-4) {
        return;
    }
    let wear = edge_wear.clamp(0.0, 1.0);
    let cav = cavity_strength.clamp(0.0, 1.0);
    let mut pos_map: HashMap<[i32; 3], usize> = HashMap::with_capacity(vertices.len());
    let mut v_to_u = vec![0usize; vertices.len()];
    let mut u_pos: Vec<Vec3> = Vec::new();
    let mut u_nrm: Vec<Vec3> = Vec::new();
    for (i, v) in vertices.iter().enumerate() {
        let qp = [
            (v.pos[0] * 20_000.0).round() as i32,
            (v.pos[1] * 20_000.0).round() as i32,
            (v.pos[2] * 20_000.0).round() as i32,
        ];
        let uid = *pos_map.entry(qp).or_insert_with(|| {
            let id = u_pos.len();
            u_pos.push(Vec3::from_array(v.pos));
            u_nrm.push(Vec3::ZERO);
            id
        });
        u_nrm[uid] += Vec3::from_array(v.normal).normalize_or_zero();
        v_to_u[i] = uid;
    }
    let m = u_pos.len();
    let mut delta_sum = vec![Vec3::ZERO; m];
    let mut delta_cnt = vec![0u32; m];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
            continue;
        }
        let (ua, ub, uc) = (v_to_u[a], v_to_u[b], v_to_u[c]);
        for &(p, q) in &[(ua, ub), (ub, uc), (uc, ua)] {
            if p == q {
                continue;
            }
            let d = (u_pos[q] - u_pos[p]).normalize_or_zero();
            delta_sum[p] += d;
            delta_cnt[p] += 1;
            delta_sum[q] -= d;
            delta_cnt[q] += 1;
        }
    }
    let mut u_factor = vec![1.0_f32; m];
    for uid in 0..m {
        if delta_cnt[uid] == 0 {
            continue;
        }
        let n = u_nrm[uid].normalize_or_zero();
        if n.length_squared() < 0.25 {
            continue;
        }
        let avg_d = delta_sum[uid] / delta_cnt[uid] as f32;
        let signed_curv = n.dot(avg_d) * 2.2;
        let convex = (-signed_curv).clamp(0.0, 1.0);
        let concave = signed_curv.clamp(0.0, 1.0);
        u_factor[uid] = ((1.0 + wear * convex * 0.24) * (1.0 - cav * concave * 0.34)).clamp(0.45, 1.32);
    }
    for (i, v) in vertices.iter_mut().enumerate() {
        let f = u_factor[v_to_u[i]];
        v.color[0] = (v.color[0] * f).clamp(0.0, 1.35);
        v.color[1] = (v.color[1] * f).clamp(0.0, 1.35);
        v.color[2] = (v.color[2] * f).clamp(0.0, 1.35);
    }
}

pub(crate) fn apply_surface_curvature_to_part(
    part: &mut ProcessedPartMesh,
    edge_wear: f32,
    cavity_strength: f32,
) {
    apply_curvature_to_primitive(&mut part.vertices, &part.indices, edge_wear, cavity_strength);
    for ep in &mut part.extra_primitives {
        apply_curvature_to_primitive(&mut ep.vertices, &ep.indices, edge_wear, cavity_strength);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_patterns_tile_periodically_across_uv_boundaries() {
        for pat in [
            SurfacePattern3D::Noise,
            SurfacePattern3D::Wood,
            SurfacePattern3D::Stone,
            SurfacePattern3D::BrushedMetal,
            SurfacePattern3D::Brick,
            SurfacePattern3D::Fabric,
            SurfacePattern3D::Leather,
            SurfacePattern3D::Fur,
            SurfacePattern3D::PanelLines,
            SurfacePattern3D::CarbonFiber,
        ] {
            for &sample in &[0.13_f32, 0.47, 0.81] {
                let u0 = pattern_mask(pat, 0.0, sample, 4.0);
                let u1 = pattern_mask(pat, 0.9999, sample, 4.0);
                assert!(
                    (u0 - u1).abs() < 0.08,
                    "pattern {pat:?} seam across U at v={sample}: {u0} vs {u1}"
                );
                let v0 = pattern_mask(pat, sample, 0.0, 4.0);
                let v1 = pattern_mask(pat, sample, 0.9999, 4.0);
                assert!(
                    (v0 - v1).abs() < 0.08,
                    "pattern {pat:?} seam across V at u={sample}: {v0} vs {v1}"
                );
            }
        }
    }
}
