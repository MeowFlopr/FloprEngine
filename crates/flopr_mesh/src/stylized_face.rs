use crate::builders::{LoftProfile, build_loft_poly};
use crate::subd::{PolyMesh3D, subdivide_poly};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EyePartMode {
    #[default]
    #[serde(alias = "sclera", alias = "white")]
    Sclera,
    #[serde(alias = "iris", alias = "pupil")]
    Iris,
    #[serde(alias = "highlight", alias = "glint")]
    Highlight,
    #[serde(alias = "eyelid", alias = "lid")]
    Eyelid,
    #[serde(alias = "lash", alias = "eyelash", alias = "lashes")]
    Lash,
    #[serde(alias = "brow", alias = "eyebrow", alias = "brows")]
    Brow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EyeShape {
    #[default]
    #[serde(alias = "wide_oval", alias = "oval")]
    WideOval,
    #[serde(alias = "round", alias = "circle")]
    Round,
    #[serde(alias = "almond")]
    Almond,
    #[serde(alias = "half_lidded", alias = "sleepy")]
    HalfLidded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MuzzlePartMode {
    #[default]
    #[serde(alias = "mouth_line", alias = "mouth", alias = "line")]
    MouthLine,
    #[serde(alias = "puff", alias = "cheek_puff", alias = "muzzle")]
    Puff,
    #[serde(alias = "nose")]
    Nose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MouthStyle {
    #[default]
    #[serde(alias = "cat_w", alias = "cat", alias = "w", alias = "colon_three")]
    CatW,
    #[serde(alias = "smile", alias = "u")]
    Smile,
    #[serde(alias = "open_smile", alias = "happy")]
    OpenSmile,
    #[serde(alias = "smirk")]
    Smirk,
    #[serde(alias = "flat", alias = "neutral")]
    Flat,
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

fn apply_skull_wrap(p: [f32; 3], wrap_curve: f32) -> [f32; 3] {
    if wrap_curve.abs() < 1e-6 {
        return p;
    }
    let bend = wrap_curve * (p[0] * p[0] + 0.25 * p[1] * p[1]);
    [p[0], p[1], p[2] - bend]
}

fn build_ellipsoid_poly(
    center: [f32; 3],
    radii: [f32; 3],
    tilt_deg: f32,
    wrap_curve: f32,
    sides: u32,
    rings: u32,
) -> PolyMesh3D {
    let sides = sides.clamp(8, 32).next_multiple_of(4);
    let rings = rings.clamp(4, 16);
    let rx = radii[0].abs().max(0.002);
    let ry = radii[1].abs().max(0.002);
    let rz = radii[2].abs().max(0.002);
    let (ts, tc) = tilt_deg.to_radians().sin_cos();

    let mut positions = Vec::with_capacity(((rings - 1) * sides + 2) as usize);
    let push_pt = |lx: f32, ly: f32, lz: f32, out: &mut Vec<[f32; 3]>| {
        let rxp = lx * tc - ly * ts;
        let ryp = lx * ts + ly * tc;
        let wp = [center[0] + rxp, center[1] + ryp, center[2] + lz];
        out.push(apply_skull_wrap(wp, wrap_curve));
    };

    push_pt(0.0, -ry, 0.0, &mut positions);
    for r in 1..rings {
        let t = r as f32 / rings as f32;
        let phi = (t - 0.5) * PI;
        let v = phi.sin();
        let c = phi.cos();
        for s in 0..sides {
            let theta = (s as f32 / sides as f32) * TAU;
            let (sn, cs) = theta.sin_cos();
            push_pt(rx * c * cs, ry * v, rz * c * sn, &mut positions);
        }
    }
    let top = positions.len() as u32;
    push_pt(0.0, ry, 0.0, &mut positions);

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
        faces.push(vec![top_ring + s, top, top_ring + next]);
    }

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

fn sclera_front_z(lx: f32, ly: f32, rx: f32, ry: f32, rz: f32) -> f32 {
    let q = (lx / rx).powi(2) + (ly / ry).powi(2);
    rz * (1.0 - q).max(0.0).sqrt()
}

fn build_curved_eye_patch(
    eye_center_x: f32,
    sclera_radii: [f32; 3],
    patch_offset: [f32; 2],
    patch_radii: [f32; 2],
    protrude: f32,
    embed: f32,
    tilt_deg: f32,
    wrap_curve: f32,
    sides: u32,
    rings: u32,
) -> PolyMesh3D {
    let sides = sides.clamp(8, 32).next_multiple_of(4);
    let rings = rings.clamp(3, 12);
    let prx = patch_radii[0].abs().max(0.002);
    let pry = patch_radii[1].abs().max(0.002);
    let (ts, tc) = tilt_deg.to_radians().sin_cos();

    let project_front = |u: f32, v: f32| -> [f32; 3] {
        let lx = patch_offset[0] + u * prx;
        let ly = patch_offset[1] + v * pry;
        let rxp = lx * tc - ly * ts;
        let ryp = lx * ts + ly * tc;
        let zs = sclera_front_z(
            lx,
            ly,
            sclera_radii[0],
            sclera_radii[1],
            sclera_radii[2],
        );
        let r2 = (u * u + v * v).clamp(0.0, 1.0);
        let bulge = (1.0 - r2).sqrt();
        let z = zs - embed * (1.0 - bulge) + protrude * bulge;
        apply_skull_wrap([eye_center_x + rxp, ryp, z], wrap_curve)
    };

    let project_back = |u: f32, v: f32| -> [f32; 3] {
        let lx = patch_offset[0] + u * prx * 0.92;
        let ly = patch_offset[1] + v * pry * 0.92;
        let rxp = lx * tc - ly * ts;
        let ryp = lx * ts + ly * tc;
        let zs = sclera_front_z(
            lx,
            ly,
            sclera_radii[0],
            sclera_radii[1],
            sclera_radii[2],
        );
        apply_skull_wrap([eye_center_x + rxp, ryp, zs - embed * 1.4], wrap_curve)
    };

    let mut positions = Vec::new();
    let mut faces = Vec::new();

    let front_pole = 0u32;
    positions.push(project_front(0.0, 0.0));
    for r in 1..=rings {
        let rad = r as f32 / rings as f32;
        for s in 0..sides {
            let a = (s as f32 / sides as f32) * TAU;
            positions.push(project_front(rad * a.cos(), rad * a.sin()));
        }
    }
    let back_ring_start = positions.len() as u32;
    for s in 0..sides {
        let a = (s as f32 / sides as f32) * TAU;
        positions.push(project_back(a.cos(), a.sin()));
    }
    let back_pole = positions.len() as u32;
    positions.push(project_back(0.0, 0.0));

    for s in 0..sides {
        let ns = (s + 1) % sides;
        faces.push(vec![front_pole, 1 + s, 1 + ns]);
    }
    for r in 0..(rings - 1) {
        let r0 = 1 + r * sides;
        let r1 = r0 + sides;
        for s in 0..sides {
            let ns = (s + 1) % sides;
            faces.push(vec![r0 + s, r1 + s, r1 + ns, r0 + ns]);
        }
    }
    let rim_ring = 1 + (rings - 1) * sides;
    for s in 0..sides {
        let ns = (s + 1) % sides;
        faces.push(vec![
            rim_ring + s,
            back_ring_start + s,
            back_ring_start + ns,
            rim_ring + ns,
        ]);
        faces.push(vec![back_ring_start + s, back_pole, back_ring_start + ns]);
    }

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

fn build_eyelid_hood(
    eye_center_x: f32,
    sclera_radii: [f32; 3],
    cover_frac: f32,
    thickness: f32,
    tilt_deg: f32,
    wrap_curve: f32,
    sides: u32,
) -> PolyMesh3D {
    let cover = cover_frac.clamp(0.12, 0.72);
    let cols = sides.clamp(8, 24);
    let rows = 4u32;
    let th = thickness.abs().max(0.004);
    let y_bot = sclera_radii[1] * (1.0 - 2.0 * cover);
    let y_top = sclera_radii[1] * 1.04;
    let (ts, tc) = tilt_deg.to_radians().sin_cos();

    let sample_lid = |u: f32, v: f32, off: f32| -> [f32; 3] {
        let ly = y_bot + (y_top - y_bot) * v;
        let ny = (ly / sclera_radii[1]).clamp(-0.98, 0.98);
        let max_x = sclera_radii[0] * (1.0 - ny * ny).max(0.04).sqrt() * 1.06;
        let lx = u * max_x;
        let zs = sclera_front_z(
            lx * 0.96,
            ly * 0.96,
            sclera_radii[0] * 1.04,
            sclera_radii[1] * 1.04,
            sclera_radii[2] * 1.04,
        );
        let rxp = lx * tc - ly * ts;
        let ryp = lx * ts + ly * tc;
        apply_skull_wrap([eye_center_x + rxp, ryp, zs + off], wrap_curve)
    };

    let mut positions = Vec::new();
    let mut faces = Vec::new();
    let stride = cols + 1;
    for r in 0..=rows {
        let v = r as f32 / rows as f32;
        for c in 0..=cols {
            let u = (c as f32 / cols as f32) * 2.0 - 1.0;
            positions.push(sample_lid(u, v, th));
        }
    }
    let inner_base = positions.len() as u32;
    for r in 0..=rows {
        let v = r as f32 / rows as f32;
        for c in 0..=cols {
            let u = (c as f32 / cols as f32) * 2.0 - 1.0;
            positions.push(sample_lid(u, v, -0.002));
        }
    }
    for r in 0..rows {
        for c in 0..cols {
            let a = r * stride + c;
            let b = a + 1;
            let d = (r + 1) * stride + c;
            let cc = d + 1;
            faces.push(vec![a, b, cc, d]);
            let ia = inner_base + a;
            let ib = inner_base + b;
            let ic = inner_base + cc;
            let id = inner_base + d;
            faces.push(vec![ia, id, ic, ib]);
        }
    }
    for c in 0..cols {
        faces.push(vec![
            inner_base + c,
            inner_base + c + 1,
            c + 1,
            c,
        ]);
        let top_o = rows * stride;
        let top_i = inner_base + top_o;
        faces.push(vec![
            top_o + c,
            top_o + c + 1,
            top_i + c + 1,
            top_i + c,
        ]);
    }
    for r in 0..rows {
        let l0 = r * stride;
        let l1 = (r + 1) * stride;
        faces.push(vec![inner_base + l1, inner_base + l0, l0, l1]);
        let r0 = r * stride + cols;
        let r1 = (r + 1) * stride + cols;
        faces.push(vec![r0, inner_base + r0, inner_base + r1, r1]);
    }

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

fn build_eye_lash_arc(
    eye_center_x: f32,
    sclera_radii: [f32; 3],
    tilt_deg: f32,
    wrap_curve: f32,
    stroke: f32,
) -> PolyMesh3D {
    let (ts, tc) = tilt_deg.to_radians().sin_cos();
    let pts = 5usize;
    let mut spine = Vec::with_capacity(pts);
    let mut radii = Vec::with_capacity(pts);
    for i in 0..pts {
        let frac = i as f32 / (pts - 1) as f32;
        let ang = PI * (0.12 + 0.76 * frac);
        let lx = sclera_radii[0] * 1.03 * ang.cos();
        let ly = sclera_radii[1] * 0.96 * ang.sin();
        let rxp = lx * tc - ly * ts;
        let ryp = lx * ts + ly * tc;
        let zs = sclera_front_z(
            lx * 0.95,
            ly * 0.95,
            sclera_radii[0] * 1.04,
            sclera_radii[1] * 1.04,
            sclera_radii[2] * 1.04,
        ) + stroke * 0.65;
        spine.push(apply_skull_wrap([eye_center_x + rxp, ryp, zs], wrap_curve));
        let taper = (frac * PI).sin().powf(0.45).max(0.28);
        radii.push(stroke * taper);
    }
    build_loft_poly(&spine, &radii, 6, true, false, &LoftProfile::Circle, &[], &[], 0)
}

fn build_eye_brow_arc(
    eye_center_x: f32,
    sclera_radii: [f32; 3],
    brow_height: f32,
    brow_tilt_deg: f32,
    wrap_curve: f32,
    stroke: f32,
) -> PolyMesh3D {
    let (ts, tc) = brow_tilt_deg.to_radians().sin_cos();
    let hw = sclera_radii[0] * 0.92;
    let cy = sclera_radii[1] * brow_height.clamp(0.95, 1.85);
    let pts = 5usize;
    let mut spine = Vec::with_capacity(pts);
    let mut radii = Vec::with_capacity(pts);
    for i in 0..pts {
        let frac = i as f32 / (pts - 1) as f32;
        let u = frac * 2.0 - 1.0;
        let lx = u * hw;
        let ly = (1.0 - u * u) * sclera_radii[1] * 0.16;
        let rxp = lx * tc - ly * ts;
        let ryp = cy + lx * ts + ly * tc;
        let z = sclera_radii[2] * 0.65;
        spine.push(apply_skull_wrap([eye_center_x + rxp, ryp, z], wrap_curve));
        radii.push(stroke * (0.45 + 0.55 * (frac * PI).sin()));
    }
    build_loft_poly(&spine, &radii, 6, true, false, &LoftProfile::Circle, &[], &[], 0)
}

#[allow(clippy::too_many_arguments)]
pub fn build_eye_pair_poly(
    spacing: f32,
    eye_width: f32,
    eye_height: f32,
    eye_depth: f32,
    iris_width: f32,
    iris_height: f32,
    iris_protrude: f32,
    iris_offset: [f32; 2],
    eyelid_cover: f32,
    tilt_deg: f32,
    wrap_curve: f32,
    part_mode: EyePartMode,
    sides: u32,
    rings: u32,
    subdivisions: u32,
    eye_shape: EyeShape,
    brow_angle_deg: f32,
    brow_height: f32,
) -> PolyMesh3D {
    let half_sep = spacing.abs() * 0.5;
    let (w_scale, h_scale, auto_tilt, auto_lid) = match eye_shape {
        EyeShape::WideOval => (1.0, 1.0, 0.0, 0.0),
        EyeShape::Round => (0.86, 1.08, 0.0, 0.0),
        EyeShape::Almond => (1.06, 0.82, 6.0, 0.08),
        EyeShape::HalfLidded => (1.0, 0.90, 0.0, 0.42),
    };
    let s_radii = [
        eye_width.abs().max(0.02) * 0.5 * w_scale,
        eye_height.abs().max(0.02) * 0.5 * h_scale,
        eye_depth.abs().max(0.008),
    ];
    let i_radii = [
        iris_width.abs().max(0.006) * 0.5,
        iris_height.abs().max(0.008) * 0.5,
    ];
    let prot = iris_protrude.abs().max(0.003);
    let eff_tilt = tilt_deg + auto_tilt;
    let eff_lid = eyelid_cover.max(auto_lid);

    let mut combined = PolyMesh3D::default();
    for &sign in &[1.0_f32, -1.0_f32] {
        let cx = sign * half_sep;
        let eye_tilt = sign * eff_tilt;
        let part_poly = match part_mode {
            EyePartMode::Sclera => {
                build_ellipsoid_poly([cx, 0.0, 0.0], s_radii, eye_tilt, wrap_curve, sides, rings)
            }
            EyePartMode::Iris => build_curved_eye_patch(
                cx,
                s_radii,
                [-sign * iris_offset[0], iris_offset[1]],
                i_radii,
                prot,
                0.004,
                eye_tilt,
                wrap_curve,
                sides,
                (rings / 2).max(3),
            ),
            EyePartMode::Highlight => {
                let mut h1 = build_curved_eye_patch(
                    cx,
                    s_radii,
                    [
                        -sign * iris_offset[0] + i_radii[0] * 0.40,
                        iris_offset[1] + i_radii[1] * 0.36,
                    ],
                    [(i_radii[0] * 0.32).max(0.0035), (i_radii[1] * 0.23).max(0.0035)],
                    prot + 0.004,
                    0.002,
                    eye_tilt,
                    wrap_curve,
                    10,
                    3,
                );
                let h2 = build_curved_eye_patch(
                    cx,
                    s_radii,
                    [
                        -sign * iris_offset[0] - i_radii[0] * 0.32,
                        iris_offset[1] - i_radii[1] * 0.34,
                    ],
                    [(i_radii[0] * 0.16).max(0.0022), (i_radii[1] * 0.14).max(0.0022)],
                    prot + 0.0038,
                    0.002,
                    eye_tilt,
                    wrap_curve,
                    8,
                    2,
                );
                append_poly(&mut h1, &h2);
                h1
            }
            EyePartMode::Eyelid => build_eyelid_hood(
                cx,
                s_radii,
                eff_lid,
                0.008,
                eye_tilt,
                wrap_curve,
                sides,
            ),
            EyePartMode::Lash => build_eye_lash_arc(
                cx,
                s_radii,
                eye_tilt,
                wrap_curve,
                (s_radii[1] * 0.11).clamp(0.003, 0.012),
            ),
            EyePartMode::Brow => build_eye_brow_arc(
                cx,
                s_radii,
                brow_height,
                sign * brow_angle_deg,
                wrap_curve,
                (s_radii[1] * 0.10).clamp(0.0028, 0.011),
            ),
        };
        append_poly(&mut combined, &part_poly);
    }

    subdivide_poly(&mut combined, subdivisions.min(2));
    combined
}

#[allow(clippy::too_many_arguments)]
pub fn build_ear_tuft_poly(
    width: f32,
    height: f32,
    depth: f32,
    curve_back: f32,
    tufts: u32,
    jag_depth: f32,
    subdivisions: u32,
) -> PolyMesh3D {
    let hw = width.abs().max(0.02) * 0.5;
    let h = height.abs().max(0.02);
    let hd = depth.abs().max(0.008) * 0.5;
    let count = tufts.clamp(2, 6) as usize;
    let jag = jag_depth.clamp(0.10, 0.65);

    let mut perim = Vec::with_capacity(count * 4 + 4);
    perim.push([0.0_f32, h * 0.04]);
    perim.push([hw * 0.86, h * 0.14]);
    perim.push([hw * 0.72, h * 0.52]);

    for k in 0..count {
        let t_tip = (k as f32 + 0.5) / count as f32;
        let x_tip = hw * (0.58 - 1.16 * t_tip);
        let y_tip = h * (0.64 + 0.22 * (t_tip * PI).sin());
        perim.push([x_tip, y_tip]);
        if k + 1 < count {
            let t_v = (k as f32 + 1.0) / count as f32;
            let x_v = hw * (0.58 - 1.16 * t_v);
            let y_v = h * ((0.64 + 0.22 * (t_v * PI).sin()) * (1.0 - jag));
            perim.push([x_v, y_v]);
        }
    }

    perim.push([-hw * 0.72, h * 0.52]);
    perim.push([-hw * 0.86, h * 0.14]);

    let m = perim.len();
    let mut center_xy = [0.0_f32; 2];
    for p in &perim {
        center_xy[0] += p[0];
        center_xy[1] += p[1];
    }
    center_xy[0] /= m as f32;
    center_xy[1] /= m as f32;

    let z_bend = |y: f32| -> f32 {
        let t = (y / h).clamp(0.0, 1.0);
        -curve_back * t * t
    };

    let mut positions = Vec::with_capacity(m * 2 + 2);
    let c_front = 0u32;
    positions.push([center_xy[0], center_xy[1], hd + z_bend(center_xy[1])]);
    let c_back = 1u32;
    positions.push([center_xy[0], center_xy[1], -hd * 0.65 + z_bend(center_xy[1])]);

    let front_ring = 2u32;
    for &[px, py] in &perim {
        let t = (py / h).clamp(0.0, 1.0);
        positions.push([px, py, hd * 0.28 * (1.0 - 0.5 * t) + z_bend(py)]);
    }
    let mid_ring = (2 + m) as u32;
    for &[px, py] in &perim {
        let mx = center_xy[0] + (px - center_xy[0]) * 0.55;
        let my = center_xy[1] + (py - center_xy[1]) * 0.55;
        let t = (my / h).clamp(0.0, 1.0);
        positions.push([mx, my, hd * (0.85 - 0.3 * t) + z_bend(my)]);
    }
    let back_ring = (2 + m * 2) as u32;
    for &[px, py] in &perim {
        let t = (py / h).clamp(0.0, 1.0);
        positions.push([px, py, -hd * 0.28 * (1.0 - 0.4 * t) + z_bend(py)]);
    }

    let mut faces = Vec::with_capacity(m * 4);
    for i in 0..m {
        let ni = (i + 1) % m;
        let iu = i as u32;
        let niu = ni as u32;
        faces.push(vec![c_front, mid_ring + iu, mid_ring + niu]);
        faces.push(vec![
            mid_ring + iu,
            front_ring + iu,
            front_ring + niu,
            mid_ring + niu,
        ]);
        faces.push(vec![
            front_ring + iu,
            back_ring + iu,
            back_ring + niu,
            front_ring + niu,
        ]);
        faces.push(vec![c_back, back_ring + niu, back_ring + iu]);
    }

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    };
    subdivide_poly(&mut poly, subdivisions.min(2));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_stylized_muzzle_poly(
    width: f32,
    height: f32,
    depth: f32,
    stroke_radius: f32,
    wrap_curve: f32,
    style: MouthStyle,
    part_mode: MuzzlePartMode,
    subdivisions: u32,
) -> PolyMesh3D {
    let w = width.abs().max(0.02);
    let h = height.abs().max(0.01);
    let d = depth.abs().max(0.005);
    let r = stroke_radius.abs().clamp(0.002, 0.025);

    match part_mode {
        MuzzlePartMode::Puff => {
            let mut combined = PolyMesh3D::default();
            let puff_r = [w * 0.30, h * 0.72, d];
            let sep = w * 0.22;
            for &sign in &[1.0_f32, -1.0_f32] {
                let lobe = build_ellipsoid_poly(
                    [sign * sep, 0.0, 0.0],
                    puff_r,
                    0.0,
                    wrap_curve,
                    12,
                    8,
                );
                append_poly(&mut combined, &lobe);
            }
            subdivide_poly(&mut combined, subdivisions.min(2));
            combined
        }
        MuzzlePartMode::Nose => {
            let mut poly = build_ellipsoid_poly(
                [0.0, h * 0.55, d * 0.4],
                [w * 0.14, h * 0.28, d * 0.7],
                0.0,
                wrap_curve,
                12,
                6,
            );
            subdivide_poly(&mut poly, subdivisions.min(2));
            poly
        }
        MuzzlePartMode::MouthLine => {
            let hw = w * 0.5;
            let raw_pts: Vec<[f32; 3]> = match style {
                MouthStyle::CatW => vec![
                    [-hw, h * 0.32, 0.0],
                    [-hw * 0.68, -h * 0.42, r * 0.4],
                    [-hw * 0.22, -h * 0.30, r * 0.65],
                    [0.0, h * 0.24, r * 0.85],
                    [hw * 0.22, -h * 0.30, r * 0.65],
                    [hw * 0.68, -h * 0.42, r * 0.4],
                    [hw, h * 0.32, 0.0],
                ],
                MouthStyle::Smile => vec![
                    [-hw, h * 0.35, 0.0],
                    [-hw * 0.5, -h * 0.35, r * 0.5],
                    [0.0, -h * 0.55, r * 0.75],
                    [hw * 0.5, -h * 0.35, r * 0.5],
                    [hw, h * 0.35, 0.0],
                ],
                MouthStyle::OpenSmile => vec![
                    [-hw, h * 0.42, 0.0],
                    [-hw * 0.62, -h * 0.55, r * 0.45],
                    [0.0, -h * 0.85, r * 0.75],
                    [hw * 0.62, -h * 0.55, r * 0.45],
                    [hw, h * 0.42, 0.0],
                ],
                MouthStyle::Smirk => vec![
                    [-hw * 0.85, -h * 0.05, 0.0],
                    [-hw * 0.2, -h * 0.22, r * 0.55],
                    [hw * 0.45, -h * 0.05, r * 0.65],
                    [hw, h * 0.42, r * 0.2],
                ],
                MouthStyle::Flat => vec![
                    [-hw, 0.0, 0.0],
                    [0.0, 0.0, r * 0.65],
                    [hw, 0.0, 0.0],
                ],
            };
            let spine: Vec<[f32; 3]> = raw_pts
                .into_iter()
                .map(|p| apply_skull_wrap([p[0], p[1], p[2] + d * 0.45], wrap_curve))
                .collect();
            let n = spine.len();
            let mut radii = vec![r; n];
            radii[0] = r * 0.28;
            radii[n - 1] = r * 0.28;
            build_loft_poly(
                &spine,
                &radii,
                6,
                true,
                false,
                &LoftProfile::Circle,
                &[],
                &[],
                subdivisions.min(1),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subd::poly_to_raw;
    use crate::surface_nets::signed_volume;

    #[test]
    fn stylized_face_builders_produce_positive_volume_and_non_zfighting_offsets() {
        for mode in [
            EyePartMode::Sclera,
            EyePartMode::Iris,
            EyePartMode::Highlight,
            EyePartMode::Eyelid,
            EyePartMode::Lash,
            EyePartMode::Brow,
        ] {
            let poly = build_eye_pair_poly(
                0.20, 0.19, 0.14, 0.045, 0.042, 0.11, 0.008, [0.0, 0.0], 0.30, 0.0, 0.8, mode,
                16, 8, 1, EyeShape::WideOval, 6.0, 1.28,
            );
            let raw = poly_to_raw(&poly, 180.0);
            assert!(signed_volume(&raw) > 1e-6, "eye mode {mode:?} bad vol");
        }

        let sclera = poly_to_raw(
            &build_eye_pair_poly(
                0.20, 0.19, 0.14, 0.045, 0.042, 0.11, 0.008, [0.0, 0.0], 0.30, 0.0, 0.0,
                EyePartMode::Sclera, 16, 8, 0, EyeShape::WideOval, 6.0, 1.28,
            ),
            180.0,
        );
        let iris = poly_to_raw(
            &build_eye_pair_poly(
                0.20, 0.19, 0.14, 0.045, 0.042, 0.11, 0.008, [0.0, 0.0], 0.30, 0.0, 0.0,
                EyePartMode::Iris, 16, 8, 0, EyeShape::WideOval, 6.0, 1.28,
            ),
            180.0,
        );
        let max_sclera_z = sclera.positions.iter().map(|p| p[2]).fold(0.0_f32, f32::max);
        let max_iris_z = iris.positions.iter().map(|p| p[2]).fold(0.0_f32, f32::max);
        assert!(max_iris_z > max_sclera_z + 0.005);

        let tuft = poly_to_raw(&build_ear_tuft_poly(0.14, 0.16, 0.05, 0.015, 3, 0.38, 1), 180.0);
        assert!(signed_volume(&tuft) > 1e-5);

        for m in [
            MuzzlePartMode::Puff,
            MuzzlePartMode::MouthLine,
            MuzzlePartMode::Nose,
        ] {
            let muzzle = poly_to_raw(
                &build_stylized_muzzle_poly(0.08, 0.024, 0.014, 0.0045, 0.8, MouthStyle::CatW, m, 1),
                180.0,
            );
            assert!(signed_volume(&muzzle) > 1e-7, "muzzle mode {m:?} bad vol");
        }
    }
}
