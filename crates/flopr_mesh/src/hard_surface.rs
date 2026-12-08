use crate::subd::{PolyMesh3D, poly_to_raw};
use crate::surface_nets::RawMesh3D;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OpticPartMode {
    #[default]
    #[serde(alias = "housing", alias = "bezel")]
    Housing,
    #[serde(alias = "lens", alias = "glass")]
    Lens,
    #[serde(alias = "glow_ring", alias = "ring", alias = "glow")]
    GlowRing,
}

fn append_poly(dst: &mut PolyMesh3D, src: &PolyMesh3D) {
    let base = dst.positions.len() as u32;
    dst.positions.extend_from_slice(&src.positions);
    for f in &src.faces {
        dst.faces.push(f.iter().map(|&i| base + i).collect());
    }
    for &[a, b] in &src.creases {
        dst.creases.push([base + a, base + b]);
    }
}

fn push_box_poly(center: [f32; 3], size: [f32; 3], crease_angle_deg: f32) -> PolyMesh3D {
    let hx = size[0].abs().max(0.002) * 0.5;
    let hy = size[1].abs().max(0.002) * 0.5;
    let hz = size[2].abs().max(0.002) * 0.5;
    let [cx, cy, cz] = center;
    let positions = vec![
        [cx - hx, cy - hy, cz + hz],
        [cx + hx, cy - hy, cz + hz],
        [cx + hx, cy + hy, cz + hz],
        [cx - hx, cy + hy, cz + hz],
        [cx - hx, cy - hy, cz - hz],
        [cx + hx, cy - hy, cz - hz],
        [cx + hx, cy + hy, cz - hz],
        [cx - hx, cy + hy, cz - hz],
    ];
    let faces = vec![
        vec![0, 1, 2, 3],
        vec![1, 5, 6, 2],
        vec![5, 4, 7, 6],
        vec![4, 0, 3, 7],
        vec![3, 2, 6, 7],
        vec![4, 5, 1, 0],
    ];
    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: Some(crease_angle_deg),
    }
}

fn apply_taper_top(poly: &mut PolyMesh3D, hy: f32, taper_top: [f32; 2]) {
    if (taper_top[0] - 1.0).abs() < 1e-4 && (taper_top[1] - 1.0).abs() < 1e-4 {
        return;
    }
    let tx = taper_top[0].clamp(0.1, 3.0);
    let tz = taper_top[1].clamp(0.1, 3.0);
    let inv_2hy = 1.0 / (2.0 * hy.max(1e-4));
    for p in &mut poly.positions {
        let t = ((p[1] + hy) * inv_2hy).clamp(0.0, 1.0);
        let sx = 1.0 + (tx - 1.0) * t;
        let sz = 1.0 + (tz - 1.0) * t;
        p[0] *= sx;
        p[2] *= sz;
    }
}

pub fn build_bevel_box_poly(
    size: [f32; 3],
    bevel: f32,
    segments: u32,
    taper_top: [f32; 2],
    crease_angle_deg: f32,
) -> PolyMesh3D {
    let hx = size[0].abs().max(0.004) * 0.5;
    let hy = size[1].abs().max(0.004) * 0.5;
    let hz = size[2].abs().max(0.004) * 0.5;
    let min_h = hx.min(hy).min(hz);
    let b = bevel.max(0.0).min(min_h * 0.48);

    if b <= 1e-5 {
        let mut poly = push_box_poly([0.0, 0.0, 0.0], size, crease_angle_deg);
        apply_taper_top(&mut poly, hy, taper_top);
        return poly;
    }

    if segments <= 1 {
        let mut poly = push_box_poly([0.0, 0.0, 0.0], size, crease_angle_deg);
        crate::bevel::apply_bevel_poly(&mut poly, b, 1, 30.0);
        poly.crease_angle_deg = Some(crease_angle_deg);
        apply_taper_top(&mut poly, hy, taper_top);
        return poly;
    }

    let k = ((segments + 1) / 2).clamp(1, 3) as usize;
    let m = 2 * k + 1;
    let inner = Vec3::new(hx - b, hy - b, hz - b);

    let axis_coord = |idx: usize| -> (f32, f32) {
        if idx <= k {
            let frac = (k - idx) as f32 / k as f32;
            (-1.0, (frac * FRAC_PI_2 * 0.5).tan())
        } else {
            let frac = (idx - (k + 1)) as f32 / k as f32;
            (1.0, (frac * FRAC_PI_2 * 0.5).tan())
        }
    };

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut grid_to_vid: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut get_vid = |ix: usize, iy: usize, iz: usize| -> u32 {
        *grid_to_vid.entry((ix, iy, iz)).or_insert_with(|| {
            let (sx, ux) = axis_coord(ix);
            let (sy, uy) = axis_coord(iy);
            let (sz, uz) = axis_coord(iz);
            let dir = Vec3::new(sx * ux, sy * uy, sz * uz).normalize_or_zero();
            let base = Vec3::new(sx * inner.x, sy * inner.y, sz * inner.z);
            let p = base + dir * b;
            let id = positions.len() as u32;
            positions.push(p.to_array());
            id
        })
    };

    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(6 * m * m);
    for a in 0..m {
        for b_i in 0..m {
            let v00 = get_vid(a, b_i, m);
            let v10 = get_vid(a + 1, b_i, m);
            let v11 = get_vid(a + 1, b_i + 1, m);
            let v01 = get_vid(a, b_i + 1, m);
            faces.push(vec![v00, v10, v11, v01]);

            let b00 = get_vid(a, b_i, 0);
            let b10 = get_vid(a + 1, b_i, 0);
            let b11 = get_vid(a + 1, b_i + 1, 0);
            let b01 = get_vid(a, b_i + 1, 0);
            faces.push(vec![b00, b01, b11, b10]);

            let r00 = get_vid(m, a, b_i);
            let r10 = get_vid(m, a + 1, b_i);
            let r11 = get_vid(m, a + 1, b_i + 1);
            let r01 = get_vid(m, a, b_i + 1);
            faces.push(vec![r00, r10, r11, r01]);

            let l00 = get_vid(0, a, b_i);
            let l10 = get_vid(0, a + 1, b_i);
            let l11 = get_vid(0, a + 1, b_i + 1);
            let l01 = get_vid(0, a, b_i + 1);
            faces.push(vec![l00, l01, l11, l10]);

            let t00 = get_vid(a, m, b_i);
            let t10 = get_vid(a + 1, m, b_i);
            let t11 = get_vid(a + 1, m, b_i + 1);
            let t01 = get_vid(a, m, b_i + 1);
            faces.push(vec![t00, t01, t11, t10]);

            let d00 = get_vid(a, 0, b_i);
            let d10 = get_vid(a + 1, 0, b_i);
            let d11 = get_vid(a + 1, 0, b_i + 1);
            let d01 = get_vid(a, 0, b_i + 1);
            faces.push(vec![d00, d10, d11, d01]);
        }
    }

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: Some(crease_angle_deg),
    };
    apply_taper_top(&mut poly, hy, taper_top);
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_bevel_cylinder_poly(
    radius_bottom: f32,
    radius_top: f32,
    height: f32,
    inner_radius: f32,
    bevel: f32,
    bevel_segments: u32,
    sides: u32,
    arc_deg: f32,
    crease_angle_deg: f32,
) -> PolyMesh3D {
    let h = height.abs().max(0.004);
    let hy = h * 0.5;
    let rb = radius_bottom.abs().max(0.003);
    let rt = radius_top.abs().max(0.003);
    let r_in = inner_radius.max(0.0).min(rb.min(rt) - 0.002).max(0.0);
    let max_b = ((rb.min(rt) - r_in) * 0.45).min(hy * 0.45);
    let b = bevel.max(0.0).min(max_b);
    let segs = if b > 1e-5 {
        bevel_segments.clamp(1, 4) as usize
    } else {
        0
    };
    let radial_sides = sides.clamp(6, 96);
    let arc = if arc_deg <= 1e-4 {
        360.0
    } else {
        arc_deg.clamp(5.0, 360.0)
    };

    let mut profile: Vec<[f32; 2]> = Vec::new();
    if r_in <= 1e-5 {
        if segs == 0 {
            profile.push([0.0, -hy]);
            profile.push([rb, -hy]);
            profile.push([rt, hy]);
            profile.push([0.0, hy]);
        } else {
            profile.push([0.0, -hy]);
            for i in 0..=segs {
                let ang = (i as f32 / segs as f32) * FRAC_PI_2;
                profile.push([(rb - b) + b * ang.sin(), -hy + b * (1.0 - ang.cos())]);
            }
            for i in 0..=segs {
                let ang = (i as f32 / segs as f32) * FRAC_PI_2;
                profile.push([(rt - b) + b * ang.cos(), hy - b * (1.0 - ang.sin())]);
            }
            profile.push([0.0, hy]);
        }
        let mut poly =
            crate::builders::build_lathe_poly(&profile, radial_sides, false, false, arc, [1.0, 1.0], 0);
        poly.crease_angle_deg = Some(crease_angle_deg);
        return poly;
    }

    if segs == 0 {
        profile = vec![
            [r_in, -hy],
            [rb, -hy],
            [rt, hy],
            [r_in, hy],
            [r_in, -hy],
        ];
    } else {
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            profile.push([(r_in + b) - b * ang.cos(), -hy + b * (1.0 - ang.sin())]);
        }
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            profile.push([(rb - b) + b * ang.sin(), -hy + b * (1.0 - ang.cos())]);
        }
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            profile.push([(rt - b) + b * ang.cos(), hy - b * (1.0 - ang.sin())]);
        }
        for i in 0..=segs {
            let ang = (i as f32 / segs as f32) * FRAC_PI_2;
            profile.push([(r_in + b) - b * ang.sin(), hy - b * (1.0 - ang.cos())]);
        }
        profile.push(profile[0]);
    }
    let mut poly =
        crate::builders::build_lathe_poly(&profile, radial_sides, false, false, arc, [1.0, 1.0], 0);
    crate::subd::apply_weld_poly(&mut poly, 1e-5);
    poly.crease_angle_deg = Some(crease_angle_deg);
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_panel_frame_poly(
    width: f32,
    height: f32,
    depth: f32,
    border: f32,
    recess_depth: f32,
    bevel: f32,
    louvers: u32,
    crease_angle_deg: f32,
) -> PolyMesh3D {
    let w = width.abs().max(0.04);
    let h = height.abs().max(0.04);
    let d = depth.abs().max(0.015);
    let brd = border.abs().clamp(0.005, w.min(h) * 0.42);
    let rec = recess_depth.abs().clamp(0.003, d * 0.78);
    let bev = bevel.max(0.0).min(brd * 0.35).min(d * 0.25);

    let iw = w - 2.0 * brd;
    let ih = h - 2.0 * brd;
    let hx = w * 0.5;
    let hy = h * 0.5;
    let hz = d * 0.5;
    let iy = ih * 0.5;
    let z_rec = hz - rec;

    let mut combined = PolyMesh3D {
        positions: Vec::new(),
        faces: Vec::new(),
        creases: Vec::new(),
        crease_angle_deg: Some(crease_angle_deg),
    };

    let back_d = (d - rec).max(0.005);
    let mut back = push_box_poly([0.0, 0.0, -hz + back_d * 0.5], [w, h, back_d], crease_angle_deg);
    if bev > 1e-5 {
        crate::bevel::apply_bevel_poly(&mut back, bev * 0.65, 1, 35.0);
    }
    append_poly(&mut combined, &back);

    let bar_depth = rec.max(0.004);
    let bar_zc = z_rec + bar_depth * 0.5;
    let rails = [
        ([0.0, hy - brd * 0.5, bar_zc], [w, brd, bar_depth]),
        ([0.0, -hy + brd * 0.5, bar_zc], [w, brd, bar_depth]),
        ([-hx + brd * 0.5, 0.0, bar_zc], [brd, ih, bar_depth]),
        ([hx - brd * 0.5, 0.0, bar_zc], [brd, ih, bar_depth]),
    ];
    for (ctr, sz) in rails {
        let mut bar = push_box_poly(ctr, sz, crease_angle_deg);
        if bev > 1e-5 {
            crate::bevel::apply_bevel_poly(&mut bar, bev * 0.6, 1, 35.0);
        }
        append_poly(&mut combined, &bar);
    }

    let louver_cnt = louvers.min(16);
    if louver_cnt > 0 {
        let slat_h = (ih / (louver_cnt as f32 * 2.2)).clamp(0.004, 0.04);
        let slat_d = (rec * 0.65).max(0.005);
        for k in 0..louver_cnt {
            let frac = (k as f32 + 1.0) / (louver_cnt as f32 + 1.0);
            let y = -iy + ih * frac;
            let slat = push_box_poly([0.0, y, z_rec + slat_d * 0.45], [iw * 0.96, slat_h, slat_d], crease_angle_deg);
            append_poly(&mut combined, &slat);
        }
    }

    combined.crease_angle_deg = Some(crease_angle_deg);
    combined
}

fn rotate_poly_x_plus90(poly: &mut PolyMesh3D) {
    for p in &mut poly.positions {
        *p = [p[0], -p[2], p[1]];
    }
}

pub fn build_optic_lens_poly(
    outer_radius: f32,
    housing_depth: f32,
    bevel: f32,
    lens_bulge: f32,
    recess: f32,
    sides: u32,
    part_mode: OpticPartMode,
) -> PolyMesh3D {
    let r = outer_radius.abs().max(0.015);
    let d = housing_depth.abs().max(0.015);
    let r_in = (r * 0.72).max(0.006);
    let bev = bevel.max(0.0).min((r - r_in) * 0.4).min(d * 0.25);
    let rec = recess.max(0.0).min(d * 0.65);
    let bulge = lens_bulge.max(0.004);
    let segs = sides.clamp(12, 64);

    match part_mode {
        OpticPartMode::Housing => {
            let mut ring = build_bevel_cylinder_poly(r, r, d, r_in, bev, 2, segs, 360.0, 38.0);
            rotate_poly_x_plus90(&mut ring);
            let back_h = (d - rec).max(d * 0.28);
            let mut backing = build_bevel_cylinder_poly(
                r * 0.96,
                r * 0.96,
                back_h,
                0.0,
                bev * 0.5,
                1,
                segs,
                360.0,
                38.0,
            );
            rotate_poly_x_plus90(&mut backing);
            let dz = -d * 0.5 + back_h * 0.5;
            for p in &mut backing.positions {
                p[2] += dz;
            }
            append_poly(&mut ring, &backing);
            ring.crease_angle_deg = Some(38.0);
            ring
        }
        OpticPartMode::Lens => {
            let lr = (r_in * 0.99).max(0.005);
            let z_base = d * 0.5 - rec;
            let rings = 8u32;
            let mut positions: Vec<[f32; 3]> = Vec::new();
            let mut faces: Vec<Vec<u32>> = Vec::new();

            positions.push([0.0, 0.0, z_base + bulge]);
            for ri in 1..=rings {
                let t = ri as f32 / rings as f32;
                let phi = t * FRAC_PI_2;
                let rad = lr * phi.sin();
                let z = z_base + bulge * phi.cos();
                for s in 0..segs {
                    let theta = (s as f32 / segs as f32) * TAU;
                    positions.push([rad * theta.cos(), rad * theta.sin(), z]);
                }
            }
            let back_center = positions.len() as u32;
            positions.push([0.0, 0.0, z_base - d * 0.12]);

            for s in 0..segs {
                let ns = (s + 1) % segs;
                faces.push(vec![0, 1 + s, 1 + ns]);
            }
            for ri in 0..(rings - 1) {
                let low = 1 + ri * segs;
                let high = low + segs;
                for s in 0..segs {
                    let ns = (s + 1) % segs;
                    faces.push(vec![low + s, high + s, high + ns, low + ns]);
                }
            }
            let rim = 1 + (rings - 1) * segs;
            for s in 0..segs {
                let ns = (s + 1) % segs;
                faces.push(vec![rim + s, back_center, rim + ns]);
            }

            PolyMesh3D {
                positions,
                faces,
                creases: Vec::new(),
                crease_angle_deg: Some(180.0),
            }
        }
        OpticPartMode::GlowRing => {
            let r_outer = (r_in * 0.98).max(0.006);
            let r_inner = (r_in * 0.78).max(0.003);
            let thick = (d * 0.18).max(0.006);
            let mut glow =
                build_bevel_cylinder_poly(r_outer, r_outer, thick, r_inner, thick * 0.25, 1, segs, 360.0, 60.0);
            rotate_poly_x_plus90(&mut glow);
            let z_off = d * 0.5 - rec + thick * 0.2;
            for p in &mut glow.positions {
                p[2] += z_off;
            }
            glow
        }
    }
}

pub fn build_bevel_box(size: [f32; 3], bevel: f32, segments: u32, taper_top: [f32; 2]) -> RawMesh3D {
    let poly = build_bevel_box_poly(size, bevel, segments, taper_top, 42.0);
    poly_to_raw(&poly, 42.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_nets::signed_volume;

    fn assert_watertight_poly(mut poly: PolyMesh3D, min_vol: f32, label: &str) {
        poly.crease_angle_deg = Some(180.0);
        let smooth = poly_to_raw(&poly, 180.0);
        assert_eq!(crate::boundary_edge_count(&smooth.indices), 0, "{label} not watertight");
        let vol = signed_volume(&smooth);
        assert!(vol > min_vol, "{label} volume {vol} <= {min_vol}");
    }

    #[test]
    fn hard_surface_builders_are_watertight_and_positive_volume() {
        for segs in [1, 2, 4] {
            assert_watertight_poly(
                build_bevel_box_poly([1.0, 0.6, 0.8], 0.08, segs, [0.85, 0.9], 42.0),
                0.25,
                "bevel_box",
            );
        }

        assert_watertight_poly(
            build_bevel_cylinder_poly(0.4, 0.35, 0.8, 0.0, 0.04, 2, 24, 360.0, 42.0),
            0.2,
            "solid_cyl",
        );

        assert_watertight_poly(
            build_bevel_cylinder_poly(0.4, 0.4, 0.3, 0.28, 0.02, 2, 24, 360.0, 42.0),
            0.04,
            "hollow_cyl",
        );

        assert_watertight_poly(
            build_panel_frame_poly(0.8, 0.5, 0.12, 0.06, 0.04, 0.015, 3, 42.0),
            0.01,
            "panel_frame",
        );

        for mode in [OpticPartMode::Housing, OpticPartMode::Lens, OpticPartMode::GlowRing] {
            assert_watertight_poly(
                build_optic_lens_poly(0.25, 0.14, 0.02, 0.06, 0.03, 24, mode),
                0.0005,
                "optic_lens",
            );
        }
    }
}
