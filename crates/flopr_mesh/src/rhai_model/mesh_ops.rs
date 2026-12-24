//! Procedural mesh primitives, splines, raycast surface projection, and outline builders for `.model3d.rhai`.

use crate::builders::{polygon_signed_area, triangulate_ear_clip};
use crate::hard_surface::{build_bevel_box_poly, build_bevel_cylinder_poly};
use crate::subd::poly_to_raw;
use crate::surface_nets::{RawMesh3D, signed_volume};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Default)]
pub struct ScriptMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Option<Vec<[f32; 2]>>,
    pub indices: Vec<u32>,
}

impl ScriptMesh {
    pub fn from_raw(raw: RawMesh3D) -> Self {
        let mut out = Self {
            positions: raw.positions,
            normals: raw.normals,
            uvs: None,
            indices: raw.indices,
        };
        if out.normals.len() != out.positions.len() {
            out.recompute_normals();
        }
        out
    }

    pub fn to_raw(&self) -> RawMesh3D {
        RawMesh3D {
            positions: self.positions.clone(),
            normals: self.normals.clone(),
            indices: self.indices.clone(),
        }
    }

    pub fn recompute_normals(&mut self) {
        let n = self.positions.len();
        let mut acc = vec![Vec3::ZERO; n];
        for tri in self.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a >= n || b >= n || c >= n {
                continue;
            }
            let p0 = Vec3::from_array(self.positions[a]);
            let p1 = Vec3::from_array(self.positions[b]);
            let p2 = Vec3::from_array(self.positions[c]);
            let fnrm = (p1 - p0).cross(p2 - p0);
            acc[a] += fnrm;
            acc[b] += fnrm;
            acc[c] += fnrm;
        }
        self.normals = acc
            .into_iter()
            .map(|v| {
                let u = v.normalize_or_zero();
                if u.length_squared() > 1e-8 {
                    u.to_array()
                } else {
                    [0.0, 1.0, 0.0]
                }
            })
            .collect();
    }

    pub fn flat_normals(&mut self) {
        let n = self.positions.len();
        let mut new_pos = Vec::with_capacity(self.indices.len());
        let mut new_nrm = Vec::with_capacity(self.indices.len());
        let mut new_uv = self.uvs.as_ref().map(|_| Vec::with_capacity(self.indices.len()));
        let mut new_idx = Vec::with_capacity(self.indices.len());

        for tri in self.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a >= n || b >= n || c >= n {
                continue;
            }
            let p0 = Vec3::from_array(self.positions[a]);
            let p1 = Vec3::from_array(self.positions[b]);
            let p2 = Vec3::from_array(self.positions[c]);
            let fnrm = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            let n_arr = if fnrm.length_squared() > 1e-8 {
                fnrm.to_array()
            } else {
                [0.0, 1.0, 0.0]
            };
            let base = new_pos.len() as u32;
            for &vi in &[a, b, c] {
                new_pos.push(self.positions[vi]);
                new_nrm.push(n_arr);
                if let (Some(src_uv), Some(dst_uv)) = (self.uvs.as_ref(), new_uv.as_mut()) {
                    dst_uv.push(src_uv.get(vi).copied().unwrap_or([0.0, 0.0]));
                }
            }
            new_idx.extend_from_slice(&[base, base + 1, base + 2]);
        }
        self.positions = new_pos;
        self.normals = new_nrm;
        self.uvs = new_uv;
        self.indices = new_idx;
    }

    pub fn flip_winding(&mut self) {
        for tri in self.indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
        self.recompute_normals();
    }

    pub fn translate(&mut self, delta: Vec3) {
        for p in &mut self.positions {
            p[0] += delta.x;
            p[1] += delta.y;
            p[2] += delta.z;
        }
    }

    pub fn scale(&mut self, s: Vec3) {
        let mat = Mat4::from_scale(s);
        self.transform_mat4(mat);
    }

    pub fn rotate_deg(&mut self, deg: Vec3) {
        let q = Quat::from_euler(
            EulerRot::YXZ,
            deg.y.to_radians(),
            deg.x.to_radians(),
            deg.z.to_radians(),
        );
        self.transform_mat4(Mat4::from_quat(q));
    }

    pub fn mirror_x(&mut self) {
        for p in &mut self.positions {
            p[0] = -p[0];
        }
        for n in &mut self.normals {
            n[0] = -n[0];
        }
        for tri in self.indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }

    pub fn join(&mut self, other: &ScriptMesh) {
        if other.positions.is_empty() || other.indices.is_empty() {
            return;
        }
        let base = self.positions.len() as u32;
        let had_uv = self.uvs.is_some();
        let other_uv = other.uvs.is_some();
        if had_uv && !other_uv {
            if let Some(ref mut uvs) = self.uvs {
                uvs.resize(self.positions.len() + other.positions.len(), [0.0, 0.0]);
            }
        } else if !had_uv && other_uv {
            let mut uvs = vec![[0.0, 0.0]; self.positions.len()];
            if let Some(ref ou) = other.uvs {
                uvs.extend_from_slice(ou);
            }
            self.uvs = Some(uvs);
        } else if let (Some(dst), Some(src)) = (self.uvs.as_mut(), other.uvs.as_ref()) {
            dst.extend_from_slice(src);
        }
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices.extend(other.indices.iter().map(|&i| base + i));
    }

    pub fn join_all(meshes: &[ScriptMesh]) -> Self {
        let mut total_verts = 0usize;
        let mut total_inds = 0usize;
        let mut any_uv = false;
        for m in meshes {
            if m.positions.is_empty() || m.indices.is_empty() {
                continue;
            }
            total_verts += m.positions.len();
            total_inds += m.indices.len();
            any_uv |= m.uvs.is_some();
        }
        let mut positions = Vec::with_capacity(total_verts);
        let mut normals = Vec::with_capacity(total_verts);
        let mut uvs = any_uv.then(|| Vec::with_capacity(total_verts));
        let mut indices = Vec::with_capacity(total_inds);

        for m in meshes {
            if m.positions.is_empty() || m.indices.is_empty() {
                continue;
            }
            let base = positions.len() as u32;
            positions.extend_from_slice(&m.positions);
            normals.extend_from_slice(&m.normals);
            if let Some(ref mut dst_uv) = uvs {
                if let Some(ref src_uv) = m.uvs {
                    dst_uv.extend_from_slice(src_uv);
                } else {
                    dst_uv.resize(positions.len(), [0.0, 0.0]);
                }
            }
            indices.extend(m.indices.iter().map(|&i| base + i));
        }

        Self {
            positions,
            normals,
            uvs,
            indices,
        }
    }

    fn transform_mat4(&mut self, mat: Mat4) {
        let nrm_mat = mat.inverse().transpose();
        let flip = mat.determinant() < 0.0;
        for p in &mut self.positions {
            *p = mat.transform_point3(Vec3::from_array(*p)).to_array();
        }
        for n in &mut self.normals {
            let v = nrm_mat
                .transform_vector3(Vec3::from_array(*n))
                .normalize_or_zero();
            *n = if v.length_squared() > 1e-8 {
                v.to_array()
            } else {
                [0.0, 1.0, 0.0]
            };
        }
        if flip {
            for tri in self.indices.chunks_exact_mut(3) {
                tri.swap(1, 2);
            }
        }
    }
}

pub fn catmull_rom_chain(pts: &[Vec3], steps_per_seg: u32) -> Vec<Vec3> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let steps = steps_per_seg.clamp(1, 32) as usize;
    let mut ext = Vec::with_capacity(pts.len() + 2);
    ext.push(pts[0] + (pts[0] - pts[1]));
    ext.extend_from_slice(pts);
    let last = pts.len() - 1;
    ext.push(pts[last] + (pts[last] - pts[last - 1]));

    let mut samples = Vec::with_capacity((pts.len() - 1) * steps + 1);
    for i in 1..(ext.len() - 2) {
        let (p0, p1, p2, p3) = (ext[i - 1], ext[i], ext[i + 1], ext[i + 2]);
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            samples.push(
                0.5 * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    samples.push(pts[last]);
    samples
}

pub fn eval_cubic_bezier(p0: Vec3, hr0: Vec3, hl1: Vec3, p1: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    (u * u * u) * p0
        + 3.0 * (u * u) * t * hr0
        + 3.0 * u * (t * t) * hl1
        + (t * t * t) * p1
}

pub fn sample_superellipse(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    power: f32,
    segs: u32,
    tilt_deg: f32,
) -> Vec<[f32; 2]> {
    let n = segs.clamp(6, 128) as usize;
    let p = power.clamp(0.4, 12.0);
    let (st, ct) = tilt_deg.to_radians().sin_cos();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = (i as f32 / n as f32) * TAU;
        let (sa, ca) = a.sin_cos();
        let denom = (ca.abs().powf(p) + sa.abs().powf(p)).powf(1.0 / p).max(1e-5);
        let ux = (ca / denom) * rx;
        let uy = (sa / denom) * ry;
        out.push([cx + ux * ct - uy * st, cy + ux * st + uy * ct]);
    }
    out
}

pub fn loft_rings(
    rings: &[Vec<Vec3>],
    cap_bottom: bool,
    cap_top: bool,
) -> Result<ScriptMesh, String> {
    if rings.len() < 2 {
        return Err(String::from("loft requires at least 2 rings"));
    }
    let segs = rings[0].len();
    if segs < 3 {
        return Err(String::from("loft rings require at least 3 points"));
    }
    for (idx, r) in rings.iter().enumerate() {
        if r.len() != segs {
            return Err(format!(
                "loft ring {} has {} points, expected {}",
                idx,
                r.len(),
                segs
            ));
        }
    }

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(rings.len() * segs + 2);
    for r in rings {
        for &p in r {
            positions.push(p.to_array());
        }
    }
    let mut indices = Vec::with_capacity((rings.len() - 1) * segs * 6 + segs * 6);
    for r in 0..(rings.len() - 1) {
        let r0 = (r * segs) as u32;
        let r1 = ((r + 1) * segs) as u32;
        for i in 0..segs {
            let inext = ((i + 1) % segs) as u32;
            let a = r0 + i as u32;
            let b = r0 + inext;
            let c = r1 + inext;
            let d = r1 + i as u32;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    if cap_bottom {
        let center = rings[0].iter().copied().sum::<Vec3>() / segs as f32;
        let vc = positions.len() as u32;
        positions.push(center.to_array());
        for i in 0..segs {
            let inext = ((i + 1) % segs) as u32;
            indices.extend_from_slice(&[vc, inext, i as u32]);
        }
    }
    if cap_top {
        let last_off = ((rings.len() - 1) * segs) as u32;
        let center = rings[rings.len() - 1].iter().copied().sum::<Vec3>() / segs as f32;
        let vc = positions.len() as u32;
        positions.push(center.to_array());
        for i in 0..segs {
            let inext = ((i + 1) % segs) as u32;
            indices.extend_from_slice(&[vc, last_off + i as u32, last_off + inext]);
        }
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();

    if cap_bottom && cap_top {
        if signed_volume(&mesh.to_raw()) < 0.0 {
            mesh.flip_winding();
        }
    } else if !mesh.positions.is_empty() {
        let center = mesh
            .positions
            .iter()
            .fold(Vec3::ZERO, |acc, &p| acc + Vec3::from_array(p))
            / mesh.positions.len() as f32;
        let mut radial_dot = 0.0_f32;
        for tri in mesh.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(mesh.positions[tri[0] as usize]);
            let p1 = Vec3::from_array(mesh.positions[tri[1] as usize]);
            let p2 = Vec3::from_array(mesh.positions[tri[2] as usize]);
            let fc = (p0 + p1 + p2) / 3.0;
            let fnrm = (p1 - p0).cross(p2 - p0);
            radial_dot += fnrm.dot(fc - center);
        }
        if radial_dot < 0.0 {
            mesh.flip_winding();
        }
    }
    Ok(mesh)
}

pub fn shell_grid(outer: &[Vec<Vec3>], inner: &[Vec<Vec3>]) -> Result<ScriptMesh, String> {
    let nv = outer.len();
    if nv < 2 || inner.len() != nv {
        return Err(String::from("shell requires outer and inner grids of equal row count >= 2"));
    }
    let nu = outer[0].len();
    if nu < 2 {
        return Err(String::from("shell grid requires at least 2 columns"));
    }
    for r in 0..nv {
        if outer[r].len() != nu || inner[r].len() != nu {
            return Err(String::from("shell grid rows must have equal column counts"));
        }
    }

    let total = nv * nu;
    let mut positions = Vec::with_capacity(total * 2);
    for row in outer {
        for &p in row {
            positions.push(p.to_array());
        }
    }
    for row in inner {
        for &p in row {
            positions.push(p.to_array());
        }
    }

    let o_idx = |iv: usize, iu: usize| -> u32 { (iv * nu + iu) as u32 };
    let i_idx = |iv: usize, iu: usize| -> u32 { (total + iv * nu + iu) as u32 };

    let mut indices = Vec::with_capacity((nv - 1) * (nu - 1) * 12 + (nv + nu) * 12);
    for iv in 0..(nv - 1) {
        for iu in 0..(nu - 1) {
            let (oa, ob, oc, od) = (
                o_idx(iv, iu),
                o_idx(iv, iu + 1),
                o_idx(iv + 1, iu + 1),
                o_idx(iv + 1, iu),
            );
            indices.extend_from_slice(&[oa, ob, oc, oa, oc, od]);
            let (ia, ib, ic, id) = (
                i_idx(iv, iu),
                i_idx(iv + 1, iu),
                i_idx(iv + 1, iu + 1),
                i_idx(iv, iu + 1),
            );
            indices.extend_from_slice(&[ia, ib, ic, ia, ic, id]);
        }
    }
    for iu in 0..(nu - 1) {
        let (a, b, c, d) = (o_idx(0, iu), i_idx(0, iu), i_idx(0, iu + 1), o_idx(0, iu + 1));
        indices.extend_from_slice(&[a, b, c, a, c, d]);
        let (e, f, g, h) = (
            o_idx(nv - 1, iu),
            o_idx(nv - 1, iu + 1),
            i_idx(nv - 1, iu + 1),
            i_idx(nv - 1, iu),
        );
        indices.extend_from_slice(&[e, f, g, e, g, h]);
    }
    for iv in 0..(nv - 1) {
        let (a, b, c, d) = (o_idx(iv, 0), o_idx(iv + 1, 0), i_idx(iv + 1, 0), i_idx(iv, 0));
        indices.extend_from_slice(&[a, b, c, a, c, d]);
        let (e, f, g, h) = (
            o_idx(iv, nu - 1),
            i_idx(iv, nu - 1),
            i_idx(iv + 1, nu - 1),
            o_idx(iv + 1, nu - 1),
        );
        indices.extend_from_slice(&[e, f, g, e, g, h]);
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    if signed_volume(&mesh.to_raw()) < 0.0 {
        mesh.flip_winding();
    }
    Ok(mesh)
}

fn sample_piecewise(vals: &[f32], t: f32, fallback: f32) -> f32 {
    if vals.is_empty() {
        return fallback;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = t.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let i0 = (pos.floor() as usize).min(vals.len() - 2);
    let frac = pos - i0 as f32;
    vals[i0] * (1.0 - frac) + vals[i0 + 1] * frac
}

pub fn spline_ribbon(
    spine: &[Vec3],
    widths: &[f32],
    thicknesses: &[f32],
    outward_hint: Vec3,
    tip_notches: &[f32],
    n_u: usize,
) -> Result<ScriptMesh, String> {
    if spine.len() < 2 {
        return Err(String::from("ribbon requires at least 2 spine points"));
    }
    let nu = n_u.clamp(3, 16);
    let nv = spine.len();
    let mut outer_grid = Vec::with_capacity(nv);
    let mut inner_grid = Vec::with_capacity(nv);
    let mut prev_out = if outward_hint.length_squared() > 1e-6 {
        outward_hint.normalize()
    } else {
        Vec3::Z
    };

    for (iv, &pt) in spine.iter().enumerate() {
        let tv = iv as f32 / (nv - 1) as f32;
        let tang = if iv + 1 < nv {
            (spine[iv + 1] - pt).normalize_or_zero()
        } else {
            (pt - spine[iv - 1]).normalize_or_zero()
        };
        let tang = if tang.length_squared() > 1e-6 {
            tang
        } else {
            Vec3::NEG_Y
        };
        let mut out_dir = prev_out - tang * prev_out.dot(tang);
        if out_dir.length_squared() < 1e-6 {
            let alt = if tang.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            out_dir = alt - tang * alt.dot(tang);
        }
        out_dir = out_dir.normalize();
        prev_out = out_dir;
        let side_dir = tang.cross(out_dir).normalize_or_zero();

        let w = sample_piecewise(widths, tv, 0.05);
        let t_thick = sample_piecewise(thicknesses, tv, 0.015);
        let mut row_out = Vec::with_capacity(nu);
        let mut row_in = Vec::with_capacity(nu);
        for iu in 0..nu {
            let u_frac = iu as f32 / (nu - 1) as f32;
            let su = u_frac * 2.0 - 1.0;
            let camber = (1.0 - su * su) * 0.008 * (1.0 - 0.5 * tv);
            let edge_taper = (1.0 - 0.72 * su * su).max(0.28);
            let mut ext = Vec3::ZERO;
            if !tip_notches.is_empty() && tv > 0.70 {
                let blend = (tv - 0.70) / 0.30;
                ext = tang * (sample_piecewise(tip_notches, u_frac, 0.0) * blend);
            }
            let base_p = pt + side_dir * (su * 0.5 * w) + out_dir * camber + ext;
            let half_t = 0.5 * t_thick * edge_taper;
            row_out.push(base_p + out_dir * half_t);
            row_in.push(base_p - out_dir * half_t);
        }
        outer_grid.push(row_out);
        inner_grid.push(row_in);
    }

    shell_grid(&outer_grid, &inner_grid)
}

pub fn subdiv_cube(cuts: u32) -> ScriptMesh {
    let n = cuts.clamp(1, 16) as usize;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut pos_map: HashMap<[i32; 3], u32> = HashMap::new();
    let mut indices = Vec::with_capacity(6 * n * n * 6);

    let mut get_vert = |p: Vec3| -> u32 {
        let q = [
            (p.x * 10_000.0).round() as i32,
            (p.y * 10_000.0).round() as i32,
            (p.z * 10_000.0).round() as i32,
        ];
        *pos_map.entry(q).or_insert_with(|| {
            let idx = positions.len() as u32;
            let s = p.normalize();
            positions.push(s.to_array());
            idx
        })
    };

    let faces = [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];

    for (nrm, u_axis, v_axis) in faces {
        let mut grid = vec![vec![0u32; n + 1]; n + 1];
        for iy in 0..=n {
            let fv = (iy as f32 / n as f32) * 2.0 - 1.0;
            for ix in 0..=n {
                let fu = (ix as f32 / n as f32) * 2.0 - 1.0;
                grid[iy][ix] = get_vert(nrm + u_axis * fu + v_axis * fv);
            }
        }
        for iy in 0..n {
            for ix in 0..n {
                let (a, b, c, d) = (grid[iy][ix], grid[iy][ix + 1], grid[iy + 1][ix + 1], grid[iy + 1][ix]);
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    mesh
}

pub fn bevel_box(size: Vec3, bevel: f32, segments: u32) -> ScriptMesh {
    let poly = build_bevel_box_poly(size.to_array(), bevel, segments, [1.0, 1.0], 180.0);
    ScriptMesh::from_raw(poly_to_raw(&poly, 180.0))
}

pub fn bevel_cylinder(
    r_bot: f32,
    r_top: f32,
    inner_r: f32,
    height: f32,
    bevel: f32,
    bevel_segs: u32,
    sides: u32,
) -> ScriptMesh {
    let poly = build_bevel_cylinder_poly(
        r_bot,
        r_top,
        height,
        inner_r,
        bevel,
        bevel_segs,
        sides,
        360.0,
        45.0,
    );
    ScriptMesh::from_raw(poly_to_raw(&poly, 45.0))
}

pub fn cylinder(r_bot: f32, r_top: f32, height: f32, segs: u32) -> Result<ScriptMesh, String> {
    let n = segs.clamp(3, 64) as usize;
    let hy = height.abs().max(1e-4) * 0.5;
    let mut ring_bot = Vec::with_capacity(n);
    let mut ring_top = Vec::with_capacity(n);
    for i in 0..n {
        let a = (i as f32 / n as f32) * TAU;
        let (sa, ca) = a.sin_cos();
        ring_bot.push(Vec3::new(r_bot.max(1e-4) * ca, -hy, r_bot.max(1e-4) * sa));
        ring_top.push(Vec3::new(r_top.max(1e-4) * ca, hy, r_top.max(1e-4) * sa));
    }
    loft_rings(&[ring_bot, ring_top], true, true)
}

pub fn uv_sphere(radius: f32, segs: u32, rings: u32) -> ScriptMesh {
    let s = segs.clamp(6, 64) as usize;
    let r = rings.clamp(3, 32) as usize;
    let rad = radius.abs().max(1e-4);
    let mut positions = Vec::with_capacity((r - 1) * s + 2);
    positions.push([0.0, -rad, 0.0]);
    for ir in 1..r {
        let phi = (ir as f32 / r as f32) * PI - PI * 0.5;
        let (sp, cp) = phi.sin_cos();
        for is in 0..s {
            let th = (is as f32 / s as f32) * TAU;
            let (sth, cth) = th.sin_cos();
            positions.push([rad * cp * cth, rad * sp, rad * cp * sth]);
        }
    }
    positions.push([0.0, rad, 0.0]);
    let top_pole = (positions.len() - 1) as u32;
    let mut indices = Vec::new();
    for is in 0..s {
        let inext = ((is + 1) % s) as u32;
        indices.extend_from_slice(&[0, 1 + is as u32, 1 + inext]);
    }
    for ir in 0..(r - 2) {
        let r0 = 1 + (ir * s) as u32;
        let r1 = 1 + ((ir + 1) * s) as u32;
        for is in 0..s {
            let inext = ((is + 1) % s) as u32;
            let (a, b, c, d) = (r0 + is as u32, r0 + inext, r1 + inext, r1 + is as u32);
            indices.extend_from_slice(&[a, d, c, a, c, b]);
        }
    }
    let last_ring = 1 + ((r - 2) * s) as u32;
    for is in 0..s {
        let inext = ((is + 1) % s) as u32;
        indices.extend_from_slice(&[last_ring + is as u32, top_pole, last_ring + inext]);
    }
    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    mesh
}

pub fn extrude_2d(pts_xy: &[[f32; 2]], depth: f32) -> Result<ScriptMesh, String> {
    let mut clean: Vec<Vec2> = Vec::with_capacity(pts_xy.len());
    for &p in pts_xy {
        let v = Vec2::from_array(p);
        if clean.last().is_none_or(|prev| prev.distance_squared(v) > 1e-10) {
            clean.push(v);
        }
    }
    if clean.len() >= 3 && clean.first().unwrap().distance_squared(*clean.last().unwrap()) <= 1e-10 {
        clean.pop();
    }
    if clean.len() < 3 {
        return Err(String::from("extrude_2d requires at least 3 distinct points"));
    }
    if polygon_signed_area(&clean) < 0.0 {
        clean.reverse();
    }
    let cap_tris = triangulate_ear_clip(&clean);
    if cap_tris.is_empty() {
        return Err(String::from("extrude_2d triangulation failed"));
    }

    let hz = depth.abs().max(1e-4) * 0.5;
    let n = clean.len();
    let mut positions = Vec::with_capacity(n * 2);
    for &p in &clean {
        positions.push([p.x, p.y, hz]);
    }
    for &p in &clean {
        positions.push([p.x, p.y, -hz]);
    }

    let mut indices = Vec::with_capacity(cap_tris.len() * 6 + n * 6);
    for &[a, b, c] in &cap_tris {
        indices.extend_from_slice(&[a as u32, b as u32, c as u32]);
    }
    let back_off = n as u32;
    for &[a, b, c] in &cap_tris {
        indices.extend_from_slice(&[
            back_off + a as u32,
            back_off + c as u32,
            back_off + b as u32,
        ]);
    }
    for i in 0..n {
        let inext = (i + 1) % n;
        let (fa, fb, ba, bb) = (
            i as u32,
            inext as u32,
            back_off + i as u32,
            back_off + inext as u32,
        );
        indices.extend_from_slice(&[fa, ba, bb, fa, bb, fb]);
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    Ok(mesh)
}

pub fn mesh_from_verts_faces(
    verts: &[[f32; 3]],
    faces: &[Vec<u32>],
    uvs: Option<Vec<[f32; 2]>>,
) -> Result<ScriptMesh, String> {
    if verts.is_empty() || faces.is_empty() {
        return Err(String::from("mesh_vf requires non-empty vertices and faces"));
    }
    if let Some(ref u) = uvs
        && u.len() != verts.len()
    {
        return Err(format!(
            "mesh_vfu uv count ({}) must match vertex count ({})",
            u.len(),
            verts.len()
        ));
    }
    let nv = verts.len() as u32;
    let mut indices = Vec::with_capacity(faces.len() * 6);
    for f in faces {
        if f.len() < 3 {
            continue;
        }
        for k in 1..(f.len() - 1) {
            let (a, b, c) = (f[0], f[k], f[k + 1]);
            if a < nv && b < nv && c < nv {
                indices.extend_from_slice(&[a, b, c]);
            }
        }
    }
    if indices.len() < 3 {
        return Err(String::from("mesh_vf produced no valid triangles"));
    }
    let mut mesh = ScriptMesh {
        positions: verts.to_vec(),
        normals: Vec::new(),
        uvs,
        indices,
    };
    mesh.recompute_normals();
    Ok(mesh)
}

fn ray_triangle(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<(f32, Vec3)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(pvec) * inv_det;
    if !(-1e-4..=1.0 + 1e-4).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < -1e-4 || u + v > 1.0 + 1e-4 {
        return None;
    }
    let t = e2.dot(qvec) * inv_det;
    if t <= 0.0 {
        return None;
    }
    let mut n = e1.cross(e2).normalize_or_zero();
    if n.dot(dir) > 0.0 {
        n = -n;
    }
    Some((t, n))
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

pub fn raycast_mesh(target: &ScriptMesh, origin: Vec3, dir: Vec3) -> Option<(Vec3, Vec3)> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-8 || target.positions.is_empty() {
        return None;
    }
    let n = target.positions.len();
    let mut best_t = f32::INFINITY;
    let mut best_n = -d;
    for tri in target.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let v0 = Vec3::from_array(target.positions[a]);
        let v1 = Vec3::from_array(target.positions[b]);
        let v2 = Vec3::from_array(target.positions[c]);
        if let Some((t, tn)) = ray_triangle(origin, d, v0, v1, v2)
            && t < best_t
        {
            best_t = t;
            best_n = tn;
        }
    }
    if best_t.is_finite() {
        Some((origin + d * best_t, best_n))
    } else {
        None
    }
}

fn target_bounds_and_plane(target: &ScriptMesh, ray_dir: Vec3) -> (Vec3, Vec3, Vec3, Vec3, f32) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in &target.positions {
        let v = Vec3::from_array(p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    let fwd = ray_dir.normalize_or_zero();
    let fwd = if fwd.length_squared() > 1e-8 { fwd } else { Vec3::NEG_Z };
    let out_face = -fwd;
    let up_ref = if out_face.y.abs() < 0.99 { Vec3::Y } else { Vec3::Z };
    let right = up_ref.cross(out_face).normalize();
    let up = out_face.cross(right).normalize();
    let diag = if bmin.x.is_finite() { (bmax - bmin).length() } else { 1.0 };
    let plane_s = if bmin.x.is_finite() {
        ((bmin + bmax) * 0.5).dot(out_face) + diag + 0.5
    } else {
        1.0
    };
    (fwd, out_face, right, up, plane_s)
}

fn project_2d_pt(
    target: &ScriptMesh,
    pt2: [f32; 2],
    fwd: Vec3,
    out_face: Vec3,
    right: Vec3,
    up: Vec3,
    plane_s: f32,
    offset: f32,
) -> Vec3 {
    let lateral = right * pt2[0] + up * pt2[1];
    let origin = lateral + out_face * (plane_s - lateral.dot(out_face));
    if let Some((hit, nrm)) = raycast_mesh(target, origin, fwd) {
        return hit + nrm * offset;
    }
    let probe = lateral + out_face * (plane_s * 0.1);
    let n = target.positions.len();
    let mut best_d2 = f32::INFINITY;
    let mut best_p = lateral;
    let mut best_n = out_face;
    for tri in target.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let va = Vec3::from_array(target.positions[a]);
        let vb = Vec3::from_array(target.positions[b]);
        let vc = Vec3::from_array(target.positions[c]);
        let cp = closest_point_on_triangle(probe, va, vb, vc);
        let d2 = cp.distance_squared(probe);
        if d2 < best_d2 {
            best_d2 = d2;
            best_p = cp;
            let mut fnrm = (vb - va).cross(vc - va).normalize_or_zero();
            if fnrm.dot(out_face) < 0.0 {
                fnrm = -fnrm;
            }
            best_n = if fnrm.length_squared() > 1e-8 { fnrm } else { out_face };
        }
    }
    best_p + best_n * offset
}

pub fn project_polygon(
    target: &ScriptMesh,
    pts_2d: &[[f32; 2]],
    ray_dir: Vec3,
    offset: f32,
    rings: u32,
) -> Result<ScriptMesh, String> {
    if pts_2d.len() < 3 {
        return Err(String::from("project_poly requires at least 3 points"));
    }
    if target.positions.is_empty() {
        return Err(String::from("project_poly target mesh is empty"));
    }
    let mut loop_pts: Vec<Vec2> = pts_2d.iter().map(|&p| Vec2::from_array(p)).collect();
    if polygon_signed_area(&loop_pts) < 0.0 {
        loop_pts.reverse();
    }

    let (fwd, out_face, right, up, plane_s) = target_bounds_and_plane(target, ray_dir);
    let r_cnt = rings.clamp(1, 6) as usize;
    let n = loop_pts.len();
    let mut positions = Vec::new();
    let mut indices = Vec::new();

    if r_cnt == 1 {
        let tris = triangulate_ear_clip(&loop_pts);
        if tris.is_empty() {
            return Err(String::from("project_poly triangulation failed"));
        }
        for p in &loop_pts {
            positions.push(
                project_2d_pt(target, [p.x, p.y], fwd, out_face, right, up, plane_s, offset)
                    .to_array(),
            );
        }
        for &[a, b, c] in &tris {
            indices.extend_from_slice(&[a as u32, b as u32, c as u32]);
        }
    } else {
        let center = loop_pts.iter().copied().sum::<Vec2>() / n as f32;
        positions.push(
            project_2d_pt(
                target,
                [center.x, center.y],
                fwd,
                out_face,
                right,
                up,
                plane_s,
                offset,
            )
            .to_array(),
        );
        for ir in 1..=r_cnt {
            let frac = ir as f32 / r_cnt as f32;
            for p in &loop_pts {
                let q = center + (*p - center) * frac;
                positions.push(
                    project_2d_pt(target, [q.x, q.y], fwd, out_face, right, up, plane_s, offset)
                        .to_array(),
                );
            }
        }
        for i in 0..n {
            let inext = ((i + 1) % n) as u32;
            indices.extend_from_slice(&[0, 1 + i as u32, 1 + inext]);
        }
        for ir in 1..r_cnt {
            let r0 = 1 + ((ir - 1) * n) as u32;
            let r1 = 1 + (ir * n) as u32;
            for i in 0..n {
                let inext = ((i + 1) % n) as u32;
                let (a, b, c, d) = (r0 + i as u32, r0 + inext, r1 + inext, r1 + i as u32);
                indices.extend_from_slice(&[a, d, c, a, c, b]);
            }
        }
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    let avg_dot: f32 = mesh
        .normals
        .iter()
        .map(|&nm| Vec3::from_array(nm).dot(out_face))
        .sum();
    if avg_dot < 0.0 {
        mesh.flip_winding();
    }
    Ok(mesh)
}

pub fn project_stroke(
    target: &ScriptMesh,
    pts_2d: &[[f32; 2]],
    half_widths: &[f32],
    closed: bool,
    ray_dir: Vec3,
    offset: f32,
) -> Result<ScriptMesh, String> {
    let n = pts_2d.len();
    if n < 2 || (closed && n < 3) {
        return Err(String::from("project_stroke requires >= 2 points (>= 3 if closed)"));
    }
    if target.positions.is_empty() {
        return Err(String::from("project_stroke target mesh is empty"));
    }

    let (fwd, out_face, right, up, plane_s) = target_bounds_and_plane(target, ray_dir);
    let mut left_pts = Vec::with_capacity(n);
    let mut right_pts = Vec::with_capacity(n);

    for i in 0..n {
        let u = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 };
        let hw = sample_piecewise(half_widths, u, 0.004).abs().max(1e-4);
        let p = Vec2::from_array(pts_2d[i]);
        let (nx, ny) = if closed {
            let pp = Vec2::from_array(pts_2d[(i + n - 1) % n]);
            let pn = Vec2::from_array(pts_2d[(i + 1) % n]);
            let d1 = (p - pp).normalize_or_zero();
            let d2 = (pn - p).normalize_or_zero();
            let n1 = Vec2::new(-d1.y, d1.x);
            let n2 = Vec2::new(-d2.y, d2.x);
            let sum = (n1 + n2).normalize_or_zero();
            let miter = if sum.length_squared() > 1e-6 { sum } else { n2 };
            let cos_h = miter.dot(n2).max(0.45);
            let w = (hw / cos_h).min(hw * 1.8);
            (miter.x * w, miter.y * w)
        } else {
            let p_prev = Vec2::from_array(pts_2d[i.saturating_sub(1)]);
            let p_next = Vec2::from_array(pts_2d[(i + 1).min(n - 1)]);
            let t = (p_next - p_prev).normalize_or_zero();
            let nrm = Vec2::new(-t.y, t.x);
            (nrm.x * hw, nrm.y * hw)
        };
        left_pts.push([p.x + nx, p.y + ny]);
        right_pts.push([p.x - nx, p.y - ny]);
    }

    let mut positions = Vec::with_capacity(n * 2);
    for &p in &left_pts {
        positions.push(
            project_2d_pt(target, p, fwd, out_face, right, up, plane_s, offset).to_array(),
        );
    }
    for &p in &right_pts {
        positions.push(
            project_2d_pt(target, p, fwd, out_face, right, up, plane_s, offset).to_array(),
        );
    }

    let seg_cnt = if closed { n } else { n - 1 };
    let mut indices = Vec::with_capacity(seg_cnt * 6);
    for i in 0..seg_cnt {
        let inext = (i + 1) % n;
        let (la, lb, ra, rb) = (i as u32, inext as u32, (n + i) as u32, (n + inext) as u32);
        indices.extend_from_slice(&[la, ra, rb, la, rb, lb]);
    }

    let mut mesh = ScriptMesh {
        positions,
        normals: Vec::new(),
        uvs: None,
        indices,
    };
    mesh.recompute_normals();
    let avg_dot: f32 = mesh
        .normals
        .iter()
        .map(|&nm| Vec3::from_array(nm).dot(out_face))
        .sum();
    if avg_dot < 0.0 {
        mesh.flip_winding();
    }
    Ok(mesh)
}

pub fn build_inverted_hull(src: &ScriptMesh, thickness: f32) -> ScriptMesh {
    let n = src.positions.len();
    if n == 0 || src.indices.len() < 3 {
        return ScriptMesh::default();
    }
    let mut pos_map: HashMap<[i32; 3], Vec3> = HashMap::with_capacity(n);
    let qkey = |p: [f32; 3]| -> [i32; 3] {
        [
            (p[0] * 10_000.0).round() as i32,
            (p[1] * 10_000.0).round() as i32,
            (p[2] * 10_000.0).round() as i32,
        ]
    };
    for tri in src.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let p0 = Vec3::from_array(src.positions[a]);
        let p1 = Vec3::from_array(src.positions[b]);
        let p2 = Vec3::from_array(src.positions[c]);
        let fnrm = (p1 - p0).cross(p2 - p0);
        for &vi in &[a, b, c] {
            *pos_map.entry(qkey(src.positions[vi])).or_insert(Vec3::ZERO) += fnrm;
        }
    }

    let th = thickness.abs().max(1e-4);
    let mut positions = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    for &p in &src.positions {
        let wn = pos_map
            .get(&qkey(p))
            .copied()
            .unwrap_or(Vec3::Y)
            .normalize_or_zero();
        let wn = if wn.length_squared() > 1e-8 { wn } else { Vec3::Y };
        positions.push((Vec3::from_array(p) + wn * th).to_array());
        normals.push((-wn).to_array());
    }
    let mut indices = src.indices.clone();
    for tri in indices.chunks_exact_mut(3) {
        tri.swap(1, 2);
    }
    ScriptMesh {
        positions,
        normals,
        uvs: src.uvs.clone(),
        indices,
    }
}
