use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn default_one() -> f32 {
    1.0
}

fn default_bone_radius() -> f32 {
    0.15
}

fn default_max_bones() -> u8 {
    4
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoneSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub head: [f32; 3],
    pub tail: [f32; 3],
    #[serde(default = "default_bone_radius")]
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SkinBindSpec {
    #[serde(alias = "rigid_bone", alias = "rigid")]
    RigidBone(String),
    #[serde(alias = "auto_smooth", alias = "autosmooth", alias = "smooth")]
    AutoSmooth {
        #[serde(default = "default_one")]
        falloff: f32,
        #[serde(default = "default_max_bones")]
        max_bones: u8,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bones: Vec<String>,
    },
}

#[derive(Debug, Clone)]
pub struct PreparedBone {
    pub name: String,
    pub parent: Option<usize>,
    pub head_world: Vec3,
    pub tail_world: Vec3,
    pub radius: f32,
    pub rest_translation: [f32; 3],
    pub inverse_bind_matrix: [f32; 16],
}

#[derive(Debug, Clone, Default)]
pub struct PreparedSkeleton {
    pub bones: Vec<PreparedBone>,
    pub name_to_idx: HashMap<String, usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct VertexSkinWeights {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

pub fn prepare_skeleton(bones: &[BoneSpec], y_offset: f32) -> (PreparedSkeleton, Vec<String>) {
    let mut warnings = Vec::new();
    if bones.is_empty() {
        return (PreparedSkeleton::default(), warnings);
    }

    let raw_name_to_idx: HashMap<&str, usize> = bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();

    let mut depth_memo: Vec<Option<usize>> = vec![None; bones.len()];
    let mut order: Vec<usize> = (0..bones.len()).collect();
    for i in 0..bones.len() {
        let mut cur = Some(i);
        let mut d = 0usize;
        while let Some(idx) = cur
            && d <= bones.len()
        {
            if let Some(p_name) = bones[idx].parent.as_deref() {
                if let Some(&pi) = raw_name_to_idx.get(p_name) {
                    if pi == idx {
                        break;
                    }
                    cur = Some(pi);
                    d += 1;
                } else {
                    if idx == i {
                        warnings.push(format!(
                            "Bone '{}' references unknown parent '{}'",
                            bones[idx].name, p_name
                        ));
                    }
                    break;
                }
            } else {
                break;
            }
        }
        depth_memo[i] = Some(d);
    }
    order.sort_by_key(|&i| (depth_memo[i].unwrap_or(0), i));

    let mut old_to_new: HashMap<usize, usize> = HashMap::with_capacity(bones.len());
    for (new_idx, &old_idx) in order.iter().enumerate() {
        old_to_new.insert(old_idx, new_idx);
    }

    let mut prepared: Vec<PreparedBone> = Vec::with_capacity(bones.len());
    let mut name_to_idx = HashMap::with_capacity(bones.len());
    let offset = Vec3::new(0.0, y_offset, 0.0);

    for (new_idx, &old_idx) in order.iter().enumerate() {
        let b = &bones[old_idx];
        let parent_new = b
            .parent
            .as_deref()
            .and_then(|pn| raw_name_to_idx.get(pn).copied())
            .and_then(|old_p| old_to_new.get(&old_p).copied())
            .filter(|&np| np != new_idx);
        let head_world = Vec3::from_array(b.head) + offset;
        let tail_world = Vec3::from_array(b.tail) + offset;
        let rest_translation = match parent_new {
            Some(pid) => (head_world - prepared[pid].head_world).to_array(),
            None => head_world.to_array(),
        };
        let ibm = Mat4::from_translation(-head_world).to_cols_array();
        name_to_idx.insert(b.name.clone(), new_idx);
        prepared.push(PreparedBone {
            name: b.name.clone(),
            parent: parent_new,
            head_world,
            tail_world,
            radius: b.radius.max(0.02),
            rest_translation,
            inverse_bind_matrix: ibm,
        });
    }

    (
        PreparedSkeleton {
            bones: prepared,
            name_to_idx,
        },
        warnings,
    )
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= 1e-8 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

fn sibling_name(name: &str) -> Option<String> {
    for (a, b) in [
        ("_l", "_r"),
        ("_L", "_R"),
        (".l", ".r"),
        (".L", ".R"),
        ("_left", "_right"),
        ("_Left", "_Right"),
    ] {
        if let Some(stem) = name.strip_suffix(a) {
            return Some(format!("{stem}{b}"));
        }
        if let Some(stem) = name.strip_suffix(b) {
            return Some(format!("{stem}{a}"));
        }
    }
    for (a, b) in [("left_", "right_"), ("Left_", "Right_")] {
        if let Some(rest) = name.strip_prefix(a) {
            return Some(format!("{b}{rest}"));
        }
        if let Some(rest) = name.strip_prefix(b) {
            return Some(format!("{a}{rest}"));
        }
    }
    None
}

pub fn compute_part_skinning(
    part_name: &str,
    positions_model: &[[f32; 3]],
    bind: &SkinBindSpec,
    skel: &PreparedSkeleton,
) -> (Vec<VertexSkinWeights>, Vec<String>) {
    let mut warnings = Vec::new();
    let vcount = positions_model.len();
    if skel.bones.is_empty() || vcount == 0 {
        return (
            vec![
                VertexSkinWeights {
                    joints: [0; 4],
                    weights: [1.0, 0.0, 0.0, 0.0],
                };
                vcount
            ],
            warnings,
        );
    }

    match bind {
        SkinBindSpec::RigidBone(bone_name) => {
            let bone_idx = if let Some(&idx) = skel.name_to_idx.get(bone_name) {
                idx as u16
            } else {
                warnings.push(format!(
                    "Part '{part_name}' RigidBone '{bone_name}' not found in skeleton"
                ));
                0
            };
            let out = vec![
                VertexSkinWeights {
                    joints: [bone_idx, 0, 0, 0],
                    weights: [1.0, 0.0, 0.0, 0.0],
                };
                vcount
            ];
            (out, warnings)
        }
        SkinBindSpec::AutoSmooth {
            falloff,
            max_bones,
            bones,
        } => {
            let k = (*max_bones as usize).clamp(1, 4);
            let f_scale = falloff.max(0.25);
            let allow_mask: Option<Vec<bool>> = if bones.is_empty() {
                None
            } else {
                let mut mask = vec![false; skel.bones.len()];
                let mut any = false;
                for bn in bones {
                    if let Some(&bi) = skel.name_to_idx.get(bn.as_str()) {
                        mask[bi] = true;
                        any = true;
                    } else {
                        warnings.push(format!(
                            "Part '{part_name}' AutoSmooth bone '{bn}' not found in skeleton"
                        ));
                    }
                }
                if any { Some(mask) } else { None }
            };
            let sibling_x: Vec<Option<f32>> = skel
                .bones
                .iter()
                .map(|b| {
                    sibling_name(&b.name)
                        .and_then(|sib| skel.name_to_idx.get(&sib))
                        .map(|&si| skel.bones[si].head_world.x)
                })
                .collect();
            let mut out = Vec::with_capacity(vcount);
            let mut scores: Vec<(usize, f32)> = Vec::with_capacity(skel.bones.len());

            for &pos_arr in positions_model {
                let p = Vec3::from_array(pos_arr);
                scores.clear();
                for (bi, bone) in skel.bones.iter().enumerate() {
                    if let Some(ref mask) = allow_mask
                        && !mask[bi]
                    {
                        continue;
                    }
                    // Lateral isolation: never bleed a bone weight across X=0 onto its mirrored sibling's side.
                    if let Some(sx) = sibling_x[bi]
                        && p.x.abs() > 0.004
                        && (bone.head_world.x - sx).abs() > 0.04
                    {
                        let same_side = (p.x - sx).abs() > (p.x - bone.head_world.x).abs();
                        if !same_side {
                            continue;
                        }
                    }
                    let dist = segment_distance(p, bone.head_world, bone.tail_world);
                    let eff_r = (bone.radius * f_scale).max(0.03);
                    let dn = dist / eff_r;
                    let score = -2.0 * dn * dn;
                    scores.push((bi, score));
                }
                if scores.is_empty() {
                    for (bi, bone) in skel.bones.iter().enumerate() {
                        let dist = segment_distance(p, bone.head_world, bone.tail_world);
                        let eff_r = (bone.radius * f_scale).max(0.03);
                        let dn = dist / eff_r;
                        scores.push((bi, -2.0 * dn * dn));
                    }
                }
                scores.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

                let take = k.min(scores.len());
                let max_score = scores[0].1;
                let mut joints = [0u16; 4];
                let mut weights = [0.0_f32; 4];
                let mut sum = 0.0_f32;
                for m in 0..take {
                    let w = (scores[m].1 - max_score).exp();
                    joints[m] = scores[m].0 as u16;
                    weights[m] = w;
                    sum += w;
                }
                if sum > 1e-8 {
                    let threshold = 0.01 * sum;
                    let mut clean_sum = 0.0_f32;
                    for m in 0..take {
                        if m == 0 || weights[m] >= threshold {
                            clean_sum += weights[m];
                        } else {
                            weights[m] = 0.0;
                            joints[m] = 0;
                        }
                    }
                    if clean_sum > 1e-8 {
                        for m in 0..take {
                            weights[m] /= clean_sum;
                        }
                    } else {
                        weights = [1.0, 0.0, 0.0, 0.0];
                    }
                } else {
                    weights = [1.0, 0.0, 0.0, 0.0];
                }
                out.push(VertexSkinWeights { joints, weights });
            }
            (out, warnings)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::BoneSpec;

    #[test]
    fn autosmooth_allowlist_and_lateral_isolation_prevent_bleeding() {
        let bones = vec![
            BoneSpec {
                name: String::from("torso"),
                parent: None,
                head: [0.0, 0.5, 0.0],
                tail: [0.0, 1.0, 0.0],
                radius: 0.2,
            },
            BoneSpec {
                name: String::from("arm_l"),
                parent: Some(String::from("torso")),
                head: [-0.25, 0.9, 0.0],
                tail: [-0.55, 0.9, 0.0],
                radius: 0.08,
            },
            BoneSpec {
                name: String::from("arm_r"),
                parent: Some(String::from("torso")),
                head: [0.25, 0.9, 0.0],
                tail: [0.55, 0.9, 0.0],
                radius: 0.08,
            },
        ];
        let (skel, _) = prepare_skeleton(&bones, 0.0);
        let (weights, _) = compute_part_skinning(
            "left_sleeve",
            &[[-0.08, 0.85, 0.0], [-0.40, 0.90, 0.0]],
            &SkinBindSpec::AutoSmooth {
                falloff: 2.0,
                max_bones: 4,
                bones: Vec::new(),
            },
            &skel,
        );
        let arm_r_idx = skel.name_to_idx["arm_r"] as u16;
        for vw in &weights {
            for s in 0..4 {
                if vw.weights[s] > 1e-5 {
                    assert_ne!(vw.joints[s], arm_r_idx, "arm_r leaked onto -X side");
                }
            }
        }
        let (allow_w, _) = compute_part_skinning(
            "left_arm",
            &[[-0.25, 0.9, 0.0]],
            &SkinBindSpec::AutoSmooth {
                falloff: 1.0,
                max_bones: 4,
                bones: vec![String::from("arm_l")],
            },
            &skel,
        );
        assert_eq!(allow_w[0].joints[0], skel.name_to_idx["arm_l"] as u16);
        assert!((allow_w[0].weights[0] - 1.0).abs() < 1e-5);
    }
}
