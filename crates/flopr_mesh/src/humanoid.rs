use crate::branch_loft::{BranchNodeSpec, build_branch_loft};
use crate::builders::{LoftProfile, build_loft_poly};
use crate::rig_skin::BoneSpec;
use crate::section_loft::{BodySection, build_section_loft_poly};
use crate::stylized::build_stylized_head_poly;
use crate::subd::{PolyMesh3D, poly_to_raw, subdivide_poly};
use crate::surface_nets::RawMesh3D;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HumanoidArchetype {
    #[serde(alias = "chibi")]
    Chibi,
    #[default]
    #[serde(alias = "stylized")]
    Stylized,
    #[serde(alias = "heroic")]
    Heroic,
    #[serde(alias = "realistic")]
    Realistic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HumanoidBuild {
    #[default]
    #[serde(alias = "neutral")]
    Neutral,
    #[serde(alias = "lean", alias = "slim")]
    Lean,
    #[serde(alias = "athletic", alias = "muscular")]
    Athletic,
    #[serde(alias = "curvy")]
    Curvy,
    #[serde(alias = "stocky", alias = "heavy")]
    Stocky,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HandStyle {
    #[serde(alias = "sphere")]
    Sphere,
    #[default]
    #[serde(alias = "mitten")]
    Mitten,
    #[serde(alias = "stylized_five_finger", alias = "five_finger", alias = "fingers")]
    StylizedFiveFinger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FootStyle {
    #[serde(alias = "bare")]
    Bare,
    #[serde(alias = "sock")]
    Sock,
    #[default]
    #[serde(alias = "boot_base", alias = "boot")]
    BootBase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HumanoidPartMode {
    #[default]
    #[serde(alias = "full_body", alias = "full")]
    FullBody,
    #[serde(alias = "torso")]
    Torso,
    #[serde(alias = "head_and_neck", alias = "head")]
    HeadAndNeck,
    #[serde(alias = "arm_left", alias = "arm_l")]
    ArmLeft,
    #[serde(alias = "arm_right", alias = "arm_r")]
    ArmRight,
    #[serde(alias = "leg_left", alias = "leg_l")]
    LegLeft,
    #[serde(alias = "leg_right", alias = "leg_r")]
    LegRight,
    #[serde(alias = "hand_left", alias = "hand_l")]
    HandLeft,
    #[serde(alias = "hand_right", alias = "hand_r")]
    HandRight,
    #[serde(alias = "foot_left", alias = "foot_l")]
    FootLeft,
    #[serde(alias = "foot_right", alias = "foot_r")]
    FootRight,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumanoidParams {
    pub archetype: HumanoidArchetype,
    pub build: HumanoidBuild,
    pub height: f32,
    pub head_scale: f32,
    pub shoulder_width: f32,
    pub waist_width: f32,
    pub hip_width: f32,
    pub limb_thickness: f32,
    pub arm_pose_deg: f32,
    pub hand_style: HandStyle,
    pub foot_style: FootStyle,
    pub part_mode: HumanoidPartMode,
    pub subdivisions: u32,
}

impl Default for HumanoidParams {
    fn default() -> Self {
        Self {
            archetype: HumanoidArchetype::Stylized,
            build: HumanoidBuild::Neutral,
            height: 1.65,
            head_scale: 1.0,
            shoulder_width: 1.0,
            waist_width: 1.0,
            hip_width: 1.0,
            limb_thickness: 1.0,
            arm_pose_deg: 52.0,
            hand_style: HandStyle::Mitten,
            foot_style: FootStyle::BootBase,
            part_mode: HumanoidPartMode::FullBody,
            subdivisions: 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HumanoidMetrics {
    pub total_height: f32,
    pub foot_h: f32,
    pub ankle_y: f32,
    pub knee_y: f32,
    pub hip_y: f32,
    pub pelvis_y: f32,
    pub waist_y: f32,
    pub chest_y: f32,
    pub shoulder_y: f32,
    pub neck_y: f32,
    pub head_center_y: f32,
    pub head_size: [f32; 3],
    pub shoulder_x: f32,
    pub hip_x: f32,
    pub torso_rx: [f32; 4],
    pub torso_front: [f32; 4],
    pub torso_back: [f32; 4],
    pub neck_r: f32,
    pub arm_r: [f32; 3],
    pub leg_r: [f32; 3],
    pub arm_drop_deg: f32,
    pub arm_len: f32,
    pub foot_len: f32,
    pub foot_width: f32,
    pub hand_len: f32,
    pub shoulder_l: Vec3,
    pub elbow_l: Vec3,
    pub wrist_l: Vec3,
    pub hand_tip_l: Vec3,
    pub hip_l: Vec3,
    pub knee_l: Vec3,
    pub ankle_l: Vec3,
}

impl HumanoidMetrics {
    pub fn from_params(p: &HumanoidParams) -> Self {
        let total_h = p.height.clamp(0.45, 3.0);
        let (base_head_ratio, base_sh, base_wa, base_hi, base_limb, base_chibi_head_w) =
            match p.archetype {
                HumanoidArchetype::Chibi => (0.34, 0.25, 0.22, 0.24, 1.18, 1.18),
                HumanoidArchetype::Stylized => (0.165, 0.145, 0.095, 0.125, 1.0, 0.85),
                HumanoidArchetype::Heroic => (0.14, 0.165, 0.105, 0.120, 1.08, 0.82),
                HumanoidArchetype::Realistic => (0.132, 0.140, 0.102, 0.124, 0.96, 0.78),
            };
        let (b_sh, b_wa, b_hi, b_limb, b_depth) = match p.build {
            HumanoidBuild::Neutral => (1.0, 1.0, 1.0, 1.0, 1.0),
            HumanoidBuild::Lean => (0.94, 0.88, 0.92, 0.88, 0.88),
            HumanoidBuild::Athletic => (1.14, 0.94, 0.98, 1.14, 1.10),
            HumanoidBuild::Curvy => (0.94, 0.82, 1.16, 0.98, 1.04),
            HumanoidBuild::Stocky => (1.10, 1.24, 1.14, 1.18, 1.22),
        };

        let head_h = (total_h * base_head_ratio * p.head_scale.clamp(0.5, 2.0)).min(total_h * 0.55);
        let body_h = (total_h - head_h * 0.92).max(0.25);
        let foot_h = (body_h * 0.052).max(0.025);
        let leg_frac = match p.archetype {
            HumanoidArchetype::Chibi => 0.42,
            HumanoidArchetype::Stylized => 0.52,
            HumanoidArchetype::Heroic | HumanoidArchetype::Realistic => 0.53,
        };
        let leg_len = body_h * leg_frac;
        let torso_len = body_h - leg_len - foot_h;

        let ankle_y = foot_h;
        let knee_y = ankle_y + leg_len * 0.48;
        let hip_y = ankle_y + leg_len;
        let pelvis_y = hip_y;
        let waist_y = pelvis_y + torso_len * 0.30;
        let chest_y = pelvis_y + torso_len * 0.68;
        let shoulder_y = pelvis_y + torso_len * 0.88;
        let neck_y = pelvis_y + torso_len * 0.99;
        let head_center_y = neck_y + head_h * 0.48;

        let head_w = head_h * base_chibi_head_w;
        let head_d = head_w * 0.96;

        let sw_m = p.shoulder_width.clamp(0.6, 1.8) * b_sh;
        let ww_m = p.waist_width.clamp(0.5, 1.8) * b_wa;
        let hw_m = p.hip_width.clamp(0.6, 1.8) * b_hi;
        let lt_m = p.limb_thickness.clamp(0.6, 1.8) * b_limb;

        let sh_half = body_h * base_sh * sw_m;
        let wa_half = body_h * base_wa * ww_m;
        let hi_half = body_h * base_hi * hw_m;
        let ch_half = sh_half * 0.88;

        let ch_front = ch_half * 0.68 * b_depth;
        let ch_back = ch_half * 0.58 * b_depth;
        let wa_front = wa_half * 0.66 * b_depth;
        let wa_back = wa_half * 0.60 * b_depth;
        let hi_front = hi_half * 0.66 * b_depth;
        let hi_back = hi_half * 0.72 * b_depth;

        let neck_r = (ch_half * 0.28).max(0.022);
        let shoulder_x = sh_half * 0.94;

        let arm_len = body_h * match p.archetype {
            HumanoidArchetype::Chibi => 0.38,
            _ => 0.41,
        };
        let arm_drop_deg = p.arm_pose_deg.clamp(5.0, 82.0);
        let (sa, ca) = arm_drop_deg.to_radians().sin_cos();
        let shoulder_l = Vec3::new(shoulder_x, shoulder_y, -0.005 * body_h);
        let elbow_l = shoulder_l + Vec3::new(ca * arm_len * 0.48, -sa * arm_len * 0.48, -0.015 * arm_len);
        let wrist_l = shoulder_l + Vec3::new(ca * arm_len, -sa * arm_len, 0.02 * arm_len);
        let hand_len = (arm_len * 0.22).max(0.04);
        let hand_tip_l = wrist_l + Vec3::new(ca * hand_len, -sa * hand_len, 0.015 * hand_len);

        let arm_base = body_h * 0.036 * base_limb * lt_m;
        let leg_base = body_h * 0.056 * base_limb * lt_m;
        let hip_x = (hi_half * 0.62).max(leg_base * 1.55);

        let hip_l = Vec3::new(hip_x, hip_y, 0.0);
        let knee_l = Vec3::new(hip_x, knee_y, 0.010 * body_h);
        let ankle_l = Vec3::new(hip_x, ankle_y, -0.004 * body_h);
        let foot_len = (body_h * 0.145).max(0.07);
        let foot_width = (leg_base * 0.84).max(0.028);

        Self {
            total_height: total_h,
            foot_h,
            ankle_y,
            knee_y,
            hip_y,
            pelvis_y,
            waist_y,
            chest_y,
            shoulder_y,
            neck_y,
            head_center_y,
            head_size: [head_w, head_h, head_d],
            shoulder_x,
            hip_x,
            torso_rx: [hi_half, wa_half, ch_half, sh_half],
            torso_front: [hi_front, wa_front, ch_front, ch_front * 0.85],
            torso_back: [hi_back, wa_back, ch_back, ch_back * 0.85],
            neck_r,
            arm_r: [arm_base * 1.12, arm_base * 0.86, arm_base * 0.68],
            leg_r: [leg_base * 1.18, leg_base * 0.82, leg_base * 0.62],
            arm_drop_deg,
            arm_len,
            foot_len,
            foot_width,
            hand_len,
            shoulder_l,
            elbow_l,
            wrist_l,
            hand_tip_l,
            hip_l,
            knee_l,
            ankle_l,
        }
    }

    pub fn torso_sections(&self, ease: f32) -> Vec<BodySection> {
        let [hi_w, wa_w, ch_w, sh_w] = self.torso_rx;
        let [hi_f, wa_f, ch_f, sh_f] = self.torso_front;
        let [hi_b, wa_b, ch_b, sh_b] = self.torso_back;
        let torso_span = (self.neck_y - self.pelvis_y).max(0.08);
        let crouch_y = self.pelvis_y - torso_span * 0.14;
        let e = ease.max(0.0);
        vec![
            BodySection {
                y: crouch_y,
                half_width: (hi_w * 0.72 + e).max(0.02),
                front: (hi_f * 0.78 + e).max(0.02),
                back: (hi_b * 0.80 + e).max(0.02),
                center_xz: [0.0, 0.0],
                exponent: 2.0,
            },
            BodySection {
                y: self.pelvis_y,
                half_width: (hi_w + e).max(0.02),
                front: (hi_f + e).max(0.02),
                back: (hi_b + e).max(0.02),
                center_xz: [0.0, 0.0],
                exponent: 2.2,
            },
            BodySection {
                y: self.waist_y,
                half_width: (wa_w + e).max(0.02),
                front: (wa_f + e).max(0.02),
                back: (wa_b + e).max(0.02),
                center_xz: [0.0, 0.004 * torso_span],
                exponent: 2.1,
            },
            BodySection {
                y: (self.waist_y + self.chest_y) * 0.5,
                half_width: ((wa_w + ch_w) * 0.52 + e).max(0.02),
                front: ((wa_f + ch_f) * 0.54 + e).max(0.02),
                back: ((wa_b + ch_b) * 0.52 + e).max(0.02),
                center_xz: [0.0, 0.008 * torso_span],
                exponent: 2.2,
            },
            BodySection {
                y: self.chest_y,
                half_width: (ch_w + e).max(0.02),
                front: (ch_f + e).max(0.02),
                back: (ch_b + e).max(0.02),
                center_xz: [0.0, 0.01 * torso_span],
                exponent: 2.3,
            },
            BodySection {
                y: self.shoulder_y,
                half_width: (sh_w * 0.96 + e).max(0.02),
                front: (sh_f + e).max(0.02),
                back: (sh_b + e).max(0.02),
                center_xz: [0.0, 0.0],
                exponent: 2.2,
            },
            BodySection {
                y: self.neck_y - torso_span * 0.03,
                half_width: (self.neck_r * 1.45 + e * 0.5).max(0.02),
                front: (self.neck_r * 1.2 + e * 0.5).max(0.02),
                back: (self.neck_r * 1.2 + e * 0.5).max(0.02),
                center_xz: [0.0, 0.0],
                exponent: 2.0,
            },
        ]
    }
}

pub fn humanoid_named_sockets(m: &HumanoidMetrics) -> HashMap<&'static str, [f32; 3]> {
    let mut map = HashMap::new();
    let [hw, hh, hd] = m.head_size;
    map.insert("HeadTop", [0.0, m.head_center_y + hh * 0.5, 0.0]);
    map.insert("FaceFront", [0.0, m.head_center_y, hd * 0.50]);
    map.insert("EarLeft", [hw * 0.48, m.head_center_y + hh * 0.04, 0.0]);
    map.insert("EarRight", [-hw * 0.48, m.head_center_y + hh * 0.04, 0.0]);
    map.insert("Neck", [0.0, m.neck_y, 0.0]);
    map.insert("ChestFront", [0.0, m.chest_y, m.torso_front[2]]);
    map.insert("Back", [0.0, m.chest_y, -m.torso_back[2]]);
    map.insert("Waist", [0.0, m.waist_y, 0.0]);
    map.insert("ShoulderLeft", m.shoulder_l.to_array());
    map.insert("ShoulderRight", [-m.shoulder_l.x, m.shoulder_l.y, m.shoulder_l.z]);
    map.insert("HandLeft", m.wrist_l.lerp(m.hand_tip_l, 0.5).to_array());
    map.insert("HandRight", [-m.wrist_l.lerp(m.hand_tip_l, 0.5).x, m.wrist_l.lerp(m.hand_tip_l, 0.5).y, m.wrist_l.lerp(m.hand_tip_l, 0.5).z]);
    map.insert("HipLeft", m.hip_l.to_array());
    map.insert("HipRight", [-m.hip_l.x, m.hip_l.y, m.hip_l.z]);
    map.insert("FootLeft", [m.ankle_l.x, 0.0, m.foot_len * 0.2]);
    map.insert("FootRight", [-m.ankle_l.x, 0.0, m.foot_len * 0.2]);
    map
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

fn build_torso_poly(m: &HumanoidMetrics, sub: u32) -> PolyMesh3D {
    let mut sections = m.torso_sections(0.0);
    let head_overlap = m.head_center_y - m.head_size[1] * 0.26;
    sections.push(BodySection {
        y: m.neck_y.max(head_overlap * 0.5 + m.neck_y * 0.5),
        half_width: m.neck_r,
        front: m.neck_r,
        back: m.neck_r,
        center_xz: [0.0, 0.0],
        exponent: 2.0,
    });
    sections.push(BodySection {
        y: head_overlap.max(m.neck_y + 0.02),
        half_width: m.neck_r * 0.94,
        front: m.neck_r * 0.94,
        back: m.neck_r * 0.94,
        center_xz: [0.0, 0.0],
        exponent: 2.0,
    });
    build_section_loft_poly(&sections, 12, sub.min(2))
}

fn build_head_poly(m: &HumanoidMetrics, archetype: HumanoidArchetype, sub: u32) -> PolyMesh3D {
    let (chin, cheek, flat) = match archetype {
        HumanoidArchetype::Chibi => (0.34, 0.22, 0.42),
        HumanoidArchetype::Stylized => (0.44, 0.14, 0.30),
        HumanoidArchetype::Heroic => (0.48, 0.08, 0.22),
        HumanoidArchetype::Realistic => (0.46, 0.10, 0.24),
    };
    let mut head = build_stylized_head_poly(
        m.head_size[0],
        m.head_size[1],
        m.head_size[2],
        chin,
        cheek,
        -0.18,
        flat,
        20,
        12,
        sub.min(2),
    );
    let z_off = m.head_size[2] * 0.03;
    for p in &mut head.positions {
        p[1] += m.head_center_y;
        p[2] += z_off;
    }
    head
}

fn build_arm_poly(m: &HumanoidMetrics, left: bool, sub: u32) -> PolyMesh3D {
    let sh_in = m.shoulder_l - Vec3::new(m.arm_r[0] * 0.65, 0.0, 0.0);
    let spine = [
        sh_in.to_array(),
        m.shoulder_l.to_array(),
        m.elbow_l.to_array(),
        m.wrist_l.to_array(),
    ];
    let radii = [m.arm_r[0] * 0.95, m.arm_r[0], m.arm_r[1], m.arm_r[2]];
    let mut poly = build_loft_poly(
        &spine,
        &radii,
        10,
        true,
        true,
        &LoftProfile::Circle,
        &[],
        &[],
        sub.min(1),
    );
    if !left {
        mirror_poly_x(&mut poly);
    }
    poly
}

fn build_leg_poly(m: &HumanoidMetrics, left: bool, sub: u32) -> PolyMesh3D {
    let hip_top = m.hip_l + Vec3::new(-m.leg_r[0] * 0.15, m.leg_r[0] * 0.55, 0.0);
    let calf = m.knee_l.lerp(m.ankle_l, 0.32) + Vec3::new(0.0, 0.0, -m.leg_r[1] * 0.15);
    let spine = [
        hip_top.to_array(),
        m.hip_l.to_array(),
        m.knee_l.to_array(),
        calf.to_array(),
        m.ankle_l.to_array(),
    ];
    let radii = [
        m.leg_r[0] * 0.92,
        m.leg_r[0],
        m.leg_r[1],
        m.leg_r[1] * 0.96,
        m.leg_r[2],
    ];
    let mut poly = build_loft_poly(
        &spine,
        &radii,
        10,
        true,
        true,
        &LoftProfile::Circle,
        &[],
        &[],
        sub.min(1),
    );
    if !left {
        mirror_poly_x(&mut poly);
    }
    poly
}

fn build_hand_poly(m: &HumanoidMetrics, style: HandStyle, left: bool, sub: u32) -> PolyMesh3D {
    let w = m.wrist_l;
    let tip = m.hand_tip_l;
    let dir = (tip - w).normalize_or_zero();
    let palm_r = (m.arm_r[2] * 1.15).max(0.016);
    let mut poly = match style {
        HandStyle::Sphere => {
            let ctr = w + dir * (palm_r * 0.9);
            let s = build_loft_poly(
                &[
                    (ctr - dir * palm_r).to_array(),
                    ctr.to_array(),
                    (ctr + dir * palm_r).to_array(),
                ],
                &[palm_r * 0.45, palm_r * 1.25, palm_r * 0.45],
                10,
                true,
                true,
                &LoftProfile::Circle,
                &[],
                &[],
                sub.min(1),
            );
            s
        }
        HandStyle::Mitten => {
            let palm_end = w + dir * (m.hand_len * 0.55);
            let mut p = build_loft_poly(
                &[w.to_array(), palm_end.to_array(), tip.to_array()],
                &[palm_r * 0.85, palm_r * 1.18, palm_r * 0.60],
                10,
                true,
                true,
                &LoftProfile::Ellipse { rx: 1.0, ry: 0.65 },
                &[],
                &[],
                sub.min(1),
            );
            let thumb_base = w + dir * (m.hand_len * 0.28) + Vec3::new(0.0, 0.0, palm_r * 0.8);
            let thumb_tip = thumb_base + dir * (m.hand_len * 0.36) + Vec3::new(0.0, 0.0, palm_r * 0.7);
            let thumb = build_loft_poly(
                &[thumb_base.to_array(), thumb_tip.to_array()],
                &[palm_r * 0.48, palm_r * 0.28],
                8,
                true,
                true,
                &LoftProfile::Circle,
                &[],
                &[],
                0,
            );
            append_poly(&mut p, &thumb);
            p
        }
        HandStyle::StylizedFiveFinger => {
            let fwd = Vec3::Z;
            let up = dir.cross(fwd).normalize_or_zero();
            let palm_c = w + dir * (m.hand_len * 0.32);
            let f_len = m.hand_len * 0.52;
            let f_r = (palm_r * 0.24).max(0.005);
            let bnode = |name: &str, parent: Option<&str>, pos: Vec3, r: f32| BranchNodeSpec {
                name: name.into(),
                parent: parent.map(Into::into),
                pos: pos.to_array(),
                radius: Some(r),
                rx: None,
                ry: None,
                rz: None,
                flat_cap: false,
                bone: None,
                front_depth: None,
                back_depth: None,
                offset_xz: [0.0, 0.0],
            };
            let nodes = vec![
                bnode("wrist", None, w, m.arm_r[2] * 0.9),
                bnode("palm", Some("wrist"), palm_c, palm_r * 1.05),
                bnode(
                    "thumb",
                    Some("palm"),
                    palm_c + fwd * (palm_r * 1.2) + dir * (f_len * 0.5),
                    f_r * 1.1,
                ),
                bnode(
                    "idx",
                    Some("palm"),
                    palm_c + dir * f_len + fwd * (palm_r * 0.65) + up * (palm_r * 0.1),
                    f_r,
                ),
                bnode("mid", Some("palm"), palm_c + dir * (f_len * 1.08), f_r),
                bnode(
                    "rng",
                    Some("palm"),
                    palm_c + dir * (f_len * 0.95) - fwd * (palm_r * 0.55),
                    f_r * 0.95,
                ),
                bnode(
                    "pnk",
                    Some("palm"),
                    palm_c + dir * (f_len * 0.78) - fwd * (palm_r * 1.05),
                    f_r * 0.85,
                ),
            ];
            build_branch_loft(&nodes, 4, sub.clamp(1, 2)).poly
        }
    };
    if !left {
        mirror_poly_x(&mut poly);
    }
    poly
}

fn build_foot_poly(m: &HumanoidMetrics, style: FootStyle, left: bool, sub: u32) -> PolyMesh3D {
    let cx = m.ankle_l.x;
    let fh = m.foot_h.max(0.03);
    let fl = m.foot_len;
    let fw = m.foot_width * match style {
        FootStyle::BootBase => 1.18,
        _ => 1.0,
    };
    let heel_z = -fl * 0.28;
    let toe_z = fl * 0.72;
    let sections = vec![
        BodySection {
            y: 0.0,
            half_width: fw * 0.88,
            front: toe_z.abs(),
            back: heel_z.abs(),
            center_xz: [cx, 0.0],
            exponent: 2.6,
        },
        BodySection {
            y: fh * 0.55,
            half_width: fw,
            front: toe_z.abs() * 0.94,
            back: heel_z.abs() * 0.95,
            center_xz: [cx, 0.0],
            exponent: 2.4,
        },
        BodySection {
            y: fh * 1.05,
            half_width: fw * 0.76,
            front: toe_z.abs() * 0.42,
            back: heel_z.abs() * 0.85,
            center_xz: [cx, -fl * 0.06],
            exponent: 2.0,
        },
        BodySection {
            y: m.ankle_y + fh * 0.25,
            half_width: m.leg_r[2] * 1.08,
            front: m.leg_r[2] * 1.15,
            back: m.leg_r[2] * 1.10,
            center_xz: [cx, m.ankle_l.z],
            exponent: 2.0,
        },
    ];
    let mut poly = build_section_loft_poly(&sections, 12, sub.min(2));
    if !left {
        mirror_poly_x(&mut poly);
    }
    poly
}

pub fn build_humanoid_poly(params: &HumanoidParams) -> PolyMesh3D {
    let m = HumanoidMetrics::from_params(params);
    let sub = params.subdivisions.min(2);
    match params.part_mode {
        HumanoidPartMode::FullBody => {
            let mut full = PolyMesh3D {
                positions: Vec::new(),
                faces: Vec::new(),
                creases: Vec::new(),
                crease_angle_deg: Some(180.0),
            };
            append_poly(&mut full, &build_torso_poly(&m, sub));
            append_poly(&mut full, &build_head_poly(&m, params.archetype, sub));
            append_poly(&mut full, &build_arm_poly(&m, true, sub));
            append_poly(&mut full, &build_arm_poly(&m, false, sub));
            append_poly(&mut full, &build_hand_poly(&m, params.hand_style, true, sub));
            append_poly(&mut full, &build_hand_poly(&m, params.hand_style, false, sub));
            append_poly(&mut full, &build_leg_poly(&m, true, sub));
            append_poly(&mut full, &build_leg_poly(&m, false, sub));
            append_poly(&mut full, &build_foot_poly(&m, params.foot_style, true, sub));
            append_poly(&mut full, &build_foot_poly(&m, params.foot_style, false, sub));
            full
        }
        HumanoidPartMode::Torso => build_torso_poly(&m, sub),
        HumanoidPartMode::HeadAndNeck => build_head_poly(&m, params.archetype, sub),
        HumanoidPartMode::ArmLeft => {
            let mut p = build_arm_poly(&m, true, sub);
            append_poly(&mut p, &build_hand_poly(&m, params.hand_style, true, sub));
            p
        }
        HumanoidPartMode::ArmRight => {
            let mut p = build_arm_poly(&m, false, sub);
            append_poly(&mut p, &build_hand_poly(&m, params.hand_style, false, sub));
            p
        }
        HumanoidPartMode::LegLeft => {
            let mut p = build_leg_poly(&m, true, sub);
            append_poly(&mut p, &build_foot_poly(&m, params.foot_style, true, sub));
            p
        }
        HumanoidPartMode::LegRight => {
            let mut p = build_leg_poly(&m, false, sub);
            append_poly(&mut p, &build_foot_poly(&m, params.foot_style, false, sub));
            p
        }
        HumanoidPartMode::HandLeft => build_hand_poly(&m, params.hand_style, true, sub),
        HumanoidPartMode::HandRight => build_hand_poly(&m, params.hand_style, false, sub),
        HumanoidPartMode::FootLeft => build_foot_poly(&m, params.foot_style, true, sub),
        HumanoidPartMode::FootRight => build_foot_poly(&m, params.foot_style, false, sub),
    }
}

pub fn build_humanoid_skeleton(m: &HumanoidMetrics) -> Vec<BoneSpec> {
    let bone = |name: &str, parent: Option<&str>, head: Vec3, tail: Vec3, radius: f32| BoneSpec {
        name: name.into(),
        parent: parent.map(Into::into),
        head: head.to_array(),
        tail: tail.to_array(),
        radius,
    };
    let mir = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
    let head_base = Vec3::new(0.0, m.neck_y + m.head_size[1] * 0.08, 0.0);
    let foot_end = Vec3::new(m.ankle_l.x, 0.01, m.foot_len * 0.65);

    vec![
        bone("pelvis", None, Vec3::new(0.0, m.pelvis_y, 0.0), Vec3::new(0.0, m.waist_y, 0.0), m.torso_rx[0] * 1.1),
        bone("spine", Some("pelvis"), Vec3::new(0.0, m.waist_y, 0.0), Vec3::new(0.0, m.chest_y, 0.0), m.torso_rx[1] * 1.1),
        bone("chest", Some("spine"), Vec3::new(0.0, m.chest_y, 0.0), Vec3::new(0.0, m.shoulder_y, 0.0), m.torso_rx[2] * 1.1),
        bone("neck", Some("chest"), Vec3::new(0.0, m.neck_y, 0.0), head_base, m.neck_r * 1.4),
        bone("head", Some("neck"), head_base, Vec3::new(0.0, m.total_height, 0.0), m.head_size[0] * 0.7),
        bone("shoulder_l", Some("chest"), Vec3::new(m.shoulder_x * 0.45, m.shoulder_y, 0.0), m.shoulder_l, m.arm_r[0] * 1.3),
        bone("upper_arm_l", Some("shoulder_l"), m.shoulder_l, m.elbow_l, m.arm_r[0] * 1.25),
        bone("forearm_l", Some("upper_arm_l"), m.elbow_l, m.wrist_l, m.arm_r[1] * 1.25),
        bone("hand_l", Some("forearm_l"), m.wrist_l, m.hand_tip_l, m.arm_r[2] * 1.4),
        bone("shoulder_r", Some("chest"), Vec3::new(-m.shoulder_x * 0.45, m.shoulder_y, 0.0), mir(m.shoulder_l), m.arm_r[0] * 1.3),
        bone("upper_arm_r", Some("shoulder_r"), mir(m.shoulder_l), mir(m.elbow_l), m.arm_r[0] * 1.25),
        bone("forearm_r", Some("upper_arm_r"), mir(m.elbow_l), mir(m.wrist_l), m.arm_r[1] * 1.25),
        bone("hand_r", Some("forearm_r"), mir(m.wrist_l), mir(m.hand_tip_l), m.arm_r[2] * 1.4),
        bone("thigh_l", Some("pelvis"), m.hip_l, m.knee_l, m.leg_r[0] * 1.25),
        bone("shin_l", Some("thigh_l"), m.knee_l, m.ankle_l, m.leg_r[1] * 1.25),
        bone("foot_l", Some("shin_l"), m.ankle_l, foot_end, m.foot_width * 1.3),
        bone("thigh_r", Some("pelvis"), mir(m.hip_l), mir(m.knee_l), m.leg_r[0] * 1.25),
        bone("shin_r", Some("thigh_r"), mir(m.knee_l), mir(m.ankle_l), m.leg_r[1] * 1.25),
        bone("foot_r", Some("shin_r"), mir(m.ankle_l), mir(foot_end), m.foot_width * 1.3),
    ]
}

pub fn build_humanoid_raw(params: &HumanoidParams) -> RawMesh3D {
    let mut poly = build_humanoid_poly(params);
    if params.subdivisions > 0 {
        let _ = subdivide_poly(&mut poly, 0);
    }
    poly_to_raw(&poly, 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_nets::signed_volume;

    #[test]
    fn humanoid_archetypes_produce_watertight_grounded_meshes() {
        for arch in [
            HumanoidArchetype::Chibi,
            HumanoidArchetype::Stylized,
            HumanoidArchetype::Heroic,
            HumanoidArchetype::Realistic,
        ] {
            let p = HumanoidParams {
                archetype: arch,
                height: if arch == HumanoidArchetype::Chibi { 0.95 } else { 1.65 },
                ..Default::default()
            };
            let raw = build_humanoid_raw(&p);
            assert_eq!(crate::boundary_edge_count(&raw.indices), 0, "{arch:?} not watertight");
            assert!(signed_volume(&raw) > 0.015, "{arch:?} bad volume");
            let min_y = raw.positions.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
            assert!(min_y.abs() < 0.01, "{arch:?} not grounded: min_y={min_y}");
        }
    }
}
