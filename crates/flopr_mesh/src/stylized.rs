use crate::sdf3d::eval_catmull_rom_centripetal;
use crate::subd::{PolyMesh3D, apply_solidify_poly, poly_to_raw, subdivide_poly};
use crate::surface_nets::RawMesh3D;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HairProfile {
    #[default]
    #[serde(alias = "plump", alias = "soft", alias = "round_blade")]
    Plump,
    #[serde(alias = "round", alias = "cone", alias = "tube")]
    Round,
    #[serde(alias = "blade", alias = "sharp")]
    Blade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HairStyle {
    #[default]
    #[serde(alias = "default")]
    Default,
    #[serde(alias = "spiky_bob", alias = "spiky")]
    SpikyBob,
    #[serde(alias = "soft_bob", alias = "bob")]
    SoftBob,
    #[serde(alias = "short_crop", alias = "short")]
    ShortCrop,
    #[serde(alias = "long")]
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PleatStyle {
    #[default]
    #[serde(alias = "knife")]
    Knife,
    #[serde(alias = "box")]
    Box,
    #[serde(alias = "soft_wave", alias = "soft", alias = "wave")]
    SoftWave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AnimalEarPart {
    #[default]
    #[serde(alias = "full")]
    Full,
    #[serde(alias = "outer_shell", alias = "outer")]
    OuterShell,
    #[serde(alias = "inner_cavity", alias = "inner")]
    InnerCavity,
    #[serde(alias = "inner_tuft", alias = "tuft")]
    InnerTuft,
}

fn build_pole_ring_faces(rings: u32, sides: u32, top_pole: u32) -> Vec<Vec<u32>> {
    let mut faces = Vec::with_capacity((rings * sides) as usize);
    for s in 0..sides {
        let next = (s + 1) % sides;
        faces.push(vec![0, 1 + s, 1 + next]);
    }
    for r in 0..(rings - 2) {
        let low = 1 + r * sides;
        let high = low + sides;
        for s in 0..sides {
            let next = (s + 1) % sides;
            faces.push(vec![low + s, high + s, high + next, low + next]);
        }
    }
    let top_ring = 1 + (rings - 2) * sides;
    for s in 0..sides {
        let next = (s + 1) % sides;
        faces.push(vec![top_ring + s, top_pole, top_ring + next]);
    }
    faces
}

fn append_poly(dst: &mut PolyMesh3D, src: &PolyMesh3D) {
    let base = dst.positions.len() as u32;
    dst.positions.extend_from_slice(&src.positions);
    for face in &src.faces {
        dst.faces.push(face.iter().map(|&i| base + i).collect());
    }
    for &[a, b] in &src.creases {
        dst.creases.push([base + a, base + b]);
    }
}

fn sample_param(vals: &[f32], u: f32, default: f32) -> f32 {
    if vals.is_empty() {
        return default;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = u.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let idx = (pos.floor() as usize).min(vals.len() - 1);
    let next = (idx + 1).min(vals.len() - 1);
    let frac = pos - idx as f32;
    vals[idx] * (1.0 - frac) + vals[next] * frac
}

fn hash_u32(seed: u32, idx: u32) -> f32 {
    let mut h = seed.wrapping_mul(747_796_405).wrapping_add(idx.wrapping_mul(2_891_336_453)).wrapping_add(2_778_037_37);
    h = ((h >> ((h >> 28) + 4)) ^ h).wrapping_mul(277_803_737);
    h ^= h >> 22;
    (h & 0xFFFF) as f32 / 65535.0
}

#[allow(clippy::too_many_arguments)]
pub fn build_stylized_head_poly(
    width: f32,
    height: f32,
    depth: f32,
    chin_taper: f32,
    cheek_fullness: f32,
    cheek_y: f32,
    front_flatness: f32,
    sides: u32,
    rings: u32,
    subdivisions: u32,
) -> PolyMesh3D {
    let rx_base = width.abs().max(0.04) * 0.5;
    let ry = height.abs().max(0.04) * 0.5;
    let rz_base = depth.abs().max(0.04) * 0.5;
    let sides = sides.clamp(8, 64).next_multiple_of(4);
    let rings = rings.clamp(6, 32);
    let chin = chin_taper.clamp(0.0, 0.85);
    let cheek_amp = cheek_fullness.clamp(0.0, 0.7);
    let cy = cheek_y.clamp(-0.6, 0.4);
    let flat = front_flatness.clamp(0.0, 0.85);
    let front_power = 2.0 / (2.0 + flat * 1.4);

    let mut positions = Vec::with_capacity(((rings - 1) * sides + 2) as usize);
    positions.push([0.0, -ry, 0.015 * rz_base]);

    for r in 1..rings {
        let t = r as f32 / rings as f32;
        let phi = (t - 0.5) * PI;
        let v = phi.sin();
        let cos_phi = phi.cos();
        let cheek = cheek_amp * (-((v - cy) / 0.40).powi(2)).exp();
        let chin_mod = if v < 0.0 {
            1.0 - chin * (-v).powf(1.35) * 0.48
        } else {
            1.0 - 0.06 * v * v
        };
        let rx = rx_base * cos_phi * (chin_mod + cheek).max(0.18);
        let front_trim = 1.0 - 0.14 * flat * (1.0 - v * v);
        let rz_front = rz_base * cos_phi * front_trim * (1.0 + cheek * 0.35);
        let rz_back = rz_base * cos_phi * (1.0 + 0.06 * v.max(0.0));

        for s in 0..sides {
            let theta = (s as f32 / sides as f32) * TAU;
            let (sn, cs) = theta.sin_cos();
            let (sx, sz, rz) = if sn > 0.0 {
                let px = cs.signum() * cs.abs().powf(front_power);
                let pz = sn.signum() * sn.abs().powf(front_power);
                (px, pz, rz_front)
            } else {
                (cs, sn, rz_back)
            };
            positions.push([rx * sx, ry * v, rz * sz]);
        }
    }
    let top_pole = positions.len() as u32;
    positions.push([0.0, ry, -0.015 * rz_base]);
    let faces = build_pole_ring_faces(rings, sides, top_pole);

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    };
    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_stylized_head(
    width: f32,
    height: f32,
    depth: f32,
    chin_taper: f32,
    cheek_fullness: f32,
    cheek_y: f32,
    front_flatness: f32,
    sides: u32,
    rings: u32,
) -> RawMesh3D {
    let poly = build_stylized_head_poly(
        width,
        height,
        depth,
        chin_taper,
        cheek_fullness,
        cheek_y,
        front_flatness,
        sides,
        rings,
        0,
    );
    poly_to_raw(&poly, 180.0)
}

#[allow(clippy::too_many_arguments)]
pub fn build_pleated_skirt_poly(
    height: f32,
    waist_rx: f32,
    waist_rz: f32,
    hem_rx: f32,
    hem_rz: f32,
    pleats: u32,
    pleat_depth: f32,
    pleat_skew: f32,
    thickness: f32,
    rings: u32,
    flare_curve: f32,
    crease_angle_deg: f32,
    subdivisions: u32,
    pleat_style: PleatStyle,
    waistband_height: f32,
) -> PolyMesh3D {
    let h = height.abs().max(0.03);
    let wrx = waist_rx.abs().max(0.02);
    let wrz = waist_rz.abs().max(0.02);
    let hrx = hem_rx.abs().max(wrx);
    let hrz = hem_rz.abs().max(wrz);
    let pleat_count = pleats.clamp(4, 36);
    let ring_count = rings.clamp(2, 16);
    let depth = pleat_depth.max(0.0);
    let skew = pleat_skew.clamp(0.0, 0.85);
    let curve = flare_curve.clamp(0.35, 3.0);

    let peak_u = (0.5 + skew * 0.36).clamp(0.5, 0.86);
    let cell_samples: Vec<(f32, f32)> = match pleat_style {
        PleatStyle::Knife => vec![
            (0.0, -1.0),
            (peak_u * 0.48, -0.10),
            (peak_u, 1.0),
            (peak_u + (1.0 - peak_u) * 0.48, 0.05),
        ],
        PleatStyle::Box => vec![
            (0.0, -0.85),
            (0.18, -0.85),
            (0.32, 0.95),
            (0.68, 0.95),
            (0.82, -0.85),
        ],
        PleatStyle::SoftWave => (0..4)
            .map(|i| {
                let u = i as f32 / 4.0;
                (u, (u * TAU).cos() * 0.85)
            })
            .collect(),
    };
    let cell_n = cell_samples.len() as u32;
    let sides = pleat_count * cell_n;

    let mut positions = Vec::with_capacity((ring_count * sides) as usize);
    let mut faces = Vec::with_capacity(((ring_count - 1) * sides) as usize);
    for ri in 0..ring_count {
        let t_y = ri as f32 / (ring_count - 1) as f32;
        let y = (t_y - 0.5) * h;
        let flare_t = (1.0 - t_y).powf(curve);
        let rx_base = wrx + (hrx - wrx) * flare_t;
        let rz_base = wrz + (hrz - wrz) * flare_t;
        let d_amp = depth * (0.12 + 0.88 * flare_t);
        for p in 0..pleat_count {
            for &(u_cell, wave) in &cell_samples {
                let theta = ((p as f32 + u_cell) / pleat_count as f32) * TAU;
                let (sn, cs) = theta.sin_cos();
                let rx = (rx_base + d_amp * wave).max(0.01);
                let rz = (rz_base + d_amp * wave).max(0.01);
                positions.push([rx * cs, y, rz * sn]);
            }
        }
    }

    for ri in 0..(ring_count - 1) {
        let low = ri * sides;
        let high = (ri + 1) * sides;
        for s in 0..sides {
            let next = (s + 1) % sides;
            faces.push(vec![low + s, high + s, high + next, low + next]);
        }
    }

    let eff_crease = match pleat_style {
        PleatStyle::SoftWave => crease_angle_deg.max(120.0),
        _ => crease_angle_deg.clamp(5.0, 180.0),
    };
    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: Some(eff_crease),
    };
    let thick = thickness.abs().max(0.004);
    apply_solidify_poly(&mut poly, thick, -0.35);

    if waistband_height > 0.004 {
        let wb_h = waistband_height.clamp(0.005, h * 0.45);
        let wb_sides = 24u32;
        let mut wb_pos = Vec::with_capacity((wb_sides * 2) as usize);
        let mut wb_faces = Vec::with_capacity(wb_sides as usize);
        for &y in &[0.5 * h - wb_h * 0.15, 0.5 * h + wb_h] {
            for s in 0..wb_sides {
                let th = (s as f32 / wb_sides as f32) * TAU;
                let (sn, cs) = th.sin_cos();
                wb_pos.push([(wrx + thick * 0.5) * cs, y, (wrz + thick * 0.5) * sn]);
            }
        }
        for s in 0..wb_sides {
            let ns = (s + 1) % wb_sides;
            wb_faces.push(vec![s, wb_sides + s, wb_sides + ns, ns]);
        }
        let mut wb = PolyMesh3D {
            positions: wb_pos,
            faces: wb_faces,
            creases: Vec::new(),
            crease_angle_deg: Some(60.0),
        };
        apply_solidify_poly(&mut wb, thick * 1.15, -0.4);
        append_poly(&mut poly, &wb);
    }

    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_pleated_skirt(
    height: f32,
    waist_rx: f32,
    waist_rz: f32,
    hem_rx: f32,
    hem_rz: f32,
    pleats: u32,
    pleat_depth: f32,
    pleat_skew: f32,
    thickness: f32,
    rings: u32,
    flare_curve: f32,
    crease_angle_deg: f32,
) -> RawMesh3D {
    let poly = build_pleated_skirt_poly(
        height,
        waist_rx,
        waist_rz,
        hem_rx,
        hem_rz,
        pleats,
        pleat_depth,
        pleat_skew,
        thickness,
        rings,
        flare_curve,
        crease_angle_deg,
        0,
        PleatStyle::Knife,
        0.0,
    );
    poly_to_raw(&poly, crease_angle_deg.clamp(5.0, 180.0))
}

fn hair_ring_points(
    profile: HairProfile,
    w: f32,
    th: f32,
    cb: f32,
    rg: f32,
) -> Vec<(f32, f32)> {
    match profile {
        HairProfile::Blade => vec![
            (w, -cb * th),
            (0.45 * w, th * (0.45 + 0.15 * rg) - cb * 0.2 * th),
            (0.0, th * (0.70 + 0.50 * rg)),
            (-0.45 * w, th * (0.45 + 0.15 * rg) - cb * 0.2 * th),
            (-w, -cb * th),
            (0.0, -th * (0.42 - 0.15 * cb).max(0.08)),
        ],
        HairProfile::Round => (0..8)
            .map(|s| {
                let ang = (s as f32 / 8.0) * TAU;
                let (sn, cs) = ang.sin_cos();
                (w * cs, th * sn)
            })
            .collect(),
        HairProfile::Plump => (0..8)
            .map(|s| {
                let ang = (s as f32 / 8.0) * TAU;
                let (sn, cs) = ang.sin_cos();
                let lx = w * cs;
                let ly = th
                    * (sn * (1.0 - 0.10 * cs * cs)
                        + cb * (1.0 - cs * cs) * 0.45
                        + rg * 0.22 * sn.max(0.0).powi(2));
                (lx, ly)
            })
            .collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_hair_lock_poly_with_up(
    spine: &[[f32; 3]],
    widths: &[f32],
    thicknesses: &[f32],
    camber: f32,
    ridge: f32,
    twist_deg: &[f32],
    smooth: bool,
    tip_sharp: bool,
    profile: HairProfile,
    up_out_hint: Option<&[Vec3]>,
) -> PolyMesh3D {
    if spine.len() < 2 {
        return PolyMesh3D::default();
    }
    let ctrl: Vec<Vec3> = spine.iter().map(|&p| Vec3::from_array(p)).collect();
    let mut pts = Vec::new();
    let mut us = Vec::new();
    if smooth && ctrl.len() >= 3 {
        let n = ctrl.len();
        let sub = (32 / (n - 1).max(1)).clamp(3, 8);
        for i in 0..(n - 1) {
            let p0 = if i == 0 { ctrl[0] * 2.0 - ctrl[1] } else { ctrl[i - 1] };
            let p1 = ctrl[i];
            let p2 = ctrl[i + 1];
            let p3 = if i + 2 >= n { ctrl[n - 1] * 2.0 - ctrl[n - 2] } else { ctrl[i + 2] };
            let end_s = if i + 2 == n { sub } else { sub - 1 };
            for s in 0..=end_s {
                let t_seg = s as f32 / sub as f32;
                pts.push(eval_catmull_rom_centripetal(p0, p1, p2, p3, t_seg));
                us.push((i as f32 + t_seg) / (n - 1) as f32);
            }
        }
    } else {
        let n = ctrl.len();
        for (i, &p) in ctrl.iter().enumerate() {
            pts.push(p);
            us.push(i as f32 / (n - 1) as f32);
        }
    }

    let m = pts.len();
    let mut tangents = Vec::with_capacity(m);
    for i in 0..m {
        let t = if i == 0 {
            pts[1] - pts[0]
        } else if i + 1 == m {
            pts[m - 1] - pts[m - 2]
        } else {
            pts[i + 1] - pts[i - 1]
        };
        tangents.push(if t.length_squared() > 1e-8 { t.normalize() } else { Vec3::NEG_Y });
    }

    let cb = camber.clamp(-0.6, 0.8);
    let rg = ridge.clamp(0.0, 1.2);
    let last_w = widths.last().copied().unwrap_or(0.01);
    let sharp_tip = tip_sharp || last_w <= 0.002;
    let ring_count = if sharp_tip { m - 1 } else { m };
    if ring_count == 0 {
        return PolyMesh3D::default();
    }

    let sides = match profile {
        HairProfile::Blade => 6usize,
        HairProfile::Round | HairProfile::Plump => 8usize,
    };

    let mut prev_n = Vec3::X;
    let mut positions = Vec::with_capacity(ring_count * sides + 4);
    let mut faces = Vec::with_capacity(ring_count * sides);

    for i in 0..ring_count {
        let t_dir = tangents[i];
        let mut n_ax = if let Some(hints) = up_out_hint {
            let h = sample_vec3_param(hints, us[i]);
            let side = h.cross(t_dir);
            if side.length_squared() > 1e-6 {
                side.normalize()
            } else {
                prev_n
            }
        } else if i == 0 {
            let ref_out = if t_dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::Y };
            ref_out.cross(t_dir).normalize_or_zero()
        } else {
            let proj = prev_n - t_dir * t_dir.dot(prev_n);
            if proj.length_squared() > 1e-6 {
                proj.normalize()
            } else {
                let fb = if t_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                fb.cross(t_dir).normalize()
            }
        };
        if n_ax.length_squared() < 0.5 {
            n_ax = Vec3::X;
        }
        prev_n = n_ax;
        let b_ax = t_dir.cross(n_ax).normalize();

        let u = us[i];
        let min_w = if sharp_tip && i + 1 == ring_count && profile != HairProfile::Blade {
            0.005
        } else {
            0.002
        };
        let w = sample_param(widths, u, 0.08).max(min_w);
        let th = if thicknesses.is_empty() {
            w * 0.45
        } else {
            sample_param(thicknesses, u, 0.03).max(min_w * 0.75)
        };
        let tw = sample_param(twist_deg, u, 0.0).to_radians();
        let (ts, tc) = tw.sin_cos();

        let prof = hair_ring_points(profile, w, th, cb, rg);
        for (lx, ly) in prof {
            let rx = lx * tc - ly * ts;
            let ry = lx * ts + ly * tc;
            positions.push((pts[i] + n_ax * rx + b_ax * ry).to_array());
        }
    }

    for i in 0..(ring_count - 1) {
        let r0 = (i * sides) as u32;
        let r1 = ((i + 1) * sides) as u32;
        for s in 0..sides as u32 {
            let ns = (s + 1) % sides as u32;
            faces.push(vec![r0 + s, r0 + ns, r1 + ns, r1 + s]);
        }
    }

    faces.push((0..sides as u32).rev().collect());

    let last_base = ((ring_count - 1) * sides) as u32;
    if sharp_tip {
        let c1 = positions.len() as u32;
        positions.push(pts[m - 1].to_array());
        for s in 0..sides as u32 {
            let ns = (s + 1) % sides as u32;
            faces.push(vec![last_base + s, last_base + ns, c1]);
        }
    } else {
        faces.push((0..sides as u32).map(|s| last_base + s).collect());
    }

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

fn sample_vec3_param(vals: &[Vec3], u: f32) -> Vec3 {
    if vals.is_empty() {
        return Vec3::Z;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = u.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let idx = (pos.floor() as usize).min(vals.len() - 1);
    let next = (idx + 1).min(vals.len() - 1);
    let frac = pos - idx as f32;
    vals[idx].lerp(vals[next], frac).normalize_or_zero()
}

#[allow(clippy::too_many_arguments)]
pub fn build_hair_lock_poly(
    spine: &[[f32; 3]],
    widths: &[f32],
    thicknesses: &[f32],
    camber: f32,
    ridge: f32,
    twist_deg: &[f32],
    smooth: bool,
    tip_sharp: bool,
    crease_angle_deg: f32,
    profile: HairProfile,
    subdivisions: u32,
) -> PolyMesh3D {
    let mut poly = build_hair_lock_poly_with_up(
        spine,
        widths,
        thicknesses,
        camber,
        ridge,
        twist_deg,
        smooth,
        tip_sharp,
        profile,
        None,
    );
    poly.crease_angle_deg = Some(crease_angle_deg.clamp(5.0, 180.0));
    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_hair_lock(
    spine: &[[f32; 3]],
    widths: &[f32],
    thicknesses: &[f32],
    camber: f32,
    ridge: f32,
    twist_deg: &[f32],
    smooth: bool,
    tip_sharp: bool,
    crease_angle_deg: f32,
) -> RawMesh3D {
    let poly = build_hair_lock_poly(
        spine,
        widths,
        thicknesses,
        camber,
        ridge,
        twist_deg,
        smooth,
        tip_sharp,
        crease_angle_deg,
        HairProfile::Plump,
        1,
    );
    poly_to_raw(&poly, crease_angle_deg.clamp(5.0, 180.0))
}

fn build_crown_cap_poly(rx: f32, ry: f32, rz: f32, root_el: f32, th: f32) -> PolyMesh3D {
    let sides = 24u32;
    let rings = 10u32;
    let el_min = (root_el - 0.22).clamp(0.25, 0.85);
    let y_base = ry * el_min.sin();
    let pad = th * 0.92;
    let front_power = 2.0 / (2.0 + 0.32 * 1.4);

    let mut positions = Vec::with_capacity(((rings - 1) * sides + 2) as usize);
    positions.push([0.0, y_base * 0.90, -rz * 0.04]);

    for r in 1..rings {
        let t = ((r - 1) as f32 / (rings - 1) as f32).clamp(0.0, 0.999);
        let phi = el_min + (FRAC_PI_2 - el_min) * (t * 0.92 + 0.04);
        let v = phi.sin();
        let cos_phi = phi.cos();
        let rx_cur = (rx + pad) * cos_phi;
        let rz_front = (rz * (1.0 - 0.06 * (1.0 - v * v)) + pad * 0.58) * cos_phi;
        let rz_back = (rz + pad) * cos_phi;
        let y = ry * v + pad * 0.78 * v;

        for s in 0..sides {
            let theta = (s as f32 / sides as f32) * TAU;
            let (sn, cs) = theta.sin_cos();
            let (sx, sz, rz_c) = if sn > 0.0 {
                let px = cs.signum() * cs.abs().powf(front_power);
                let pz = sn.signum() * sn.abs().powf(front_power);
                (px, pz, rz_front)
            } else {
                (cs, sn, rz_back)
            };
            positions.push([rx_cur * sx, y, rz_c * sz]);
        }
    }
    let top_pole = positions.len() as u32;
    positions.push([0.0, ry + pad * 0.82, -rz * 0.02]);
    let faces = build_pole_ring_faces(rings, sides, top_pole);

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_hair_layer_poly(
    skull_radii: [f32; 3],
    azimuth_start_deg: f32,
    azimuth_end_deg: f32,
    strands: u32,
    root_y_frac: f32,
    length: f32,
    length_jitter: f32,
    strand_width: f32,
    thickness: f32,
    flare: f32,
    curl: f32,
    tilt_deg: f32,
    camber: f32,
    ridge: f32,
    seed: u32,
    cap_crown: bool,
    crease_angle_deg: f32,
    profile: HairProfile,
    subdivisions: u32,
    style: HairStyle,
    bangs_gap_deg: f32,
    flare_curve: f32,
    clump_variation: f32,
) -> PolyMesh3D {
    let rx = skull_radii[0].abs().max(0.05);
    let ry = skull_radii[1].abs().max(0.05);
    let rz = skull_radii[2].abs().max(0.05);
    let count = strands.clamp(1, 48);
    let (style_len_mul, style_flare, style_curl, style_root_bias) = match style {
        HairStyle::Default => (1.0, flare, curl, 0.0),
        HairStyle::SpikyBob => (1.05, flare.max(0.08), curl * 0.5, 0.0),
        HairStyle::SoftBob => (1.0, flare * 0.5, -0.06, 0.0),
        HairStyle::ShortCrop => (0.48, flare * 0.4, 0.0, 0.14),
        HairStyle::Long => (1.48, flare * 1.1, curl, 0.0),
    };
    let root_el = ((root_y_frac + style_root_bias).clamp(-0.2, 0.95) * FRAC_PI_2).clamp(-0.25, 1.35);
    let base_len = (length.abs() * style_len_mul).max(0.03);
    let jitter = length_jitter.clamp(0.0, 0.65);
    let sw = strand_width.abs().max(0.01);
    let th = thickness.abs().max(0.005);
    let span_deg = azimuth_end_deg - azimuth_start_deg;
    let full_wrap = (span_deg.abs() - 360.0).abs() < 1.0;
    let f_pow = flare_curve.clamp(0.6, 3.0);
    let gap_half_rad = (bangs_gap_deg.max(0.0) * 0.5).to_radians();
    let clump_var = clump_variation.clamp(0.0, 0.65);

    let mut combined = PolyMesh3D {
        positions: Vec::new(),
        faces: Vec::new(),
        creases: Vec::new(),
        crease_angle_deg: Some(crease_angle_deg.clamp(5.0, 180.0)),
    };
    if cap_crown {
        let cap = build_crown_cap_poly(rx, ry, rz, root_el, th);
        append_poly(&mut combined, &cap);
    }

    for k in 0..count {
        let frac = if count == 1 {
            0.5
        } else if full_wrap {
            k as f32 / count as f32
        } else {
            k as f32 / (count - 1) as f32
        };
        let mut az0 = (azimuth_start_deg + span_deg * frac).to_radians();
        if gap_half_rad > 0.02 {
            let wrapped = (az0 + PI).rem_euclid(TAU) - PI;
            if wrapped.abs() < gap_half_rad {
                let sign = if wrapped >= 0.0 { 1.0 } else { -1.0 };
                az0 += sign * (gap_half_rad - wrapped.abs()) * 0.72;
            }
        }
        let h = hash_u32(seed, k);
        let h2 = hash_u32(seed.wrapping_add(97), k);
        let len = base_len * (1.0 + jitter * (h * 2.0 - 1.0));
        let clump_w = sw * (1.0 + clump_var * (h2 * 2.0 - 1.0));
        let stagger = (k % 2) as f32 * th * 0.42;
        let tilt = tilt_deg.to_radians();

        let mut spine = Vec::with_capacity(5);
        let mut hints = Vec::with_capacity(5);
        let root_y = ry * root_el.sin();
        for step in 0..5 {
            let u = step as f32 / 4.0;
            let az = az0 + tilt * u * u;
            let dir_xz = Vec3::new(az.sin(), 0.0, az.cos());
            let y = root_y - len * u;
            let norm_y = (y / ry).clamp(-0.98, 0.98);
            let skull_r_scale = (1.0 - norm_y * norm_y).max(0.18).sqrt();
            let radial_pad = th * 0.48
                + stagger
                + style_flare * u.powf(f_pow)
                + style_curl * (u * u * u * 0.45);
            let px = dir_xz.x * (rx * skull_r_scale + radial_pad);
            let pz = dir_xz.z * (rz * skull_r_scale + radial_pad);
            spine.push([px, y, pz]);
            hints.push((dir_xz + Vec3::Y * (0.25 * (1.0 - u))).normalize());
        }

        let lock = build_hair_lock_poly_with_up(
            &spine,
            &[clump_w * 0.65, clump_w * 0.96, clump_w * 0.86, clump_w * 0.48, 0.0],
            &[th * 0.82, th, th * 0.85, th * 0.5, th * 0.12],
            camber,
            ridge,
            &[],
            true,
            true,
            profile,
            Some(&hints),
        );
        append_poly(&mut combined, &lock);
    }

    subdivide_poly(&mut combined, subdivisions.min(3));
    combined
}

pub fn build_hair_ahoge_poly(
    count: u32,
    height: f32,
    width: f32,
    thickness: f32,
    curve_deg: f32,
    spread_deg: f32,
    subdivisions: u32,
) -> PolyMesh3D {
    let cnt = count.clamp(1, 3);
    let h = height.abs().clamp(0.04, 0.45);
    let w = width.abs().clamp(0.015, 0.18);
    let th = thickness.abs().clamp(0.008, 0.08);
    let curve = curve_deg.to_radians();
    let spread = spread_deg.to_radians();
    let mut combined = PolyMesh3D {
        positions: Vec::new(),
        faces: Vec::new(),
        creases: Vec::new(),
        crease_angle_deg: Some(120.0),
    };
    for k in 0..cnt {
        let frac = if cnt == 1 {
            0.0
        } else {
            (k as f32 / (cnt - 1) as f32) * 2.0 - 1.0
        };
        let yaw = frac * spread;
        let len = h * (1.0 - 0.16 * frac.abs());
        let mut spine = Vec::with_capacity(4);
        for s in 0..4 {
            let u = s as f32 / 3.0;
            let arch = curve * u * u;
            let lx = yaw.sin() * len * u * 0.55;
            let ly = len * (u - 0.25 * (arch * 0.5).sin() * u);
            let lz = (1.0 - u) * 0.01 - arch.sin() * len * 0.35;
            spine.push([lx, ly, lz]);
        }
        let lock = build_hair_lock_poly(
            &spine,
            &[w * 0.72, w, w * 0.65, 0.0],
            &[th * 0.85, th, th * 0.65, th * 0.15],
            0.25,
            0.45,
            &[],
            true,
            true,
            120.0,
            HairProfile::Plump,
            subdivisions.min(2),
        );
        append_poly(&mut combined, &lock);
    }
    combined
}

#[allow(clippy::too_many_arguments)]
pub fn build_hair_layer(
    skull_radii: [f32; 3],
    azimuth_start_deg: f32,
    azimuth_end_deg: f32,
    strands: u32,
    root_y_frac: f32,
    length: f32,
    length_jitter: f32,
    strand_width: f32,
    thickness: f32,
    flare: f32,
    curl: f32,
    tilt_deg: f32,
    camber: f32,
    ridge: f32,
    seed: u32,
    cap_crown: bool,
    crease_angle_deg: f32,
) -> RawMesh3D {
    let poly = build_hair_layer_poly(
        skull_radii,
        azimuth_start_deg,
        azimuth_end_deg,
        strands,
        root_y_frac,
        length,
        length_jitter,
        strand_width,
        thickness,
        flare,
        curl,
        tilt_deg,
        camber,
        ridge,
        seed,
        cap_crown,
        crease_angle_deg,
        HairProfile::Plump,
        1,
        HairStyle::Default,
        0.0,
        1.5,
        0.0,
    );
    poly_to_raw(&poly, crease_angle_deg.clamp(5.0, 180.0))
}

#[allow(clippy::too_many_arguments)]
pub fn build_animal_ear_poly(
    width: f32,
    height: f32,
    depth: f32,
    curve_back: f32,
    tip_sharpness: f32,
    hollow_depth: f32,
    hollow_scale: f32,
    part_mode: AnimalEarPart,
    sides: u32,
    rings: u32,
    subdivisions: u32,
    tuft_count: u32,
    tuft_jag: f32,
) -> PolyMesh3D {
    let hw = width.abs().max(0.03) * 0.5;
    let h = height.abs().max(0.03);
    let hd = depth.abs().max(0.02) * 0.5;
    let sides = sides.clamp(8, 32).next_multiple_of(4);
    let rings = rings.clamp(4, 16);
    let tip_r = tip_sharpness.clamp(0.04, 0.5);
    let h_depth = hollow_depth.clamp(0.0, hd * 1.4);
    let h_scale = hollow_scale.clamp(0.25, 0.88);

    if part_mode == AnimalEarPart::InnerTuft {
        let mut tuft = crate::stylized_face::build_ear_tuft_poly(
            width * h_scale * 0.92,
            height * h_scale * 0.82,
            (depth * 0.42).max(0.015),
            curve_back * 0.62,
            tuft_count,
            tuft_jag,
            subdivisions.min(2),
        );
        let y_off = h * 0.08;
        let z_off = hd * 0.24 - h_depth * 0.25;
        for p in &mut tuft.positions {
            p[1] += y_off;
            p[2] += z_off;
        }
        return tuft;
    }

    if part_mode == AnimalEarPart::InnerCavity {
        let ihw = hw * h_scale;
        let ih = h * h_scale * 0.88;
        let ibase_y = h * 0.11;
        let ihd = (hd * 0.42).max(0.008);
        let mut positions = Vec::with_capacity(((rings - 1) * sides + 2) as usize);
        positions.push([0.0, ibase_y, hd * 0.12]);
        for r in 1..rings {
            let t = r as f32 / rings as f32;
            let y = ibase_y + ih * t;
            let w_t = (1.0 - t * (1.0 - tip_r * 0.6)) * (1.0 - 0.15 * t * t);
            let d_t = 1.0 - t * 0.72;
            let z_off = -curve_back * (t * t) * 0.6 + hd * 0.22 - h_depth * 0.30 * (1.0 - t * 0.5);
            for s in 0..sides {
                let theta = (s as f32 / sides as f32) * TAU;
                let (sn, cs) = theta.sin_cos();
                let z = if sn > 0.0 { sn * ihd * 0.65 * d_t } else { sn * ihd * d_t };
                positions.push([cs * ihw * w_t, y, z + z_off]);
            }
        }
        let top = positions.len() as u32;
        positions.push([0.0, ibase_y + ih, -curve_back * 0.65 + hd * 0.08]);
        let faces = build_pole_ring_faces(rings, sides, top);
        let mut poly = PolyMesh3D {
            positions,
            faces,
            creases: Vec::new(),
            crease_angle_deg: None,
        };
        subdivide_poly(&mut poly, subdivisions.min(3));
        return poly;
    }

    let mut positions = Vec::with_capacity(((rings - 1) * sides + 2) as usize);
    positions.push([0.0, 0.0, 0.0]);
    for r in 1..rings {
        let t = r as f32 / rings as f32;
        let y = h * t;
        let w_t = (1.0 - t * (1.0 - tip_r)) * (1.0 + 0.14 * (t * PI).sin());
        let d_t = 1.0 - t * 0.78;
        let z_curve = -curve_back * t * t;
        let y_bowl = ((t - 0.10) / (h_scale * 0.82)).clamp(0.0, 1.0);
        let v_mask = (y_bowl * PI).sin().max(0.0);
        let safe_depth = h_depth.min(hd * d_t * 1.45);

        for s in 0..sides {
            let theta = (s as f32 / sides as f32) * TAU;
            let (sn, cs) = theta.sin_cos();
            let x = cs * hw * w_t;
            let mut z = sn * hd * d_t;
            if sn > 0.0 && cs.abs() < h_scale {
                let x_mask = (1.0 - (cs / h_scale).powi(2)).max(0.0);
                z -= safe_depth * x_mask * v_mask * sn;
            }
            positions.push([x, y, z + z_curve]);
        }
    }
    let top = positions.len() as u32;
    positions.push([0.0, h, -curve_back]);
    let faces = build_pole_ring_faces(rings, sides, top);
    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    };
    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_animal_ear(
    width: f32,
    height: f32,
    depth: f32,
    curve_back: f32,
    tip_sharpness: f32,
    hollow_depth: f32,
    hollow_scale: f32,
    part_mode: AnimalEarPart,
    sides: u32,
    rings: u32,
) -> RawMesh3D {
    let poly = build_animal_ear_poly(
        width,
        height,
        depth,
        curve_back,
        tip_sharpness,
        hollow_depth,
        hollow_scale,
        part_mode,
        sides,
        rings,
        0,
        3,
        0.36,
    );
    poly_to_raw(&poly, 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile_ron_to_glb, surface_nets::signed_volume};
    use std::collections::HashMap;

    fn positional_boundary_edges(mesh: &RawMesh3D) -> usize {
        let q = |p: [f32; 3]| -> (i64, i64, i64) {
            (
                (p[0] * 10_000.0).round() as i64,
                (p[1] * 10_000.0).round() as i64,
                (p[2] * 10_000.0).round() as i64,
            )
        };
        let mut counts: HashMap<((i64, i64, i64), (i64, i64, i64)), u32> = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let pts = [
                q(mesh.positions[tri[0] as usize]),
                q(mesh.positions[tri[1] as usize]),
                q(mesh.positions[tri[2] as usize]),
            ];
            for &(a, b) in &[(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
                if a == b {
                    continue;
                }
                let key = if a <= b { (a, b) } else { (b, a) };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        counts.values().filter(|&&c| c == 1).count()
    }

    #[test]
    fn stylized_character_builders_produce_closed_positive_volume_meshes() {
        let head = build_stylized_head(0.42, 0.36, 0.36, 0.36, 0.16, -0.18, 0.35, 24, 14);
        assert_eq!(positional_boundary_edges(&head), 0);
        assert!(signed_volume(&head) > 0.015);

        let skirt = build_pleated_skirt(0.22, 0.13, 0.10, 0.25, 0.22, 14, 0.028, 0.45, 0.014, 6, 1.0, 42.0);
        assert_eq!(positional_boundary_edges(&skirt), 0);
        assert!(signed_volume(&skirt) > 0.002);

        let lock = build_hair_lock(
            &[[0.0, 0.3, 0.1], [0.02, 0.15, 0.16], [0.05, 0.0, 0.14]],
            &[0.08, 0.06, 0.0],
            &[0.03, 0.025, 0.005],
            0.25,
            0.5,
            &[],
            true,
            true,
            50.0,
        );
        assert_eq!(positional_boundary_edges(&lock), 0);
        assert!(signed_volume(&lock) > 0.0001);

        let layer = build_hair_layer(
            [0.22, 0.19, 0.20],
            -55.0,
            55.0,
            8,
            0.55,
            0.30,
            0.15,
            0.08,
            0.028,
            0.03,
            0.0,
            8.0,
            0.25,
            0.45,
            7,
            true,
            50.0,
        );
        assert_eq!(positional_boundary_edges(&layer), 0);
        assert!(signed_volume(&layer) > 0.01);

        for mode in [
            AnimalEarPart::Full,
            AnimalEarPart::OuterShell,
            AnimalEarPart::InnerCavity,
            AnimalEarPart::InnerTuft,
        ] {
            let ear = build_animal_ear(0.14, 0.16, 0.08, 0.02, 0.15, 0.028, 0.62, mode, 16, 6);
            assert_eq!(positional_boundary_edges(&ear), 0);
            assert!(signed_volume(&ear) > 0.00002);
        }

        let soft_skirt = poly_to_raw(
            &build_pleated_skirt_poly(
                0.22, 0.13, 0.10, 0.25, 0.22, 14, 0.024, 0.0, 0.014, 6, 1.0, 60.0, 1,
                PleatStyle::SoftWave, 0.03,
            ),
            120.0,
        );
        assert_eq!(positional_boundary_edges(&soft_skirt), 0);
        assert!(signed_volume(&soft_skirt) > 0.002);

        let ahoge = poly_to_raw(&build_hair_ahoge_poly(2, 0.14, 0.05, 0.025, 45.0, 22.0, 1), 120.0);
        assert_eq!(positional_boundary_edges(&ahoge), 0);
        assert!(signed_volume(&ahoge) > 0.00002);
    }

    #[test]
    fn stylized_spec_ron_with_outline_shadow_and_solidified_lathe_roundtrips() {
        let ron = r##"(
            character: true,
            world_coords: true,
            anchor_to_ground: true,
            materials: {
                "skin": (
                    color: "#ffe3cc",
                    shadow_color: "#e6b496",
                    toon_steps: 2,
                    outline_width: 0.006,
                    outline_color: "#1e1618",
                    decals: [(texture_path: "missing_ok.png", projection: FrontSpherical)],
                ),
                "hair": (color: "#f2c794", toon_steps: 2, outline_width: 0.006),
                "shirt": (color: "#f8f9fc", toon_steps: 2, outline_width: 0.006),
                "skirt": (color: "#3b4f78", toon_steps: 2, outline_width: 0.006),
            },
            parts: [
                (name: "skirt", position: (0.0, 0.45, 0.0), material: "skirt", geometry: PleatedSkirt(pleats: 14)),
                (name: "sleeve_l", position: (-0.18, 0.68, 0.0), material: "shirt", geometry: Lathe(
                    points: [(0.11, -0.08), (0.075, 0.08)],
                    segments: 16,
                    cap_bottom: false,
                    cap_top: false,
                    thickness: 0.016,
                )),
                (name: "head", position: (0.0, 0.96, 0.0), material: "skin", geometry: StylizedHead()),
                (name: "bangs", parent: Some("head"), position: (0.0, 1.0, 0.0), material: "hair", geometry: HairLayer(
                    azimuth_start_deg: -55.0,
                    azimuth_end_deg: 55.0,
                    strands: 7,
                )),
                (name: "ear_l", parent: Some("head"), position: (0.14, 1.14, 0.0), material: "hair", geometry: AnimalEar(part_mode: OuterShell)),
            ],
        )"##;
        let compiled = compile_ron_to_glb(ron).unwrap();
        let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
        assert_eq!(asset.materials.len(), 4);
        let skin = &asset.materials[2].material;
        assert_eq!(skin.toon_steps, 2);
        assert!(skin.shadow_color.is_some());
        assert!((skin.outline_width - 0.006).abs() < 1e-5);
    }

    #[test]
    fn hair_profiles_and_crown_cap_stay_clean_above_face() {
        for profile in [HairProfile::Plump, HairProfile::Round, HairProfile::Blade] {
            let poly = build_hair_lock_poly(
                &[[0.0, 0.2, 0.05], [0.02, 0.1, 0.14], [0.03, 0.0, 0.12]],
                &[0.07, 0.06, 0.0],
                &[0.03, 0.025, 0.005],
                0.2,
                0.4,
                &[],
                true,
                true,
                120.0,
                profile,
                1,
            );
            let raw = poly_to_raw(&poly, 120.0);
            assert_eq!(positional_boundary_edges(&raw), 0);
            assert!(signed_volume(&raw) > 0.0001);
        }

        let cap = build_crown_cap_poly(0.22, 0.19, 0.20, 0.35, 0.03);
        let cap_raw = poly_to_raw(&cap, 180.0);
        assert_eq!(positional_boundary_edges(&cap_raw), 0);
        assert!(signed_volume(&cap_raw) > 0.001);
        let min_y = cap_raw.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        assert!(min_y > 0.03, "crown cap dipped into face: min_y={min_y}");
    }
}

