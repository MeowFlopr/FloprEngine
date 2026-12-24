//! Procedural 3D model compiler: SDF + Surface Nets, Catmull-Clark `SubdMesh`, stylized character builders, decals, AO, skinning, and `.glb` export.

pub mod attach;
pub mod bevel;
pub mod branch_loft;
pub mod builders;
pub mod decal;
pub mod decimate;
pub mod env_kit;
mod gait;
pub mod garment;
pub mod glb_export;
pub mod hard_surface;
pub mod humanoid;
mod model_audit;
mod part_build;
pub mod pbr_maps;
pub mod rhai_model;
pub mod rig_skin;
mod round_mesh;
pub mod sdf3d;
pub mod sdf_eval;
pub mod sdf_split;
pub mod section_loft;
pub mod spec;
pub mod spec_serde;
pub mod stylized;
pub mod stylized_face;
pub mod subd;
pub mod surface_nets;
mod triangle_budget;
pub mod uv_ao;

use crate::branch_loft::branch_weights_to_skin;
use crate::decal::DecalLayout;
use crate::decimate::{decimate_qem, recompute_normals};
use crate::glb_export::export_to_glb_report;
use crate::part_build::{PartExtraData, build_part_data, humanoid_metrics_from_geometry};
#[cfg(test)]
pub(crate) use crate::part_build::build_part_raw;
use crate::rig_skin::{SkinBindSpec, VertexSkinWeights};
use crate::sdf_eval::SdfEvalContext;
use crate::sdf_split::split_sdf_mesh_by_material;
use crate::spec::{
    MirrorCopySpec, Model3DSpec, ModelAnimPresetSpec, ModelPartSpec, PartGeometrySpec, RepeatSpec,
};
use crate::surface_nets::{RawMesh3D, signed_volume};
use crate::uv_ao::{
    ProcessedPartMesh, apply_surface_curvature_to_part, bake_assembled_contact_ao,
    finalize_part_mesh_full,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::path::Path;
use thiserror::Error;

pub use crate::rhai_model::{compile_rhai_to_glb, compile_rhai_to_glb_with_options};
pub use crate::spec::{
    AnimalEarPart, AoMode, AttachAnchor, BoneSpec, BootSide, DecalProjection3D, EyePartMode,
    EyeShape, FootStyle, GarmentKind, HairProfile, HairStyle, HandStyle, HumanoidArchetype,
    HumanoidBuild, HumanoidPartMode, LoftProfile, MaterialAlphaMode3D, MaterialDecalSpec,
    MeshMaterialSpec, MeshModifierSpec, ModelAnimClipSpec, ModelAnimTrackSpec, MouthStyle,
    MuzzlePartMode, OpticPartMode, PartAttachSpec, PleatStyle, SurfacePattern3D, UvProjection3D,
};

#[derive(Debug, Error)]
pub enum MeshGenError {
    #[error("RON parse error: {0}")]
    Ron(#[from] ron::error::SpannedError),
    #[error("Model script error: {0}")]
    Script(String),
    #[error("Model3DSpec has no parts")]
    EmptyModel,
    #[error("Part '{0}' produced an empty mesh")]
    EmptyPart(String),
}

#[derive(Debug, Clone)]
pub struct CompiledModel3D {
    pub glb_bytes: Vec<u8>,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub part_count: usize,
    pub material_count: usize,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub part_triangles: Vec<(String, usize)>,
    pub animation_clips: Vec<String>,
    pub warnings: Vec<String>,
}

fn rot_from_deg(deg: [f32; 3]) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        deg[1].to_radians(),
        deg[0].to_radians(),
        deg[2].to_radians(),
    )
}

fn deg_from_rot(q: Quat) -> [f32; 3] {
    let (ry, rx, rz) = q.to_euler(EulerRot::YXZ);
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

fn transform_raw_mesh(raw: &RawMesh3D, mat: Mat4) -> RawMesh3D {
    let nrm_mat = mat.inverse().transpose();
    let flip = mat.determinant() < 0.0;
    let positions: Vec<[f32; 3]> = raw
        .positions
        .iter()
        .map(|&p| mat.transform_point3(Vec3::from_array(p)).to_array())
        .collect();
    let normals: Vec<[f32; 3]> = raw
        .normals
        .iter()
        .map(|&n| {
            let v = nrm_mat.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
            if v.length_squared() > 1e-6 {
                v.to_array()
            } else {
                [0.0, 1.0, 0.0]
            }
        })
        .collect();
    let mut indices = raw.indices.clone();
    if flip {
        for tri in indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }
    let mut out = RawMesh3D {
        positions,
        normals,
        indices,
    };
    if out.normals.len() != out.positions.len() {
        recompute_normals(&mut out);
    }
    out
}

fn append_raw_mesh(dst: &mut RawMesh3D, src: &RawMesh3D) {
    let base = dst.positions.len() as u32;
    dst.positions.extend_from_slice(&src.positions);
    dst.normals.extend_from_slice(&src.normals);
    dst.indices.extend(src.indices.iter().map(|&i| base + i));
}

fn derive_mirrored_name(name: &str, axes: [bool; 3]) -> String {
    if axes == [true, false, false] {
        for (a, b) in [
            ("_l", "_r"),
            ("_L", "_R"),
            (" l", " r"),
            (" L", " R"),
            ("_left", "_right"),
            ("_Left", "_Right"),
        ] {
            if let Some(stem) = name.strip_suffix(a) {
                return format!("{stem}{b}");
            }
            if let Some(stem) = name.strip_suffix(b) {
                return format!("{stem}{a}");
            }
        }
        for (a, b) in [("left_", "right_"), ("Left_", "Right_")] {
            if let Some(rest) = name.strip_prefix(a) {
                return format!("{b}{rest}");
            }
            if let Some(rest) = name.strip_prefix(b) {
                return format!("{a}{rest}");
            }
        }
        return format!("{name}_mirror_x");
    }
    let mut suffix = String::from("_mirror");
    if axes[0] {
        suffix.push_str("_x");
    }
    if axes[1] {
        suffix.push_str("_y");
    }
    if axes[2] {
        suffix.push_str("_z");
    }
    format!("{name}{suffix}")
}

fn reflect_quat_axes(mut q: Quat, axes: [bool; 3]) -> Quat {
    if axes[0] {
        q = Quat::from_xyzw(q.x, -q.y, -q.z, q.w);
    }
    if axes[1] {
        q = Quat::from_xyzw(-q.x, q.y, -q.z, q.w);
    }
    if axes[2] {
        q = Quat::from_xyzw(-q.x, -q.y, q.z, q.w);
    }
    q.normalize()
}

fn reflect_raw_mesh(raw: &RawMesh3D, axes: [bool; 3]) -> RawMesh3D {
    let sx = if axes[0] { -1.0 } else { 1.0 };
    let sy = if axes[1] { -1.0 } else { 1.0 };
    let sz = if axes[2] { -1.0 } else { 1.0 };
    let flip = axes.iter().filter(|&&b| b).count() % 2 == 1;
    let positions: Vec<[f32; 3]> = raw
        .positions
        .iter()
        .map(|&p| [p[0] * sx, p[1] * sy, p[2] * sz])
        .collect();
    let normals: Vec<[f32; 3]> = raw
        .normals
        .iter()
        .map(|&n| [n[0] * sx, n[1] * sy, n[2] * sz])
        .collect();
    let mut indices = raw.indices.clone();
    if flip {
        for tri in indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }
    RawMesh3D {
        positions,
        normals,
        indices,
    }
}

fn repeat_mesh_transform(part: &ModelPartSpec, world_coords: bool) -> Mat4 {
    let position = Vec3::from_array(part.position);
    let pivot = Vec3::from_array(part.pivot);
    let scale = Vec3::from_array(part.scale);
    let (origin, geom_pivot) = if world_coords {
        let origin = if pivot.length_squared() > 1e-8 { pivot } else { position };
        let safe_scale = scale.map(|s| if s.abs() > 1e-5 { s } else { 1.0 });
        (origin, (origin - position) / safe_scale)
    } else {
        (position + pivot, pivot)
    };
    Mat4::from_scale_rotation_translation(scale, rot_from_deg(part.rotation_deg), origin)
        * Mat4::from_translation(-geom_pivot)
}

fn build_sdf_extra_data(spec: &Model3DSpec, part: &ModelPartSpec, raw: &RawMesh3D) -> PartExtraData {
    let PartGeometrySpec::Sdf(node) = &part.geometry else {
        return PartExtraData::default();
    };
    if !part.modifiers.is_empty() {
        return PartExtraData::default();
    }
    let (sdf_ctx, sdf_mats) =
        SdfEvalContext::build(node, &part.material, spec.palette.as_deref());
    if !sdf_ctx.has_materials && !sdf_ctx.has_paint {
        return PartExtraData::default();
    }
    let subs = split_sdf_mesh_by_material(raw, node, &sdf_ctx);
    let mut non_empty: Vec<_> = subs
        .into_iter()
        .filter(|s| !s.mesh.positions.is_empty() && s.mesh.indices.len() >= 3)
        .collect();
    if non_empty.is_empty() {
        return PartExtraData::default();
    }
    let primary_pos = non_empty
        .iter()
        .position(|s| s.material_index == 0)
        .unwrap_or(0);
    let primary_sub = non_empty.remove(primary_pos);
    let primary_mat_name = sdf_mats
        .get(primary_sub.material_index as usize)
        .cloned()
        .unwrap_or_else(|| part.material.clone());
    let mut extra_data = PartExtraData {
        primary_mat: (primary_mat_name != part.material).then_some(primary_mat_name),
        primary_raw: sdf_ctx.has_materials.then_some(primary_sub.mesh),
        primary_colors: sdf_ctx.has_paint.then_some(primary_sub.vertex_colors),
        extras: Vec::with_capacity(non_empty.len()),
        ..Default::default()
    };
    for sub in non_empty {
        let mname = sdf_mats
            .get(sub.material_index as usize)
            .cloned()
            .unwrap_or_else(|| part.material.clone());
        let cols = if sdf_ctx.has_paint {
            sub.vertex_colors
        } else {
            Vec::new()
        };
        extra_data.extras.push((mname, sub.mesh, cols));
    }
    extra_data
}

fn reflect_extra_data(extra: &PartExtraData, axes: [bool; 3]) -> PartExtraData {
    PartExtraData {
        primary_mat: extra.primary_mat.clone(),
        primary_raw: extra.primary_raw.as_ref().map(|r| reflect_raw_mesh(r, axes)),
        primary_colors: extra.primary_colors.clone(),
        extras: extra
            .extras
            .iter()
            .map(|(m, r, c)| (m.clone(), reflect_raw_mesh(r, axes), c.clone()))
            .collect(),
        branch_weights: extra.branch_weights.clone(),
        branch_nodes: extra.branch_nodes.as_ref().map(|nodes| {
            nodes
                .iter()
                .map(|n| {
                    let mut nc = n.clone();
                    let bname = nc.bone.as_deref().unwrap_or(nc.name.as_str());
                    nc.bone = Some(derive_mirrored_name(bname, axes));
                    nc
                })
                .collect()
        }),
    }
}

fn expand_repeat_part(
    part: &ModelPartSpec,
    raw: RawMesh3D,
    extra: PartExtraData,
    world_coords: bool,
) -> Vec<(ModelPartSpec, RawMesh3D, PartExtraData)> {
    let Some(rep) = &part.repeat else {
        return vec![(part.clone(), raw, extra)];
    };
    match rep {
        RepeatSpec::Radial {
            count,
            axis,
            radius,
            arc_deg,
            center,
            merge,
        } => {
            let cnt = (*count).clamp(1, 128) as usize;
            let axis_n = {
                let v = Vec3::from_array(*axis).normalize_or_zero();
                if v.length_squared() > 1e-6 { v } else { Vec3::Y }
            };
            let ref_up = if axis_n.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
            let rad_dir = axis_n.cross(ref_up).normalize();
            let c = Vec3::from_array(*center);
            let full_circle = (arc_deg - 360.0).abs() < 1e-2;
            let angle_at = |k: usize| -> f32 {
                if full_circle {
                    (k as f32 / cnt as f32) * TAU
                } else if cnt > 1 {
                    (k as f32 / (cnt - 1) as f32) * arc_deg.to_radians()
                } else {
                    0.0
                }
            };

            let base_rot = rot_from_deg(part.rotation_deg);
            let base_pos = Vec3::from_array(part.position);
            let copy_part = |k| {
                let q = Quat::from_axis_angle(axis_n, angle_at(k));
                let mut copy = part.clone();
                copy.position = (c + q * (base_pos - c + rad_dir * *radius)).to_array();
                copy.rotation_deg = deg_from_rot(q * base_rot);
                copy
            };
            let base_transform = repeat_mesh_transform(part, world_coords);
            if *merge && base_transform.is_finite() && base_transform.determinant().abs() > 1e-12 {
                let base_inverse = base_transform.inverse();
                let mut combined = RawMesh3D::default();
                for k in 0..cnt {
                    let mat = base_inverse * repeat_mesh_transform(&copy_part(k), world_coords);
                    let transformed = transform_raw_mesh(&raw, mat);
                    append_raw_mesh(&mut combined, &transformed);
                }
                vec![(part.clone(), combined, PartExtraData::default())]
            } else {
                let mut out = Vec::with_capacity(cnt);
                for k in 0..cnt {
                    let mut p = copy_part(k);
                    if k > 0 {
                        p.name = format!("{}_{k}", part.name);
                    }
                    out.push((p, raw.clone(), extra.clone()));
                }
                out
            }
        }
        RepeatSpec::Linear {
            count,
            offset,
            rotation_step_deg,
            scale_step,
            merge,
        } => {
            let cnt = (*count).clamp(1, 128) as usize;
            let off = Vec3::from_array(*offset);
            let step_rot = rot_from_deg(*rotation_step_deg);
            let s_step = Vec3::from_array(*scale_step);

            if *merge {
                let mut combined = RawMesh3D::default();
                for k in 0..cnt {
                    let kf = k as f32;
                    let q = Quat::from_euler(
                        EulerRot::YXZ,
                        (rotation_step_deg[1] * kf).to_radians(),
                        (rotation_step_deg[0] * kf).to_radians(),
                        (rotation_step_deg[2] * kf).to_radians(),
                    );
                    let sc = Vec3::new(
                        s_step.x.powi(k as i32),
                        s_step.y.powi(k as i32),
                        s_step.z.powi(k as i32),
                    );
                    let mat = Mat4::from_scale_rotation_translation(sc, q, off * kf);
                    let transformed = transform_raw_mesh(&raw, mat);
                    append_raw_mesh(&mut combined, &transformed);
                }
                vec![(part.clone(), combined, PartExtraData::default())]
            } else {
                let base_rot = rot_from_deg(part.rotation_deg);
                let base_pos = Vec3::from_array(part.position);
                let base_scale = Vec3::from_array(part.scale);
                let mut out = Vec::with_capacity(cnt);
                let mut acc_rot = Quat::IDENTITY;
                for k in 0..cnt {
                    let mut p = part.clone();
                    if k > 0 {
                        p.name = format!("{}_{k}", part.name);
                    }
                    p.position = (base_pos + off * k as f32).to_array();
                    p.rotation_deg = deg_from_rot(acc_rot * base_rot);
                    p.scale = [
                        base_scale.x * s_step.x.powi(k as i32),
                        base_scale.y * s_step.y.powi(k as i32),
                        base_scale.z * s_step.z.powi(k as i32),
                    ];
                    out.push((p, raw.clone(), extra.clone()));
                    acc_rot = (acc_rot * step_rot).normalize();
                }
                out
            }
        }
    }
}

fn expand_mirror_copy(
    spec: &Model3DSpec,
    items: Vec<(ModelPartSpec, RawMesh3D, PartExtraData)>,
) -> Vec<(ModelPartSpec, RawMesh3D, PartExtraData)> {
    let existing_part_names: HashSet<String> =
        items.iter().map(|(p, _, _)| p.name.clone()).collect();
    let bone_names: HashSet<String> =
        spec.skeleton.iter().map(|b| b.name.clone()).collect();

    let mut mirrored_names: HashSet<String> = existing_part_names.clone();
    for (p, _, _) in &items {
        if let Some(mc) = &p.mirror_copy
            && mc.axes.iter().any(|&b| b)
        {
            let mname = mc
                .name
                .clone()
                .unwrap_or_else(|| derive_mirrored_name(&p.name, mc.axes));
            mirrored_names.insert(mname);
        }
    }

    let mut out = Vec::with_capacity(items.len());
    for (p, raw, extra) in items {
        let mc_opt = p.mirror_copy.clone();
        out.push((p.clone(), raw.clone(), extra.clone()));
        if let Some(MirrorCopySpec { axes, name }) = mc_opt
            && axes.iter().any(|&b| b)
        {
            let mut mp = p.clone();
            mp.name = name.unwrap_or_else(|| derive_mirrored_name(&p.name, axes));
            mp.mirror_copy = None;
            let sx = if axes[0] { -1.0 } else { 1.0 };
            let sy = if axes[1] { -1.0 } else { 1.0 };
            let sz = if axes[2] { -1.0 } else { 1.0 };
            mp.position = [mp.position[0] * sx, mp.position[1] * sy, mp.position[2] * sz];
            mp.pivot = [mp.pivot[0] * sx, mp.pivot[1] * sy, mp.pivot[2] * sz];
            mp.rotation_deg = deg_from_rot(reflect_quat_axes(rot_from_deg(mp.rotation_deg), axes));
            if let Some(ref parent_name) = mp.parent {
                let candidate = derive_mirrored_name(parent_name, axes);
                if mirrored_names.contains(&candidate) || bone_names.contains(&candidate) {
                    mp.parent = Some(candidate);
                }
            }
            if let Some(SkinBindSpec::RigidBone(ref bn)) = mp.skin_bind {
                let candidate = derive_mirrored_name(bn, axes);
                if bone_names.contains(&candidate) {
                    mp.skin_bind = Some(SkinBindSpec::RigidBone(candidate));
                }
            }
            crate::attach::mirror_attach_if_needed(&mut mp, axes, &mirrored_names, &bone_names);
            let mraw = reflect_raw_mesh(&raw, axes);
            let mextra = reflect_extra_data(&extra, axes);
            out.push((mp, mraw, mextra));
        }
    }
    out
}

fn boundary_edge_count(indices: &[u32]) -> usize {
    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::new();
    for tri in indices.chunks_exact(3) {
        for &(a, b) in &[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = (a.min(b), a.max(b));
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    edge_counts.values().filter(|&&c| c == 1).count()
}

fn aabb_gap(a_min: Vec3, a_max: Vec3, b_min: Vec3, b_max: Vec3) -> f32 {
    let d = (a_min - b_max).max(b_min - a_max).max(Vec3::ZERO);
    d.length()
}

fn collect_compile_warnings(
    spec: &Model3DSpec,
    expanded: &[(ModelPartSpec, RawMesh3D)],
    processed: &[ProcessedPartMesh],
    part_aabbs: &[(Vec3, Vec3)],
    world_mats: &[Mat4],
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
) -> Vec<String> {
    let mut warnings = Vec::new();

    for (part, raw) in expanded {
        let b_edges = boundary_edge_count(&raw.indices);
        let det_sign = if part.scale[0] * part.scale[1] * part.scale[2] < 0.0 {
            -1.0
        } else {
            1.0
        };
        let vol = signed_volume(raw) * det_sign;
        if b_edges <= 4 && vol < -1e-6 {
            warnings.push(format!(
                "Part '{}' has negative signed volume ({vol:.5}); triangles may have inside-out winding",
                part.name
            ));
        }
    }

    for (i, part) in processed.iter().enumerate() {
        let (pmin, pmax) = part_aabbs[i];
        if !pmin.x.is_finite() || !pmax.x.is_finite() {
            continue;
        }
        let ext = pmax - pmin;
        let max_dim = ext.x.max(ext.y).max(ext.z);
        let tri_count = (part.indices.len()
            + part
                .extra_primitives
                .iter()
                .map(|e| e.indices.len())
                .sum::<usize>())
            / 3;
        if (max_dim < 0.12 && tri_count > 300) || (max_dim < 0.18 && tri_count > 600) {
            warnings.push(format!(
                "Tiny part '{}' (size {max_dim:.3}m) has excessive triangles ({tri_count} tris); lower resolution or segments",
                part.name
            ));
        }
    }

    if processed.len() > 1 {
        let diag = (Vec3::from_array(aabb_max) - Vec3::from_array(aabb_min))
            .length()
            .max(0.25);
        let tol = (diag * 0.03).max(0.035);
        let n = processed.len();
        let mut adj = vec![Vec::new(); n];
        let mut min_gaps = vec![f32::INFINITY; n];
        for i in 0..n {
            for j in (i + 1)..n {
                let g = aabb_gap(
                    part_aabbs[i].0,
                    part_aabbs[i].1,
                    part_aabbs[j].0,
                    part_aabbs[j].1,
                );
                min_gaps[i] = min_gaps[i].min(g);
                min_gaps[j] = min_gaps[j].min(g);
                if g <= tol {
                    adj[i].push(j);
                    adj[j].push(i);
                }
            }
        }
        let mut comp_id = vec![usize::MAX; n];
        let mut comp_sizes = Vec::new();
        for i in 0..n {
            if comp_id[i] != usize::MAX {
                continue;
            }
            let cid = comp_sizes.len();
            let mut stack = vec![i];
            comp_id[i] = cid;
            let mut sz = 0usize;
            while let Some(cur) = stack.pop() {
                sz += 1;
                for &nb in &adj[cur] {
                    if comp_id[nb] == usize::MAX {
                        comp_id[nb] = cid;
                        stack.push(nb);
                    }
                }
            }
            comp_sizes.push(sz);
        }
        if comp_sizes.len() > 1 {
            let main_cid = comp_sizes
                .iter()
                .enumerate()
                .max_by_key(|&(_, sz)| sz)
                .map(|(cid, _)| cid)
                .unwrap_or(0);
            for i in 0..n {
                if comp_id[i] != main_cid {
                    warnings.push(format!(
                        "Part '{}' appears floating/disconnected from main body (gap {:.3}m > {:.3}m)",
                        processed[i].name, min_gaps[i], tol
                    ));
                }
            }
        }
    }

    let part_parents: HashMap<&str, Option<&str>> = processed
        .iter()
        .map(|p| (p.name.as_str(), p.parent.as_deref()))
        .collect();
    let bone_parents: HashMap<&str, Option<&str>> = spec
        .skeleton
        .iter()
        .map(|b| (b.name.as_str(), b.parent.as_deref()))
        .collect();
    let has_skeleton = !spec.skeleton.is_empty();

    let is_unparented = |name: &str| -> Option<bool> {
        if has_skeleton && let Some(bp) = bone_parents.get(name) {
            return Some(bp.is_none());
        }
        part_parents.get(name).map(|pp| pp.is_none())
    };

    for (clip_name, clip) in &spec.animations {
        let Some(preset) = &clip.preset else {
            continue;
        };
        match preset {
            ModelAnimPresetSpec::WalkBiped {
                left_leg,
                right_leg,
                left_arm,
                right_arm,
                left_knee,
                right_knee,
                left_elbow,
                right_elbow,
                ..
            }
            | ModelAnimPresetSpec::RunBiped {
                left_leg,
                right_leg,
                left_arm,
                right_arm,
                left_knee,
                right_knee,
                left_elbow,
                right_elbow,
                ..
            } => {
                for limb in [
                    Some(left_leg.as_str()),
                    Some(right_leg.as_str()),
                    left_arm.as_deref(),
                    right_arm.as_deref(),
                    left_knee.as_deref(),
                    right_knee.as_deref(),
                    left_elbow.as_deref(),
                    right_elbow.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    if is_unparented(limb) == Some(true) {
                        warnings.push(format!(
                            "Animation '{clip_name}' animates unparented limb '{limb}'; set parent or attach to skeleton"
                        ));
                    }
                }
            }
            ModelAnimPresetSpec::IdleBreathe { parts, .. } => {
                if parts.len() > 1 {
                    let unparented: Vec<&str> = parts
                        .iter()
                        .filter(|p| is_unparented(p.as_str()) == Some(true))
                        .map(String::as_str)
                        .collect();
                    if unparented.len() > 1 {
                        warnings.push(format!(
                            "Animation '{clip_name}' uses IdleBreathe on multiple unparented parts ({})",
                            unparented.join(", ")
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    warnings.extend(model_audit::audit_compiled_model(
        spec,
        processed,
        part_aabbs,
        world_mats,
    ));

    warnings
}

pub fn compile_spec(spec: &Model3DSpec) -> Result<CompiledModel3D, MeshGenError> {
    compile_spec_with_root(spec, None)
}

fn apply_auto_rig(spec: &mut Model3DSpec) {
    if !spec.auto_rig || !spec.skeleton.is_empty() {
        return;
    }
    let Some(metrics) = spec
        .parts
        .iter()
        .find_map(|p| humanoid_metrics_from_geometry(&p.geometry))
    else {
        return;
    };
    spec.skeleton = crate::humanoid::build_humanoid_skeleton(&metrics);
    for part in &mut spec.parts {
        if part.skin_bind.is_some() {
            continue;
        }
        match &part.geometry {
            PartGeometrySpec::HumanoidBody { part_mode, .. } => {
                use crate::humanoid::HumanoidPartMode::*;
                let bind = match part_mode {
                    HeadAndNeck => SkinBindSpec::RigidBone(String::from("head")),
                    HandLeft => SkinBindSpec::RigidBone(String::from("hand_l")),
                    HandRight => SkinBindSpec::RigidBone(String::from("hand_r")),
                    FootLeft => SkinBindSpec::RigidBone(String::from("foot_l")),
                    FootRight => SkinBindSpec::RigidBone(String::from("foot_r")),
                    _ => SkinBindSpec::AutoSmooth {
                        falloff: 0.16,
                        max_bones: 4,
                        bones: Vec::new(),
                    },
                };
                part.skin_bind = Some(bind);
            }
            PartGeometrySpec::Garment { kind, .. } => {
                use crate::garment::{BootSide, GarmentKind};
                let bones = match kind {
                    GarmentKind::Top { .. } => [
                        "pelvis",
                        "spine",
                        "chest",
                        "neck",
                        "shoulder_l",
                        "upper_arm_l",
                        "forearm_l",
                        "shoulder_r",
                        "upper_arm_r",
                        "forearm_r",
                    ]
                    .iter()
                    .map(|s| String::from(*s))
                    .collect(),
                    GarmentKind::Pants { .. } => ["pelvis", "thigh_l", "shin_l", "thigh_r", "shin_r"]
                        .iter()
                        .map(|s| String::from(*s))
                        .collect(),
                    GarmentKind::Boot { side, .. } => match side {
                        BootSide::Left => vec![String::from("shin_l"), String::from("foot_l")],
                        BootSide::Right => vec![String::from("shin_r"), String::from("foot_r")],
                        BootSide::Both => ["shin_l", "foot_l", "shin_r", "foot_r"]
                            .iter()
                            .map(|s| String::from(*s))
                            .collect(),
                    },
                    GarmentKind::Belt { .. } => {
                        vec![String::from("pelvis"), String::from("spine")]
                    }
                    GarmentKind::Cape { .. } => {
                        vec![String::from("spine"), String::from("chest"), String::from("neck")]
                    }
                };
                part.skin_bind = Some(SkinBindSpec::AutoSmooth {
                    falloff: 0.16,
                    max_bones: 4,
                    bones,
                });
            }
            PartGeometrySpec::PleatedSkirt { .. } => {
                part.skin_bind = Some(SkinBindSpec::AutoSmooth {
                    falloff: 0.16,
                    max_bones: 4,
                    bones: vec![String::from("pelvis"), String::from("thigh_l"), String::from("thigh_r")],
                });
            }
            PartGeometrySpec::StylizedHead { .. }
            | PartGeometrySpec::HairLayer { .. }
            | PartGeometrySpec::HairLock { .. }
            | PartGeometrySpec::HairAhoge { .. }
            | PartGeometrySpec::AnimalEar { .. }
            | PartGeometrySpec::EarTuft { .. }
            | PartGeometrySpec::EyePair { .. }
            | PartGeometrySpec::StylizedMuzzle { .. } => {
                part.skin_bind = Some(SkinBindSpec::RigidBone(String::from("head")));
            }
            _ => {}
        }
    }
}

pub fn compile_spec_with_root(
    spec: &Model3DSpec,
    project_root: Option<&Path>,
) -> Result<CompiledModel3D, MeshGenError> {
    if spec.parts.is_empty() {
        return Err(MeshGenError::EmptyModel);
    }
    let mut eff_spec = spec.clone();
    apply_auto_rig(&mut eff_spec);
    let spec = &eff_spec;

    let mut source_meshes = Vec::with_capacity(spec.parts.len());
    let mut source_extras = Vec::with_capacity(spec.parts.len());
    for part in &spec.parts {
        let (raw, extra) = build_part_data(spec, part);
        if raw.positions.is_empty() || raw.indices.len() < 3 {
            return Err(MeshGenError::EmptyPart(part.name.clone()));
        }
        source_meshes.push(raw);
        source_extras.push(extra);
    }
    let triangle_budget = spec.target_triangles;
    if let Some(target) = triangle_budget {
        let limits = triangle_budget::allocate(spec, &source_meshes, target);
        for ((part, raw), (extra, limit)) in spec
            .parts
            .iter()
            .zip(&mut source_meshes)
            .zip(source_extras.iter_mut().zip(limits))
        {
            if raw.indices.len() / 3 > limit as usize {
                if let PartGeometrySpec::Sdf(node) = &part.geometry
                    && part.modifiers.is_empty()
                {
                    let (sdf_ctx, _) =
                        SdfEvalContext::build(node, &part.material, spec.palette.as_deref());
                    if !sdf_ctx.has_materials
                        && !sdf_ctx.has_paint
                        && let Some(mesh) = round_mesh::build(
                            node, part.resolution.unwrap_or(spec.resolution), Some(limit),
                        )
                    {
                        *raw = mesh;
                        continue;
                    }
                }
                let mut simplified = decimate_qem(raw, limit);
                if simplified.indices.len() >= 3 {
                    if let PartGeometrySpec::Sdf(node) = &part.geometry
                        && part.modifiers.is_empty()
                        && sdf3d::has_smooth_surface(node)
                    {
                        for (position, normal) in simplified.positions.iter().zip(&mut simplified.normals) {
                            *normal = sdf3d::sdf_normal(node, Vec3::from_array(*position)).to_array();
                        }
                    }
                    *raw = simplified;
                    extra.branch_weights = None;
                }
            }
        }
    }
    for ((part, raw), extra) in spec.parts.iter().zip(&source_meshes).zip(&mut source_extras) {
        if matches!(part.geometry, PartGeometrySpec::Sdf(_)) {
            *extra = build_sdf_extra_data(spec, part, raw);
        }
    }
    let expanded_pre_mirror: Vec<_> = spec
        .parts
        .iter()
        .zip(source_meshes.into_iter().zip(source_extras))
        .flat_map(|(part, (raw, extra))| expand_repeat_part(part, raw, extra, spec.world_coords))
        .collect();
    let mut expanded = expand_mirror_copy(spec, expanded_pre_mirror);
    let mut expanded_base: Vec<(ModelPartSpec, RawMesh3D)> = expanded
        .iter()
        .map(|(p, r, _)| (p.clone(), r.clone()))
        .collect();

    let (world_mats, geom_pivots, convert_to_local) =
        crate::attach::resolve_part_transforms(&expanded_base, &spec.skeleton, spec.world_coords);
    crate::attach::apply_conform_surface_attachments(&mut expanded_base, &world_mats, &geom_pivots);
    for (dst, (_, src_raw)) in expanded.iter_mut().zip(expanded_base.iter()) {
        dst.1 = src_raw.clone();
    }

    let bone_name_to_idx: HashMap<String, usize> = if spec.skeleton.is_empty() {
        HashMap::new()
    } else {
        // INVARIANT: Must use `prepare_skeleton`'s sorted joint index map to match GLB `JOINTS_0`.
        crate::rig_skin::prepare_skeleton(&spec.skeleton, 0.0)
            .0
            .name_to_idx
    };

    let mut processed: Vec<ProcessedPartMesh> = Vec::with_capacity(expanded.len());
    let mut total_verts = 0usize;
    let mut total_tris = 0usize;

    for (idx, (part, raw, extra)) in expanded.iter().enumerate() {
        let primary_mat = extra
            .primary_mat
            .clone()
            .unwrap_or_else(|| part.material.clone());
        let primary_raw = extra.primary_raw.as_ref().unwrap_or(raw);
        let decal_layout = spec.materials.get(&primary_mat).map_or_else(
            DecalLayout::default,
            |material| DecalLayout::new(material.decals.iter().map(|decal| decal.projection)),
        );
        let exact_sw: Option<Vec<VertexSkinWeights>> = if let (Some(nw), Some(bnodes)) =
            (extra.branch_weights.as_ref(), extra.branch_nodes.as_ref())
            && !bone_name_to_idx.is_empty()
            && primary_raw.positions.len() == nw.len()
        {
            branch_weights_to_skin(nw, bnodes, &bone_name_to_idx)
        } else {
            None
        };
        let extra_raw: Vec<(&str, &RawMesh3D, Option<&[[f32; 4]]>, DecalLayout)> = extra
            .extras
            .iter()
            .map(|(mname, eraw, cols)| {
                let dlayout = spec.materials.get(mname).map_or_else(
                    DecalLayout::default,
                    |material| DecalLayout::new(material.decals.iter().map(|d| d.projection)),
                );
                let cols_opt = (!cols.is_empty()).then_some(cols.as_slice());
                (mname.as_str(), eraw, cols_opt, dlayout)
            })
            .collect();
        let pm = finalize_part_mesh_full(
            primary_raw,
            part.name.clone(),
            part.parent.clone(),
            geom_pivots[idx],
            part.position,
            part.rotation_deg,
            part.scale,
            primary_mat,
            part.uv_projection,
            decal_layout,
            part.skin_bind.clone(),
            false,
            extra.primary_colors.as_deref(),
            exact_sw.as_deref(),
            &extra_raw,
        );
        total_verts += pm.vertices.len()
            + pm.extra_primitives.iter().map(|e| e.vertices.len()).sum::<usize>();
        total_tris += (pm.indices.len()
            + pm.extra_primitives.iter().map(|e| e.indices.len()).sum::<usize>())
            / 3;
        processed.push(pm);
    }

    if convert_to_local {
        let part_idx_map: HashMap<String, usize> = processed
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.clone(), i))
            .collect();
        let bone_head_map: HashMap<String, Vec3> = spec
            .skeleton
            .iter()
            .map(|b| (b.name.clone(), Vec3::from_array(b.head)))
            .collect();

        for (i, pm) in processed.iter_mut().enumerate() {
            let parent_world = if let Some(ref pname) = pm.parent {
                if let Some(&pi) = part_idx_map.get(pname)
                    && pi != i
                {
                    world_mats[pi]
                } else if let Some(&bh) = bone_head_map.get(pname) {
                    Mat4::from_translation(bh)
                } else {
                    Mat4::IDENTITY
                }
            } else {
                Mat4::IDENTITY
            };
            let local_mat = parent_world.inverse() * world_mats[i];
            let (ls, lr, lt) = local_mat.to_scale_rotation_translation();
            pm.position = lt.to_array();
            pm.rotation_deg = deg_from_rot(lr);
            pm.scale = ls.to_array();
        }
    }

    let assembled_world_mats = compute_part_world_transforms(&processed, &spec.skeleton);
    if spec.bake_ao && spec.ao_mode != AoMode::Off {
        let is_unlit: Vec<bool> = processed
            .iter()
            .map(|p| spec.materials.get(&p.material_name).is_some_and(|m| m.unlit))
            .collect();
        let is_transparent: Vec<bool> = processed
            .iter()
            .map(|p| {
                spec.materials
                    .get(&p.material_name)
                    .is_some_and(|m| m.alpha_mode == MaterialAlphaMode3D::Blend)
            })
            .collect();
        bake_assembled_contact_ao(
            &mut processed,
            &assembled_world_mats,
            &is_unlit,
            &is_transparent,
            spec.ao_mode,
            spec.character,
        );
    }

    for part in &mut processed {
        if let Some(mat) = spec.materials.get(&part.material_name)
            && !mat.unlit
            && (mat.edge_wear > 1e-4 || mat.cavity_strength > 1e-4)
        {
            apply_surface_curvature_to_part(part, mat.edge_wear, mat.cavity_strength);
        }
    }

    let (mut aabb_min, mut aabb_max, mut part_aabbs) =
        compute_assembled_aabb_with_mats(&processed, &assembled_world_mats);
    let mut anchor_dy = 0.0_f32;
    if spec.anchor_to_ground && aabb_min[1].is_finite() && aabb_min[1].abs() > 1e-6 {
        let names: HashSet<String> = processed.iter().map(|p| p.name.clone()).collect();
        let bone_names: HashSet<String> =
            spec.skeleton.iter().map(|b| b.name.clone()).collect();
        anchor_dy = -aabb_min[1];
        for p in &mut processed {
            let is_root = p
                .parent
                .as_deref()
                .is_none_or(|pn| !names.contains(pn) && !bone_names.contains(pn));
            if is_root {
                p.position[1] += anchor_dy;
            }
        }
        for (bmin, bmax) in &mut part_aabbs {
            bmin.y += anchor_dy;
            bmax.y += anchor_dy;
        }
        aabb_min[1] += anchor_dy;
        aabb_max[1] += anchor_dy;
    }

    let audit_mats: Vec<Mat4> = if anchor_dy.abs() > 1e-6 {
        let shift = Mat4::from_translation(Vec3::Y * anchor_dy);
        assembled_world_mats.iter().map(|m| shift * *m).collect()
    } else {
        assembled_world_mats.clone()
    };
    let mut warnings = collect_compile_warnings(
        spec,
        &expanded_base,
        &processed,
        &part_aabbs,
        &audit_mats,
        aabb_min,
        aabb_max,
    );
    if let Some(target) = triangle_budget
        && total_tris > target as usize
    {
        warnings.push(format!(
            "Model exported {total_tris} triangles (target {target}). Mesh boundaries or part minimums prevented further simplification."
        ));
    }
    let part_triangles: Vec<(String, usize)> = processed
        .iter()
        .map(|p| {
            let tris = (p.indices.len()
                + p.extra_primitives
                    .iter()
                    .map(|e| e.indices.len())
                    .sum::<usize>())
                / 3;
            (p.name.clone(), tris)
        })
        .collect();
    let (glb_bytes, export_warnings, animation_clips) =
        export_to_glb_report(spec, &processed, project_root, anchor_dy);
    warnings.extend(export_warnings);

    Ok(CompiledModel3D {
        glb_bytes,
        vertex_count: total_verts,
        triangle_count: total_tris,
        part_count: processed.len(),
        material_count: spec.materials.len().max(1),
        aabb_min,
        aabb_max,
        part_triangles,
        animation_clips,
        warnings,
    })
}

pub(crate) fn compute_part_world_transforms(parts: &[ProcessedPartMesh], skeleton: &[BoneSpec]) -> Vec<Mat4> {
    let n = parts.len();
    let mut name_to_idx: HashMap<&str, usize> = HashMap::with_capacity(n);
    for (i, p) in parts.iter().enumerate() {
        name_to_idx.insert(p.name.as_str(), i);
    }
    let bone_head: HashMap<&str, Vec3> = skeleton
        .iter()
        .map(|b| (b.name.as_str(), Vec3::from_array(b.head)))
        .collect();
    let locals: Vec<Mat4> = parts
        .iter()
        .map(|p| {
            Mat4::from_scale_rotation_translation(
                Vec3::from_array(p.scale),
                rot_from_deg(p.rotation_deg),
                Vec3::from_array(p.position),
            )
        })
        .collect();

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut chain = Vec::new();
        let mut cur = Some(i);
        let mut depth = 0usize;
        let mut bone_offset = Vec3::ZERO;
        while let Some(idx) = cur
            && depth < 64
        {
            chain.push(idx);
            if let Some(pn) = parts[idx].parent.as_deref() {
                if let Some(&pi) = name_to_idx.get(pn)
                    && pi != idx
                {
                    cur = Some(pi);
                } else {
                    if let Some(&bh) = bone_head.get(pn) {
                        bone_offset = bh;
                    }
                    cur = None;
                }
            } else {
                cur = None;
            }
            depth += 1;
        }
        let mut world = Mat4::from_translation(bone_offset);
        for &idx in chain.iter().rev() {
            world *= locals[idx];
        }
        out.push(world);
    }
    out
}

pub(crate) fn compute_assembled_aabb_with_mats(
    parts: &[ProcessedPartMesh],
    world_mats: &[Mat4],
) -> ([f32; 3], [f32; 3], Vec<(Vec3, Vec3)>) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut part_aabbs = Vec::with_capacity(parts.len());

    for (i, part) in parts.iter().enumerate() {
        let world = world_mats.get(i).copied().unwrap_or(Mat4::IDENTITY);
        let mut pmin = Vec3::splat(f32::INFINITY);
        let mut pmax = Vec3::splat(f32::NEG_INFINITY);
        for v in part
            .vertices
            .iter()
            .chain(part.extra_primitives.iter().flat_map(|e| e.vertices.iter()))
        {
            let wp = world.transform_point3(Vec3::from_array(v.pos));
            pmin = pmin.min(wp);
            pmax = pmax.max(wp);
            bmin = bmin.min(wp);
            bmax = bmax.max(wp);
        }
        part_aabbs.push((pmin, pmax));
    }
    if !bmin.x.is_finite() {
        return ([0.0; 3], [0.0; 3], part_aabbs);
    }
    (bmin.to_array(), bmax.to_array(), part_aabbs)
}

pub fn compile_ron_to_glb(ron_str: &str) -> Result<CompiledModel3D, MeshGenError> {
    let spec = Model3DSpec::from_ron(ron_str)?;
    compile_spec(&spec)
}


#[cfg(test)]
mod tests;
