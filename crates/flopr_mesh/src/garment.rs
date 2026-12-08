use crate::builders::{LoftProfile, build_loft_poly};
use crate::hard_surface::build_bevel_box_poly;
use crate::humanoid::HumanoidMetrics;
use crate::section_loft::{BodySection, build_section_loft_poly};
use crate::subd::{PolyMesh3D, apply_solidify_poly, poly_to_raw, subdivide_poly};
use crate::surface_nets::RawMesh3D;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BootSide {
    #[default]
    #[serde(alias = "both")]
    Both,
    #[serde(alias = "left")]
    Left,
    #[serde(alias = "right")]
    Right,
}

fn default_sleeve_len() -> f32 { 0.42 }
fn default_sleeve_flare() -> f32 { 1.15 }
fn default_collar_h() -> f32 { 0.03 }
fn default_hem_flare() -> f32 { 1.08 }
fn default_ease() -> f32 { 0.014 }
fn default_thick() -> f32 { 0.012 }
fn default_pants_len() -> f32 { 0.94 }
fn default_boot_h() -> f32 { 0.24 }
fn default_sole_thick() -> f32 { 0.028 }
fn default_toe_round() -> f32 { 0.85 }
fn default_cape_len() -> f32 { 0.72 }
fn default_cape_top_w() -> f32 { 0.34 }
fn default_cape_bot_w() -> f32 { 0.56 }
fn default_cape_drape() -> f32 { 0.14 }
fn default_cape_folds() -> u32 { 5 }
fn default_belt_rx() -> f32 { 0.16 }
fn default_belt_rz() -> f32 { 0.12 }
fn default_belt_h() -> f32 { 0.055 }
fn default_buckle_w() -> f32 { 0.075 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GarmentKind {
    #[serde(alias = "top", alias = "shirt", alias = "sweater", alias = "jacket")]
    Top {
        #[serde(default = "default_sleeve_len")]
        sleeve_length: f32,
        #[serde(default = "default_sleeve_flare")]
        sleeve_flare: f32,
        #[serde(default = "default_collar_h")]
        collar_height: f32,
        #[serde(default = "default_hem_flare")]
        hem_flare: f32,
        #[serde(default = "default_ease")]
        ease: f32,
        #[serde(default = "default_thick")]
        thickness: f32,
    },
    #[serde(alias = "pants", alias = "trousers", alias = "shorts")]
    Pants {
        #[serde(default = "default_pants_len")]
        length: f32,
        #[serde(default = "default_ease")]
        thigh_ease: f32,
        #[serde(default = "default_hem_flare")]
        hem_flare: f32,
        #[serde(default = "default_collar_h")]
        cuff_height: f32,
        #[serde(default = "default_thick")]
        thickness: f32,
    },
    #[serde(alias = "boot", alias = "boots", alias = "shoe", alias = "shoes")]
    Boot {
        #[serde(default = "default_boot_h")]
        height: f32,
        #[serde(default = "default_sole_thick")]
        sole_thickness: f32,
        #[serde(default = "default_toe_round")]
        toe_roundness: f32,
        #[serde(default = "default_collar_h")]
        cuff_height: f32,
        #[serde(default = "default_sleeve_flare")]
        cuff_flare: f32,
        #[serde(default)]
        heel_height: f32,
        #[serde(default)]
        side: BootSide,
    },
    #[serde(alias = "cape", alias = "cloak")]
    Cape {
        #[serde(default = "default_cape_len")]
        length: f32,
        #[serde(default = "default_cape_top_w")]
        top_width: f32,
        #[serde(default = "default_cape_bot_w")]
        bottom_width: f32,
        #[serde(default = "default_cape_drape")]
        drape_curve: f32,
        #[serde(default = "default_cape_folds")]
        folds: u32,
        #[serde(default = "default_thick")]
        thickness: f32,
    },
    #[serde(alias = "belt")]
    Belt {
        #[serde(default = "default_belt_rx")]
        radius_x: f32,
        #[serde(default = "default_belt_rz")]
        radius_z: f32,
        #[serde(default = "default_belt_h")]
        height: f32,
        #[serde(default = "default_thick")]
        thickness: f32,
        #[serde(default = "default_buckle_w")]
        buckle_width: f32,
    },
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

fn mirror_poly_x(poly: &mut PolyMesh3D) {
    for p in &mut poly.positions {
        p[0] = -p[0];
    }
    for f in &mut poly.faces {
        f.reverse();
    }
}

fn build_open_section_tube(sections: &[BodySection], sides: u32, thickness: f32) -> PolyMesh3D {
    let mut poly = build_section_loft_poly(sections, sides, 0);
    if poly.faces.len() >= 2 {
        poly.faces.remove(0);
        poly.faces.pop();
    }
    if thickness.abs() > 1e-4 {
        apply_solidify_poly(&mut poly, thickness, 0.35);
    }
    poly
}

fn build_top_garment(
    m: &HumanoidMetrics,
    sleeve_length: f32,
    sleeve_flare: f32,
    collar_height: f32,
    hem_flare: f32,
    ease: f32,
    thickness: f32,
    sub: u32,
) -> PolyMesh3D {
    let e = ease.clamp(0.004, 0.08);
    let th = thickness.clamp(0.004, 0.04);
    let mut sections = m.torso_sections(e);
    if let Some(first) = sections.first_mut() {
        let f = hem_flare.clamp(0.75, 1.8);
        first.half_width *= f;
        first.front *= f;
        first.back *= f;
    }
    if let Some(second) = sections.get_mut(1) {
        let f2 = 1.0 + (hem_flare.clamp(0.75, 1.8) - 1.0) * 0.45;
        second.half_width *= f2;
        second.front *= f2;
        second.back *= f2;
    }
    if collar_height > 0.002 {
        let top_y = m.neck_y + collar_height.clamp(0.005, 0.12);
        sections.push(BodySection {
            y: top_y,
            half_width: m.neck_r * 1.18 + e * 0.6,
            front: m.neck_r * 1.14 + e * 0.6,
            back: m.neck_r * 1.14 + e * 0.6,
            center_xz: [0.0, 0.0],
            exponent: 2.0,
        });
    }

    let mut combined = build_open_section_tube(&sections, 14, th);
    let sl = sleeve_length.clamp(0.0, 0.98);
    if sl > 0.04 {
        let sh_root = m.shoulder_l - glam::Vec3::new(m.arm_r[0] * 1.25, m.arm_r[0] * 0.12, 0.0);
        let mid_end = if sl <= 0.48 {
            m.shoulder_l.lerp(m.elbow_l, sl / 0.48)
        } else {
            m.elbow_l.lerp(m.wrist_l, (sl - 0.48) / 0.50)
        };
        let mut spine = vec![sh_root.to_array(), m.shoulder_l.to_array()];
        let mut radii = vec![m.arm_r[0] * 1.18 + e, m.arm_r[0] * 1.05 + e];
        if sl > 0.48 {
            spine.push(m.elbow_l.to_array());
            radii.push(m.arm_r[1] + e);
        }
        spine.push(mid_end.to_array());
        let cuff_r = (if sl <= 0.48 {
            m.arm_r[0] * (1.0 - sl * 0.35)
        } else {
            m.arm_r[1].max(m.arm_r[2])
        } + e)
            * sleeve_flare.clamp(0.8, 1.8);
        radii.push(cuff_r);

        let mut sleeve_l = build_loft_poly(
            &spine,
            &radii,
            10,
            true,
            true,
            &LoftProfile::Circle,
            &[],
            &[],
            0,
        );
        apply_solidify_poly(&mut sleeve_l, th * 0.85, 0.3);
        let mut sleeve_r = sleeve_l.clone();
        mirror_poly_x(&mut sleeve_r);
        append_poly(&mut combined, &sleeve_l);
        append_poly(&mut combined, &sleeve_r);
    }

    subdivide_poly(&mut combined, sub.min(2));
    combined.crease_angle_deg = Some(180.0);
    combined
}

fn build_pants_garment(
    m: &HumanoidMetrics,
    length: f32,
    thigh_ease: f32,
    hem_flare: f32,
    cuff_height: f32,
    thickness: f32,
    sub: u32,
) -> PolyMesh3D {
    let e = thigh_ease.clamp(0.004, 0.08);
    let th = thickness.clamp(0.004, 0.04);
    let len = length.clamp(0.18, 1.0);
    let mut combined = PolyMesh3D {
        positions: Vec::new(),
        faces: Vec::new(),
        creases: Vec::new(),
        crease_angle_deg: Some(180.0),
    };

    let torso_span = (m.neck_y - m.pelvis_y).max(0.08);
    let brief_sections = vec![
        BodySection {
            y: m.hip_y.min(m.pelvis_y - torso_span * 0.22),
            half_width: m.torso_rx[0] * 0.98 + e,
            front: m.torso_front[0] * 0.95 + e,
            back: m.torso_back[0] * 0.96 + e,
            center_xz: [0.0, 0.0],
            exponent: 2.2,
        },
        BodySection {
            y: m.pelvis_y,
            half_width: m.torso_rx[0] + e,
            front: m.torso_front[0] + e,
            back: m.torso_back[0] + e,
            center_xz: [0.0, 0.0],
            exponent: 2.2,
        },
        BodySection {
            y: m.waist_y,
            half_width: m.torso_rx[1] + e * 0.8,
            front: m.torso_front[1] + e * 0.8,
            back: m.torso_back[1] + e * 0.8,
            center_xz: [0.0, 0.0],
            exponent: 2.1,
        },
    ];
    let brief = build_section_loft_poly(&brief_sections, 14, 0);
    append_poly(&mut combined, &brief);

    let max_leg_r = (m.hip_x - 0.008).max(0.032);
    let hip_top = glam::Vec3::new(m.hip_l.x * 0.86, m.pelvis_y.max(m.hip_l.y + 0.04), m.hip_l.z);
    let leg_end = if len <= 0.48 {
        m.hip_l.lerp(m.knee_l, len / 0.48)
    } else {
        m.knee_l.lerp(m.ankle_l, (len - 0.48) / 0.52)
    };
    let mut spine = vec![hip_top.to_array(), m.hip_l.to_array()];
    let mut radii = vec![max_leg_r, (m.leg_r[0] + e).min(max_leg_r)];
    if len > 0.48 {
        spine.push(m.knee_l.to_array());
        radii.push((m.leg_r[1] + e).min(max_leg_r));
    }
    let end_r = if len <= 0.48 {
        let t = len / 0.48;
        m.leg_r[0] + (m.leg_r[1] - m.leg_r[0]) * t
    } else {
        let t = (len - 0.48) / 0.52;
        m.leg_r[1] + (m.leg_r[2] - m.leg_r[1]) * t
    };
    let cuff_r = ((end_r + e) * hem_flare.clamp(0.85, 1.7)).min(max_leg_r);
    if cuff_height > 0.005 {
        let pre = leg_end + glam::Vec3::new(0.0, cuff_height.min(0.08), 0.0);
        spine.push(pre.to_array());
        radii.push(cuff_r);
    }
    spine.push(leg_end.to_array());
    radii.push(cuff_r);

    let mut leg_l = build_loft_poly(&spine, &radii, 10, true, true, &LoftProfile::Circle, &[], &[], 0);
    apply_solidify_poly(&mut leg_l, th * 0.85, 0.3);
    let mut leg_r = leg_l.clone();
    mirror_poly_x(&mut leg_r);
    append_poly(&mut combined, &leg_l);
    append_poly(&mut combined, &leg_r);

    subdivide_poly(&mut combined, sub.min(2));
    combined.crease_angle_deg = Some(180.0);
    combined
}

#[allow(clippy::too_many_arguments)]
fn build_single_boot(
    cx: f32,
    foot_len: f32,
    foot_w: f32,
    ankle_r: f32,
    height: f32,
    sole_thickness: f32,
    toe_roundness: f32,
    cuff_height: f32,
    cuff_flare: f32,
    heel_height: f32,
) -> PolyMesh3D {
    let h = height.clamp(0.07, 0.65);
    let sole_h = sole_thickness.clamp(0.008, h * 0.35);
    let fl = foot_len.max(0.09);
    let fw = (foot_w * 1.18).max(0.036);
    let exp = (2.0 + (1.0 - toe_roundness.clamp(0.0, 1.0)) * 2.5).clamp(2.0, 4.5);
    let shaft_r = (ankle_r * 1.24).max(fw * 0.72);
    let cuff_h = cuff_height.clamp(0.0, h * 0.45);
    let heel_add = heel_height.clamp(0.0, sole_h * 0.8);

    let mut combined = PolyMesh3D {
        positions: Vec::new(),
        faces: Vec::new(),
        creases: Vec::new(),
        crease_angle_deg: Some(46.0),
    };

    let sole_sections = vec![
        BodySection {
            y: 0.0,
            half_width: fw * 1.05,
            front: fl * 0.72,
            back: fl * 0.30 + heel_add * 0.2,
            center_xz: [cx, 0.0],
            exponent: exp,
        },
        BodySection {
            y: sole_h,
            half_width: fw * 1.03,
            front: fl * 0.70,
            back: fl * 0.29,
            center_xz: [cx, 0.0],
            exponent: exp,
        },
    ];
    let sole = build_section_loft_poly(&sole_sections, 12, 0);
    append_poly(&mut combined, &sole);

    let shaft_top = (h - cuff_h * 0.5).max(sole_h + 0.03);
    let mut upper_sections = vec![
        BodySection {
            y: sole_h * 0.9,
            half_width: fw * 0.98,
            front: fl * 0.66,
            back: fl * 0.26,
            center_xz: [cx, 0.0],
            exponent: exp * 0.9,
        },
        BodySection {
            y: sole_h + (shaft_top - sole_h) * 0.32,
            half_width: fw * 0.84,
            front: fl * 0.44,
            back: fl * 0.23,
            center_xz: [cx, -fl * 0.04],
            exponent: 2.1,
        },
        BodySection {
            y: sole_h + (shaft_top - sole_h) * 0.65,
            half_width: shaft_r,
            front: shaft_r * 1.08,
            back: shaft_r * 1.02,
            center_xz: [cx, -fl * 0.06],
            exponent: 2.0,
        },
        BodySection {
            y: shaft_top,
            half_width: shaft_r * 1.05,
            front: shaft_r * 1.08,
            back: shaft_r * 1.05,
            center_xz: [cx, -fl * 0.06],
            exponent: 2.0,
        },
    ];
    if cuff_h <= 0.004 {
        upper_sections.last_mut().unwrap().half_width *= cuff_flare.clamp(0.85, 1.5);
    }
    let upper = build_section_loft_poly(&upper_sections, 12, 1);
    append_poly(&mut combined, &upper);

    if cuff_h > 0.004 {
        let cf = cuff_flare.clamp(0.9, 1.6);
        let cuff_r = shaft_r * 1.15 * cf;
        let cuff_sections = vec![
            BodySection {
                y: h - cuff_h,
                half_width: cuff_r,
                front: cuff_r,
                back: cuff_r,
                center_xz: [cx, -fl * 0.06],
                exponent: 2.0,
            },
            BodySection {
                y: h,
                half_width: cuff_r * 1.04,
                front: cuff_r * 1.04,
                back: cuff_r * 1.04,
                center_xz: [cx, -fl * 0.06],
                exponent: 2.0,
            },
        ];
        let cuff = build_section_loft_poly(&cuff_sections, 12, 1);
        append_poly(&mut combined, &cuff);
    }
    combined
}

fn build_cape_garment(
    length: f32,
    top_width: f32,
    bottom_width: f32,
    drape_curve: f32,
    folds: u32,
    thickness: f32,
    sub: u32,
) -> PolyMesh3D {
    let h = length.clamp(0.15, 2.2);
    let tw = top_width.clamp(0.1, 1.4) * 0.5;
    let bw = bottom_width.clamp(0.1, 2.0) * 0.5;
    let cols = (folds.clamp(2, 12) * 2 + 1) as usize;
    let rows = 8usize;
    let mut positions = Vec::with_capacity((rows + 1) * (cols + 1));
    for r in 0..=rows {
        let v = r as f32 / rows as f32;
        let y = -h * v;
        let hw = tw + (bw - tw) * v.powf(0.85);
        let z_drape = -drape_curve * v.powf(1.25);
        for c in 0..=cols {
            let u = (c as f32 / cols as f32) * 2.0 - 1.0;
            let fold = (u * PI * folds.max(1) as f32).cos() * 0.018 * v;
            let wrap = (1.0 - v * 0.55) * 0.04 * (1.0 - u * u);
            positions.push([u * hw, y, z_drape + fold - wrap]);
        }
    }
    let mut faces = Vec::with_capacity(rows * cols);
    let stride = (cols + 1) as u32;
    for r in 0..rows as u32 {
        for c in 0..cols as u32 {
            let a = r * stride + c;
            let b = a + 1;
            let d = (r + 1) * stride + c;
            let cc = d + 1;
            faces.push(vec![a, d, cc, b]);
        }
    }
    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: Some(180.0),
    };
    apply_solidify_poly(&mut poly, thickness.clamp(0.004, 0.04), 0.0);
    subdivide_poly(&mut poly, sub.min(2));
    poly
}

fn build_belt_garment(
    rx: f32,
    rz: f32,
    height: f32,
    thickness: f32,
    buckle_width: f32,
    sub: u32,
) -> PolyMesh3D {
    let h = height.clamp(0.015, 0.25);
    let th = thickness.clamp(0.004, 0.05);
    let rx = rx.abs().max(0.04);
    let rz = rz.abs().max(0.04);
    let sections = vec![
        BodySection {
            y: -h * 0.5,
            half_width: rx + th,
            front: rz + th,
            back: rz + th,
            center_xz: [0.0, 0.0],
            exponent: 2.2,
        },
        BodySection {
            y: h * 0.5,
            half_width: rx + th,
            front: rz + th,
            back: rz + th,
            center_xz: [0.0, 0.0],
            exponent: 2.2,
        },
    ];
    let mut combined = build_open_section_tube(&sections, 16, th);
    if buckle_width > 0.008 {
        let mut buckle = build_bevel_box_poly(
            [buckle_width.clamp(0.02, rx * 0.8), h * 1.18, th * 1.6],
            th * 0.28,
            1,
            [1.0, 1.0],
            42.0,
        );
        let z_off = rz + th * 1.1;
        for p in &mut buckle.positions {
            p[2] += z_off;
        }
        append_poly(&mut combined, &buckle);
    }
    subdivide_poly(&mut combined, sub.min(1));
    combined
}

pub fn build_garment_poly(
    kind: &GarmentKind,
    metrics: Option<&HumanoidMetrics>,
    subdivisions: u32,
) -> PolyMesh3D {
    let default_m = HumanoidMetrics::from_params(&Default::default());
    let m = metrics.unwrap_or(&default_m);
    match kind {
        GarmentKind::Top {
            sleeve_length,
            sleeve_flare,
            collar_height,
            hem_flare,
            ease,
            thickness,
        } => build_top_garment(
            m,
            *sleeve_length,
            *sleeve_flare,
            *collar_height,
            *hem_flare,
            *ease,
            *thickness,
            subdivisions,
        ),
        GarmentKind::Pants {
            length,
            thigh_ease,
            hem_flare,
            cuff_height,
            thickness,
        } => build_pants_garment(
            m,
            *length,
            *thigh_ease,
            *hem_flare,
            *cuff_height,
            *thickness,
            subdivisions,
        ),
        GarmentKind::Boot {
            height,
            sole_thickness,
            toe_roundness,
            cuff_height,
            cuff_flare,
            heel_height,
            side,
        } => {
            let cx = if metrics.is_some() { m.ankle_l.x } else { 0.0 };
            let mut combined = PolyMesh3D {
                positions: Vec::new(),
                faces: Vec::new(),
                creases: Vec::new(),
                crease_angle_deg: Some(46.0),
            };
            match side {
                BootSide::Both => {
                    let b_l = build_single_boot(
                        m.ankle_l.x,
                        m.foot_len,
                        m.foot_width,
                        m.leg_r[2],
                        *height,
                        *sole_thickness,
                        *toe_roundness,
                        *cuff_height,
                        *cuff_flare,
                        *heel_height,
                    );
                    let mut b_r = b_l.clone();
                    mirror_poly_x(&mut b_r);
                    append_poly(&mut combined, &b_l);
                    append_poly(&mut combined, &b_r);
                }
                BootSide::Left => {
                    let b = build_single_boot(
                        cx,
                        m.foot_len,
                        m.foot_width,
                        m.leg_r[2],
                        *height,
                        *sole_thickness,
                        *toe_roundness,
                        *cuff_height,
                        *cuff_flare,
                        *heel_height,
                    );
                    append_poly(&mut combined, &b);
                }
                BootSide::Right => {
                    let mut b = build_single_boot(
                        cx,
                        m.foot_len,
                        m.foot_width,
                        m.leg_r[2],
                        *height,
                        *sole_thickness,
                        *toe_roundness,
                        *cuff_height,
                        *cuff_flare,
                        *heel_height,
                    );
                    mirror_poly_x(&mut b);
                    append_poly(&mut combined, &b);
                }
            }
            subdivide_poly(&mut combined, subdivisions.min(1));
            combined
        }
        GarmentKind::Cape {
            length,
            top_width,
            bottom_width,
            drape_curve,
            folds,
            thickness,
        } => build_cape_garment(
            *length,
            *top_width,
            *bottom_width,
            *drape_curve,
            *folds,
            *thickness,
            subdivisions,
        ),
        GarmentKind::Belt {
            radius_x,
            radius_z,
            height,
            thickness,
            buckle_width,
        } => {
            let (rx, rz, dy) = if metrics.is_some() {
                (m.torso_rx[1] + 0.024, m.torso_front[1].max(m.torso_back[1]) + 0.024, m.waist_y)
            } else {
                (*radius_x, *radius_z, 0.0)
            };
            let mut belt = build_belt_garment(rx, rz, *height, *thickness, *buckle_width, subdivisions);
            if dy.abs() > 1e-4 {
                for p in &mut belt.positions {
                    p[1] += dy;
                }
            }
            belt
        }
    }
}

pub fn build_garment_raw(
    kind: &GarmentKind,
    metrics: Option<&HumanoidMetrics>,
    subdivisions: u32,
) -> RawMesh3D {
    let poly = build_garment_poly(kind, metrics, subdivisions);
    let smooth = poly.crease_angle_deg.unwrap_or(180.0);
    poly_to_raw(&poly, smooth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::humanoid::HumanoidParams;
    use crate::surface_nets::signed_volume;

    #[test]
    fn garments_produce_watertight_positive_volume_meshes() {
        let m = HumanoidMetrics::from_params(&HumanoidParams::default());
        let kinds = [
            GarmentKind::Top {
                sleeve_length: 0.45,
                sleeve_flare: 1.15,
                collar_height: 0.03,
                hem_flare: 1.08,
                ease: 0.015,
                thickness: 0.012,
            },
            GarmentKind::Pants {
                length: 0.92,
                thigh_ease: 0.015,
                hem_flare: 1.08,
                cuff_height: 0.025,
                thickness: 0.012,
            },
            GarmentKind::Boot {
                height: 0.24,
                sole_thickness: 0.028,
                toe_roundness: 0.85,
                cuff_height: 0.04,
                cuff_flare: 1.15,
                heel_height: 0.01,
                side: BootSide::Both,
            },
            GarmentKind::Cape {
                length: 0.72,
                top_width: 0.34,
                bottom_width: 0.56,
                drape_curve: 0.14,
                folds: 5,
                thickness: 0.012,
            },
            GarmentKind::Belt {
                radius_x: 0.16,
                radius_z: 0.12,
                height: 0.055,
                thickness: 0.012,
                buckle_width: 0.075,
            },
        ];
        for k in &kinds {
            let mut poly = build_garment_poly(k, Some(&m), 1);
            poly.crease_angle_deg = Some(180.0);
            let raw = poly_to_raw(&poly, 180.0);
            assert_eq!(crate::boundary_edge_count(&raw.indices), 0, "garment {k:?} not watertight");
            assert!(signed_volume(&raw) > 0.0002, "garment {k:?} bad volume");
        }
    }
}
