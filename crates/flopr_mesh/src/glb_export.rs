use crate::decal::{composite_material_texture_png, srgb_to_linear};
use crate::pbr_maps::{generate_pattern_mr_png, generate_pattern_normal_png};
use crate::rig_skin::{PreparedSkeleton, SkinBindSpec, compute_part_skinning, prepare_skeleton};
use crate::spec::{
    MaterialAlphaMode3D, Model3DSpec, ModelAnimClipSpec, ModelAnimPresetSpec, ModelAnimTrackSpec,
    resolve_color_srgb,
};
use crate::uv_ao::ProcessedPartMesh;
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

struct BinPacker {
    buf: Vec<u8>,
    buffer_views: Vec<Value>,
    accessors: Vec<Value>,
}

impl BinPacker {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            buffer_views: Vec::new(),
            accessors: Vec::new(),
        }
    }

    fn pad4(&mut self) {
        while self.buf.len() % 4 != 0 {
            self.buf.push(0);
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> usize {
        self.pad4();
        let offset = self.buf.len();
        self.buf.extend_from_slice(bytes);
        let view_idx = self.buffer_views.len();
        self.buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": bytes.len(),
        }));
        view_idx
    }

    fn push_f32_vec(
        &mut self,
        data: &[f32],
        count: usize,
        acc_type: &str,
        min_max: Option<(Vec<f32>, Vec<f32>)>,
    ) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 4);
        for &v in data {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        let view = self.push_bytes(&raw);
        let acc_idx = self.accessors.len();
        let mut obj = json!({
            "bufferView": view,
            "componentType": 5126,
            "count": count,
            "type": acc_type,
        });
        if let Some((mn, mx)) = min_max {
            obj["min"] = json!(mn);
            obj["max"] = json!(mx);
        }
        self.accessors.push(obj);
        acc_idx
    }

    fn push_u16_vec4(&mut self, data: &[[u16; 4]]) -> usize {
        let mut raw = Vec::with_capacity(data.len() * 8);
        for v in data {
            for &elem in v {
                raw.extend_from_slice(&elem.to_le_bytes());
            }
        }
        let view = self.push_bytes(&raw);
        let acc_idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5123,
            "count": data.len(),
            "type": "VEC4",
        }));
        acc_idx
    }

    fn push_mat4_vec(&mut self, mats: &[[f32; 16]]) -> usize {
        let mut raw = Vec::with_capacity(mats.len() * 64);
        for m in mats {
            for &v in m {
                raw.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = self.push_bytes(&raw);
        let acc_idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": mats.len(),
            "type": "MAT4",
        }));
        acc_idx
    }

    fn push_u32_indices(&mut self, indices: &[u32]) -> usize {
        let mut raw = Vec::with_capacity(indices.len() * 4);
        for &v in indices {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        let view = self.push_bytes(&raw);
        let acc_idx = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": view,
            "componentType": 5125,
            "count": indices.len(),
            "type": "SCALAR",
        }));
        acc_idx
    }
}

fn part_local_matrix(part: &ProcessedPartMesh) -> Mat4 {
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        part.rotation_deg[1].to_radians(),
        part.rotation_deg[0].to_radians(),
        part.rotation_deg[2].to_radians(),
    );
    Mat4::from_scale_rotation_translation(
        Vec3::from_array(part.scale),
        rot,
        Vec3::from_array(part.position),
    )
}

fn compute_part_world_matrices(
    parts: &[ProcessedPartMesh],
    skel: &PreparedSkeleton,
) -> Vec<Mat4> {
    let n = parts.len();
    let mut name_to_idx = HashMap::with_capacity(n);
    for (i, p) in parts.iter().enumerate() {
        name_to_idx.insert(p.name.as_str(), i);
    }
    let locals: Vec<Mat4> = parts.iter().map(part_local_matrix).collect();
    let mut worlds = vec![Mat4::IDENTITY; n];
    for i in 0..n {
        let mut chain = Vec::new();
        let mut cur = Some(i);
        let mut depth = 0usize;
        let mut bone_root: Option<Mat4> = None;
        while let Some(idx) = cur
            && depth < 64
        {
            chain.push(idx);
            if let Some(p_name) = parts[idx].parent.as_deref() {
                if let Some(&pi) = name_to_idx.get(p_name)
                    && pi != idx
                {
                    cur = Some(pi);
                } else {
                    if let Some(&bi) = skel.name_to_idx.get(p_name) {
                        bone_root = Some(Mat4::from_translation(skel.bones[bi].head_world));
                    }
                    cur = None;
                }
            } else {
                cur = None;
            }
            depth += 1;
        }
        let mut w = bone_root.unwrap_or(Mat4::IDENTITY);
        for &idx in chain.iter().rev() {
            w *= locals[idx];
        }
        worlds[i] = w;
    }
    worlds
}

pub fn export_to_glb(spec: &Model3DSpec, parts: &[ProcessedPartMesh]) -> Vec<u8> {
    export_to_glb_with_root(spec, parts, None)
}

pub fn export_to_glb_with_root(
    spec: &Model3DSpec,
    parts: &[ProcessedPartMesh],
    project_root: Option<&std::path::Path>,
) -> Vec<u8> {
    export_to_glb_report(spec, parts, project_root, 0.0).0
}

pub(crate) fn export_to_glb_report(
    spec: &Model3DSpec,
    parts: &[ProcessedPartMesh],
    project_root: Option<&std::path::Path>,
    anchor_y_offset: f32,
) -> (Vec<u8>, Vec<String>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut packer = BinPacker::new();
    let mut images_json = Vec::new();
    let mut textures_json = Vec::new();
    let mut samplers_json = Vec::new();
    let mut nearest_sampler_idx: Option<usize> = None;
    let mut materials_json = Vec::new();
    let mut mat_map: HashMap<String, usize> = HashMap::new();
    let mut used_emissive_strength = false;
    let mut used_unlit = false;
    let mut used_clearcoat = false;

    let mut ordered_mats: BTreeMap<String, _> = spec.materials.clone();
    for p in parts {
        ordered_mats.entry(p.material_name.clone()).or_default();
        for ep in &p.extra_primitives {
            ordered_mats.entry(ep.material_name.clone()).or_default();
        }
    }

    for (name, mat) in &ordered_mats {
        let mat_idx = materials_json.len();
        mat_map.insert(name.clone(), mat_idx);

        let mut push_png_tex = |png_opt: Option<Vec<u8>>, sampler_idx: Option<usize>| -> Option<usize> {
            let png = png_opt?;
            let bv = packer.push_bytes(&png);
            let img_idx = images_json.len();
            images_json.push(json!({
                "bufferView": bv,
                "mimeType": "image/png",
            }));
            let ti = textures_json.len();
            let mut tex_obj = json!({
                "source": img_idx,
            });
            if let Some(si) = sampler_idx {
                tex_obj["sampler"] = json!(si);
            }
            textures_json.push(tex_obj);
            Some(ti)
        };

        let albedo_sampler = if mat.pixel_art {
            let si = *nearest_sampler_idx.get_or_insert_with(|| {
                let idx = samplers_json.len();
                samplers_json.push(json!({
                    "magFilter": 9728,
                    "minFilter": 9728,
                    "wrapS": 10497,
                    "wrapT": 10497,
                }));
                idx
            });
            Some(si)
        } else {
            None
        };

        let (tex_bytes, tex_warnings) =
            composite_material_texture_png(name, mat, spec.palette.as_deref(), project_root);
        warnings.extend(tex_warnings);
        let tex_idx = push_png_tex(tex_bytes, albedo_sampler);
        let normal_tex_idx = push_png_tex(generate_pattern_normal_png(mat), None);
        let mr_tex_idx = push_png_tex(generate_pattern_mr_png(mat), None);

        // INVARIANT: glTF 2.0 wire spec requires linear `baseColorFactor` and `emissiveFactor`,
        // whereas `flopr_mesh` palettes and material specs store sRGB `[0.0..1.0]`.
        let base_srgb = if tex_idx.is_some() {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            resolve_color_srgb(&mat.color, spec.palette.as_deref())
        };
        let base_linear = [
            srgb_to_linear(base_srgb[0]),
            srgb_to_linear(base_srgb[1]),
            srgb_to_linear(base_srgb[2]),
            base_srgb[3],
        ];

        // When `mr_tex_idx` carries full calibrated roughness in G, set `roughnessFactor` = 1.0 so glTF scales accurately.
        let roughness_factor = if mr_tex_idx.is_some() {
            1.0
        } else {
            mat.roughness.clamp(0.04, 1.0)
        };
        let mut pbr = json!({
            "baseColorFactor": base_linear,
            "metallicFactor": mat.metallic.clamp(0.0, 1.0),
            "roughnessFactor": roughness_factor,
        });
        if let Some(ti) = tex_idx {
            pbr["baseColorTexture"] = json!({ "index": ti });
        }
        if let Some(ti) = mr_tex_idx {
            pbr["metallicRoughnessTexture"] = json!({ "index": ti });
        }

        let mut mat_obj = json!({
            "name": name,
            "pbrMetallicRoughness": pbr,
        });
        if let Some(ti) = normal_tex_idx {
            mat_obj["normalTexture"] = json!({ "index": ti, "scale": 1.0 });
        }
        let mut em_strength_used = false;
        if let Some(ref em) = mat.emissive {
            let ec = resolve_color_srgb(em, spec.palette.as_deref());
            mat_obj["emissiveFactor"] = json!([
                srgb_to_linear(ec[0]),
                srgb_to_linear(ec[1]),
                srgb_to_linear(ec[2]),
            ]);
            let s = mat.emissive_strength.max(0.0);
            if (s - 1.0).abs() > 1e-4 {
                mat_obj["extensions"] = json!({
                    "KHR_materials_emissive_strength": {
                        "emissiveStrength": s,
                    }
                });
                used_emissive_strength = true;
                em_strength_used = true;
            }
        }
        if mat.unlit {
            mat_obj["extensions"]["KHR_materials_unlit"] = json!({});
            used_unlit = true;
        }
        if mat.clearcoat > 0.0 {
            mat_obj["extensions"]["KHR_materials_clearcoat"] = json!({
                "clearcoatFactor": mat.clearcoat.clamp(0.0, 1.0),
                "clearcoatRoughnessFactor": mat.clearcoat_roughness.clamp(0.04, 1.0),
            });
            used_clearcoat = true;
        }
        match mat.alpha_mode {
            MaterialAlphaMode3D::Opaque => {}
            MaterialAlphaMode3D::Mask => {
                mat_obj["alphaMode"] = json!("MASK");
                mat_obj["alphaCutoff"] = json!(mat.alpha_cutoff.clamp(0.0, 1.0));
            }
            MaterialAlphaMode3D::Blend => {
                mat_obj["alphaMode"] = json!("BLEND");
            }
        }
        if mat.double_sided {
            mat_obj["doubleSided"] = json!(true);
        }

        // INVARIANT: Custom `flopr_*` extras store sRGB directly to match `Material3D` on import.
        let mut extras = serde_json::Map::new();
        if mat.toon_steps > 0 || mat.rim_strength > 0.0 {
            extras.insert(String::from("flopr_toon_steps"), json!(mat.toon_steps));
            extras.insert(
                String::from("flopr_rim_strength"),
                json!(mat.rim_strength.max(0.0)),
            );
            extras.insert(String::from("flopr_rim_color"), json!(mat.rim_color));
        }
        if mat.diffuse_wrap > 0.0 {
            extras.insert(
                String::from("flopr_diffuse_wrap"),
                json!(mat.diffuse_wrap.clamp(0.0, 1.0)),
            );
        }
        if let Some(ref sc) = mat.shadow_color {
            let sc_srgb = resolve_color_srgb(sc, spec.palette.as_deref());
            extras.insert(
                String::from("flopr_shadow_color"),
                json!([sc_srgb[0], sc_srgb[1], sc_srgb[2]]),
            );
        }
        if mat.outline_width > 0.0 {
            extras.insert(
                String::from("flopr_outline_width"),
                json!(mat.outline_width.max(0.0)),
            );
            extras.insert(String::from("flopr_outline_color"), json!(mat.outline_color));
        }
        if em_strength_used {
            extras.insert(
                String::from("flopr_emissive_strength"),
                json!(mat.emissive_strength.max(0.0)),
            );
        }
        if mat.clearcoat > 0.0 {
            extras.insert(
                String::from("flopr_clearcoat"),
                json!(mat.clearcoat.clamp(0.0, 1.0)),
            );
            extras.insert(
                String::from("flopr_clearcoat_roughness"),
                json!(mat.clearcoat_roughness.clamp(0.04, 1.0)),
            );
        }
        if mat.subsurface > 0.0 {
            extras.insert(
                String::from("flopr_subsurface"),
                json!(mat.subsurface.clamp(0.0, 1.0)),
            );
            let sss_hex = mat.subsurface_color.as_deref().unwrap_or("#ff5940");
            let sss_srgb = resolve_color_srgb(sss_hex, spec.palette.as_deref());
            extras.insert(
                String::from("flopr_subsurface_color"),
                json!([sss_srgb[0], sss_srgb[1], sss_srgb[2]]),
            );
        }
        if mat.sheen > 0.0 {
            extras.insert(String::from("flopr_sheen"), json!(mat.sheen.clamp(0.0, 1.0)));
        }
        if mat.pixel_art {
            extras.insert(String::from("flopr_pixel_art"), json!(true));
        }
        if !extras.is_empty() {
            mat_obj["extras"] = Value::Object(extras);
        }

        materials_json.push(mat_obj);
    }

    let (prep_skel, skel_warnings) = prepare_skeleton(&spec.skeleton, anchor_y_offset);
    warnings.extend(skel_warnings);
    let has_skeleton = !prep_skel.bones.is_empty();
    let part_world_mats = compute_part_world_matrices(parts, &prep_skel);

    let total_nodes = parts.len() + prep_skel.bones.len();
    let mut meshes_json = Vec::with_capacity(parts.len());
    let mut nodes_json = Vec::with_capacity(total_nodes);
    let mut children_lists: Vec<Vec<usize>> = vec![Vec::new(); total_nodes];
    let mut root_nodes = Vec::new();
    let mut part_to_node: HashMap<String, usize> = HashMap::new();
    let mut rigid_part_to_bone: HashMap<String, String> = HashMap::new();
    let bone_name_set: HashSet<&str> = prep_skel.bones.iter().map(|b| b.name.as_str()).collect();

    for (idx, part) in parts.iter().enumerate() {
        part_to_node.insert(part.name.clone(), idx);
        if let Some(SkinBindSpec::RigidBone(ref bn)) = part.skin_bind {
            rigid_part_to_bone.insert(part.name.clone(), bn.clone());
        }
    }

    let joint_base = parts.len();
    let mut bone_to_node: HashMap<String, usize> = HashMap::new();
    for (bi, bone) in prep_skel.bones.iter().enumerate() {
        bone_to_node.insert(bone.name.clone(), joint_base + bi);
    }

    let mut any_skinned = false;
    for (idx, part) in parts.iter().enumerate() {
        let is_skinned = has_skeleton && part.skin_bind.is_some();
        if is_skinned {
            any_skinned = true;
        }
        let world_mat = part_world_mats[idx];
        let flip_winding = is_skinned && world_mat.determinant() < 0.0;
        let normal_mat = world_mat.inverse().transpose();

        let pack_prim = |vertices: &[crate::uv_ao::MeshVertexFull],
                         indices: &[u32],
                         mat_name: &str,
                         exact_sw: Option<&[crate::rig_skin::VertexSkinWeights]>,
                         packer: &mut BinPacker,
                         warnings: &mut Vec<String>|
         -> Value {
            let vcount = vertices.len();
            let mut pos_model = Vec::with_capacity(vcount);
            let mut pos_flat = Vec::with_capacity(vcount * 3);
            let mut nrm_flat = Vec::with_capacity(vcount * 3);
            let mut uv_flat = Vec::with_capacity(vcount * 2);
            let mut tan_flat = Vec::with_capacity(vcount * 4);
            let mut col_flat = Vec::with_capacity(vcount * 4);
            let mut bmin = [f32::INFINITY; 3];
            let mut bmax = [f32::NEG_INFINITY; 3];

            for v in vertices {
                let (p, n, t) = if is_skinned {
                    let mp = world_mat.transform_point3(Vec3::from_array(v.pos)).to_array();
                    let mn = normal_mat
                        .transform_vector3(Vec3::from_array(v.normal))
                        .normalize_or_zero();
                    let mn_arr = if mn.length_squared() > 1e-6 {
                        mn.to_array()
                    } else {
                        [0.0, 1.0, 0.0]
                    };
                    let mt = normal_mat
                        .transform_vector3(Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]))
                        .normalize_or_zero();
                    let mt_arr = [mt.x, mt.y, mt.z, v.tangent[3]];
                    (mp, mn_arr, mt_arr)
                } else {
                    (v.pos, v.normal, v.tangent)
                };
                for k in 0..3 {
                    bmin[k] = bmin[k].min(p[k]);
                    bmax[k] = bmax[k].max(p[k]);
                }
                pos_model.push(p);
                pos_flat.extend_from_slice(&p);
                nrm_flat.extend_from_slice(&n);
                uv_flat.extend_from_slice(&v.uv);
                tan_flat.extend_from_slice(&t);
                col_flat.extend_from_slice(&v.color);
            }
            if vertices.is_empty() {
                bmin = [0.0; 3];
                bmax = [0.0; 3];
            }

            let pos_acc = packer.push_f32_vec(
                &pos_flat,
                vcount,
                "VEC3",
                Some((bmin.to_vec(), bmax.to_vec())),
            );
            let nrm_acc = packer.push_f32_vec(&nrm_flat, vcount, "VEC3", None);
            let uv_acc = packer.push_f32_vec(&uv_flat, vcount, "VEC2", None);
            let tan_acc = packer.push_f32_vec(&tan_flat, vcount, "VEC4", None);
            let col_acc = packer.push_f32_vec(&col_flat, vcount, "VEC4", None);

            // Negative-determinant mirror transforms invert triangle handedness; swap winding to keep front faces outward.
            let mut export_indices = indices.to_vec();
            if flip_winding {
                for tri in export_indices.chunks_exact_mut(3) {
                    tri.swap(1, 2);
                }
            }
            let idx_acc = packer.push_u32_indices(&export_indices);

            // `COLOR_0` carries linear vertex color + baked AO per glTF 2.0 spec (consumed directly in `mesh_cache`).
            let mut attributes = json!({
                "POSITION": pos_acc,
                "NORMAL": nrm_acc,
                "TEXCOORD_0": uv_acc,
                "TANGENT": tan_acc,
                "COLOR_0": col_acc,
            });

            if is_skinned && let Some(ref bind) = part.skin_bind {
                let skin_weights = if let Some(sw) = exact_sw
                    && sw.len() == vcount
                    && matches!(bind, SkinBindSpec::AutoSmooth { .. })
                {
                    sw.to_vec()
                } else {
                    let (sw, sw_warnings) =
                        compute_part_skinning(&part.name, &pos_model, bind, &prep_skel);
                    warnings.extend(sw_warnings);
                    sw
                };
                let joints_vec: Vec<[u16; 4]> = skin_weights.iter().map(|s| s.joints).collect();
                let mut weights_flat = Vec::with_capacity(vcount * 4);
                for s in &skin_weights {
                    weights_flat.extend_from_slice(&s.weights);
                }
                let joints_acc = packer.push_u16_vec4(&joints_vec);
                let weights_acc = packer.push_f32_vec(&weights_flat, vcount, "VEC4", None);
                attributes["JOINTS_0"] = json!(joints_acc);
                attributes["WEIGHTS_0"] = json!(weights_acc);
            }

            let mat_idx = mat_map.get(mat_name).copied().unwrap_or(0);
            json!({
                "attributes": attributes,
                "indices": idx_acc,
                "material": mat_idx,
                "mode": 4,
            })
        };

        let mut primitives = Vec::with_capacity(1 + part.extra_primitives.len());
        if !part.vertices.is_empty() && part.indices.len() >= 3 {
            primitives.push(pack_prim(
                &part.vertices,
                &part.indices,
                &part.material_name,
                part.exact_skin_weights.as_deref(),
                &mut packer,
                &mut warnings,
            ));
        }
        for ep in &part.extra_primitives {
            if !ep.vertices.is_empty() && ep.indices.len() >= 3 {
                primitives.push(pack_prim(
                    &ep.vertices,
                    &ep.indices,
                    &ep.material_name,
                    None,
                    &mut packer,
                    &mut warnings,
                ));
            }
        }
        if primitives.is_empty() {
            primitives.push(pack_prim(
                &part.vertices,
                &part.indices,
                &part.material_name,
                part.exact_skin_weights.as_deref(),
                &mut packer,
                &mut warnings,
            ));
        }
        let mesh_idx = meshes_json.len();
        meshes_json.push(json!({
            "name": part.name,
            "primitives": primitives,
        }));

        if is_skinned {
            let node_name = if bone_name_set.contains(part.name.as_str()) {
                format!("{}_mesh", part.name)
            } else {
                part.name.clone()
            };
            nodes_json.push(json!({
                "name": node_name,
                "mesh": mesh_idx,
                "skin": 0,
                "translation": [0.0, 0.0, 0.0],
                "rotation": [0.0, 0.0, 0.0, 1.0],
                "scale": [1.0, 1.0, 1.0],
            }));
            root_nodes.push(idx);
        } else {
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                part.rotation_deg[1].to_radians(),
                part.rotation_deg[0].to_radians(),
                part.rotation_deg[2].to_radians(),
            );
            nodes_json.push(json!({
                "name": part.name,
                "mesh": mesh_idx,
                "translation": part.position,
                "rotation": [rot.x, rot.y, rot.z, rot.w],
                "scale": part.scale,
            }));
            if let Some(parent_name) = &part.parent {
                if let Some(&parent_idx) = part_to_node.get(parent_name)
                    && parent_idx != idx
                {
                    children_lists[parent_idx].push(idx);
                } else if let Some(&bone_node_idx) = bone_to_node.get(parent_name) {
                    children_lists[bone_node_idx].push(idx);
                } else {
                    root_nodes.push(idx);
                }
            } else {
                root_nodes.push(idx);
            }
        }
    }

    let mut skin_joint_nodes = Vec::with_capacity(prep_skel.bones.len());
    let mut root_joints = Vec::new();
    for (bi, bone) in prep_skel.bones.iter().enumerate() {
        let node_idx = joint_base + bi;
        skin_joint_nodes.push(node_idx);
        nodes_json.push(json!({
            "name": bone.name,
            "translation": bone.rest_translation,
            "rotation": [0.0, 0.0, 0.0, 1.0],
            "scale": [1.0, 1.0, 1.0],
        }));
        if let Some(parent_bi) = bone.parent {
            children_lists[joint_base + parent_bi].push(node_idx);
        } else {
            root_nodes.push(node_idx);
            root_joints.push(node_idx);
        }
    }

    for (idx, children) in children_lists.iter().enumerate() {
        if !children.is_empty() {
            nodes_json[idx]["children"] = json!(children);
        }
    }

    let mut anims_json = Vec::new();
    let mut animation_clips = Vec::new();
    for (clip_name, clip) in &spec.animations {
        let mut tracks = clip.tracks.clone();
        expand_preset_tracks(clip, &mut tracks);
        let mut channels = Vec::new();
        let mut samplers = Vec::new();
        let mut targets = HashSet::new();
        for track in &tracks {
            let target_node = bone_to_node
                .get(&track.part)
                .copied()
                .or_else(|| {
                    rigid_part_to_bone
                        .get(&track.part)
                        .and_then(|bn| bone_to_node.get(bn).copied())
                })
                .or_else(|| part_to_node.get(&track.part).copied());
            let Some(node_idx) = target_node else {
                warnings.push(format!("Animation '{clip_name}' references missing node '{}'", track.part));
                continue;
            };
            if track.keyframes.is_empty() {
                continue;
            }
            let (rest_pos, rest_rot, rest_scale) = if node_idx >= joint_base {
                let b = &prep_skel.bones[node_idx - joint_base];
                (b.rest_translation, Quat::IDENTITY, [1.0, 1.0, 1.0])
            } else {
                let p = &parts[node_idx];
                let r = Quat::from_euler(
                    EulerRot::YXZ,
                    p.rotation_deg[1].to_radians(),
                    p.rotation_deg[0].to_radians(),
                    p.rotation_deg[2].to_radians(),
                );
                (p.position, r, p.scale)
            };

            let mut sorted_kf = track.keyframes.clone();
            sorted_kf.sort_by(|a, b| a.0.total_cmp(&b.0));

            let path_lower = track.path.trim().to_ascii_lowercase();
            let (gltf_path, is_rot) = match path_lower.as_str() {
                "rotation" | "rotation_deg" | "euler" | "rotation_euler" => ("rotation", true),
                "scale" => ("scale", false),
                _ => ("translation", false),
            };
            if !targets.insert((node_idx, gltf_path)) {
                continue;
            }
            let is_euler = matches!(
                path_lower.as_str(),
                "rotation_deg" | "euler" | "rotation_euler"
            );

            let interp_lower = track
                .interpolation
                .as_deref()
                .unwrap_or("linear")
                .trim()
                .to_ascii_lowercase();
            let gltf_interp = match interp_lower.as_str() {
                "step" => "STEP",
                "smooth" | "cubic_spline" | "cubicspline" | "ease_in_out" => "CUBICSPLINE",
                _ => "LINEAR",
            };

            let mut times = Vec::with_capacity(sorted_kf.len());
            let mut t_min = f32::INFINITY;
            let mut t_max = f32::NEG_INFINITY;
            let mut keys_v4: Vec<Vec4> = Vec::with_capacity(sorted_kf.len());
            let mut keys_v3: Vec<Vec3> = Vec::with_capacity(sorted_kf.len());
            let mut prev_q: Option<Quat> = None;

            for &(t, v) in &sorted_kf {
                times.push(t);
                t_min = t_min.min(t);
                t_max = t_max.max(t);
                if is_rot {
                    let mut q = if is_euler {
                        Quat::from_euler(
                            EulerRot::YXZ,
                            v[1].to_radians(),
                            v[0].to_radians(),
                            v[2].to_radians(),
                        )
                    } else {
                        let raw_q = Quat::from_xyzw(v[0], v[1], v[2], v[3]);
                        if raw_q.length_squared() > 1e-8 {
                            raw_q.normalize()
                        } else {
                            Quat::IDENTITY
                        }
                    };
                    if track.relative {
                        q = (rest_rot * q).normalize();
                    }
                    if let Some(pq) = prev_q
                        && pq.dot(q) < 0.0
                    {
                        q = -q;
                    }
                    prev_q = Some(q);
                    keys_v4.push(Vec4::new(q.x, q.y, q.z, q.w));
                } else if gltf_path == "scale" {
                    let s = if track.relative {
                        Vec3::new(
                            rest_scale[0] * v[0],
                            rest_scale[1] * v[1],
                            rest_scale[2] * v[2],
                        )
                    } else {
                        Vec3::new(v[0], v[1], v[2])
                    };
                    keys_v3.push(s);
                } else {
                    let p = if track.relative {
                        Vec3::new(
                            rest_pos[0] + v[0],
                            rest_pos[1] + v[1],
                            rest_pos[2] + v[2],
                        )
                    } else {
                        Vec3::new(v[0], v[1], v[2])
                    };
                    keys_v3.push(p);
                }
            }

            let vals: Vec<f32> = if gltf_interp == "CUBICSPLINE" {
                if is_rot {
                    let tans = compute_cubic_tangents_v4(&times, &keys_v4);
                    let mut out = Vec::with_capacity(keys_v4.len() * 12);
                    for i in 0..keys_v4.len() {
                        let t = tans[i];
                        let k = keys_v4[i];
                        out.extend_from_slice(&[t.x, t.y, t.z, t.w]);
                        out.extend_from_slice(&[k.x, k.y, k.z, k.w]);
                        out.extend_from_slice(&[t.x, t.y, t.z, t.w]);
                    }
                    out
                } else {
                    let tans = compute_cubic_tangents_v3(&times, &keys_v3);
                    let mut out = Vec::with_capacity(keys_v3.len() * 9);
                    for i in 0..keys_v3.len() {
                        let t = tans[i];
                        let k = keys_v3[i];
                        out.extend_from_slice(&[t.x, t.y, t.z]);
                        out.extend_from_slice(&[k.x, k.y, k.z]);
                        out.extend_from_slice(&[t.x, t.y, t.z]);
                    }
                    out
                }
            } else if is_rot {
                let mut out = Vec::with_capacity(keys_v4.len() * 4);
                for k in &keys_v4 {
                    out.extend_from_slice(&[k.x, k.y, k.z, k.w]);
                }
                out
            } else {
                let mut out = Vec::with_capacity(keys_v3.len() * 3);
                for k in &keys_v3 {
                    out.extend_from_slice(&[k.x, k.y, k.z]);
                }
                out
            };

            let in_acc = packer.push_f32_vec(
                &times,
                times.len(),
                "SCALAR",
                Some((vec![t_min], vec![t_max])),
            );
            let out_acc = packer.push_f32_vec(
                &vals,
                vals.len() / if is_rot { 4 } else { 3 },
                if is_rot { "VEC4" } else { "VEC3" },
                None,
            );
            let sampler_idx = samplers.len();
            samplers.push(json!({
                "input": in_acc,
                "interpolation": gltf_interp,
                "output": out_acc,
            }));
            channels.push(json!({
                "sampler": sampler_idx,
                "target": {
                    "node": node_idx,
                    "path": gltf_path,
                }
            }));
        }
        if !channels.is_empty() {
            animation_clips.push(clip_name.clone());
            anims_json.push(json!({
                "name": clip_name,
                "channels": channels,
                "samplers": samplers,
                "extras": {
                    "flopr_looping": clip.looping,
                },
            }));
        }
    }

    let skins_json = if has_skeleton && (any_skinned || !skin_joint_nodes.is_empty()) {
        let ibms: Vec<[f32; 16]> = prep_skel
            .bones
            .iter()
            .map(|b| b.inverse_bind_matrix)
            .collect();
        let ibm_acc = packer.push_mat4_vec(&ibms);
        let mut skin_obj = json!({
            "name": format!("{}_skin", spec.name),
            "inverseBindMatrices": ibm_acc,
            "joints": skin_joint_nodes,
        });
        if root_joints.len() == 1 {
            skin_obj["skeleton"] = json!(root_joints[0]);
        }
        Some(vec![skin_obj])
    } else {
        None
    };

    packer.pad4();
    let bin_len = packer.buf.len();

    let mut gltf_doc = json!({
        "asset": {
            "version": "2.0",
            "generator": "FloprMesh 0.4",
        },
        "scene": 0,
        "scenes": [{
            "name": spec.name,
            "nodes": root_nodes,
        }],
        "nodes": nodes_json,
        "meshes": meshes_json,
        "materials": materials_json,
        "accessors": packer.accessors,
        "bufferViews": packer.buffer_views,
        "buffers": [{
            "byteLength": bin_len,
        }],
    });
    if spec.character {
        gltf_doc["extras"] = json!({"flopr_character": true});
    }
    if spec.single_primitive() {
        gltf_doc["extras"]["flopr_single_primitive"] = json!(true);
    }
    let mut extensions_used = Vec::new();
    if used_emissive_strength {
        extensions_used.push("KHR_materials_emissive_strength");
    }
    if used_unlit {
        extensions_used.push("KHR_materials_unlit");
    }
    if used_clearcoat {
        extensions_used.push("KHR_materials_clearcoat");
    }
    if !extensions_used.is_empty() {
        gltf_doc["extensionsUsed"] = json!(extensions_used);
    }
    if !images_json.is_empty() {
        gltf_doc["images"] = json!(images_json);
    }
    if !textures_json.is_empty() {
        gltf_doc["textures"] = json!(textures_json);
    }
    if !samplers_json.is_empty() {
        gltf_doc["samplers"] = json!(samplers_json);
    }
    if let Some(skins) = skins_json {
        gltf_doc["skins"] = json!(skins);
    }
    if !anims_json.is_empty() {
        gltf_doc["animations"] = json!(anims_json);
    }

    let mut json_bytes = serde_json::to_vec(&gltf_doc).unwrap_or_default();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_len;
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin_len as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&packer.buf);
    (glb, warnings, animation_clips)
}

fn axis_vec3(axis: &str, deg: f32) -> [f32; 4] {
    match axis.trim().to_ascii_lowercase().as_str() {
        "x" => [deg, 0.0, 0.0, 0.0],
        "y" => [0.0, deg, 0.0, 0.0],
        _ => [0.0, 0.0, deg, 0.0],
    }
}

fn push_rot_track(
    out: &mut Vec<ModelAnimTrackSpec>,
    part: &str,
    keyframes: Vec<(f32, [f32; 4])>,
) {
    out.push(ModelAnimTrackSpec {
        part: part.to_string(),
        path: String::from("rotation_deg"),
        relative: true,
        interpolation: Some(String::from("smooth")),
        keyframes,
    });
}

fn push_trans_track(
    out: &mut Vec<ModelAnimTrackSpec>,
    part: &str,
    keyframes: Vec<(f32, [f32; 4])>,
) {
    out.push(ModelAnimTrackSpec {
        part: part.to_string(),
        path: String::from("translation"),
        relative: true,
        interpolation: Some(String::from("smooth")),
        keyframes,
    });
}

fn expand_preset_tracks(clip: &ModelAnimClipSpec, out: &mut Vec<ModelAnimTrackSpec>) {
    let Some(preset) = &clip.preset else {
        return;
    };
    let dur = clip.duration.max(0.2);
    match preset {
        ModelAnimPresetSpec::IdleBreathe {
            parts,
            amplitude,
            tilt_deg,
        } => {
            for p in parts {
                push_trans_track(
                    out,
                    p,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.5, [0.0, *amplitude, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
                if tilt_deg.abs() > 1e-4 {
                    push_rot_track(
                        out,
                        p,
                        vec![
                            (0.0, [0.0, 0.0, 0.0, 0.0]),
                            (dur * 0.5, [*tilt_deg, 0.0, 0.0, 0.0]),
                            (dur, [0.0, 0.0, 0.0, 0.0]),
                        ],
                    );
                }
            }
        }
        ModelAnimPresetSpec::BobSpin {
            part,
            bob_height,
            spin_deg,
        } => {
            if bob_height.abs() > 1e-4 {
                push_trans_track(
                    out,
                    part,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.5, [0.0, *bob_height, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
            if spin_deg.abs() > 1e-4 {
                let interp = if spin_deg.abs() >= 359.0 {
                    "linear"
                } else {
                    "smooth"
                };
                out.push(ModelAnimTrackSpec {
                    part: part.clone(),
                    path: String::from("rotation_deg"),
                    relative: true,
                    interpolation: Some(String::from(interp)),
                    keyframes: vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.25, [0.0, spin_deg * 0.25, 0.0, 0.0]),
                        (dur * 0.5, [0.0, spin_deg * 0.5, 0.0, 0.0]),
                        (dur * 0.75, [0.0, spin_deg * 0.75, 0.0, 0.0]),
                        (dur, [0.0, *spin_deg, 0.0, 0.0]),
                    ],
                });
            }
        }
        ModelAnimPresetSpec::WalkBiped {
            body,
            left_leg,
            right_leg,
            left_arm,
            right_arm,
            stride_deg,
            bob_height,
            left_knee,
            right_knee,
            left_foot,
            right_foot,
            left_elbow,
            right_elbow,
            pelvis,
            head,
            secondary_parts,
            knee_bend_deg,
            elbow_bend_deg,
            secondary_deg,
        } => {
            crate::gait::BipedCycle {
                running: false,
                body: body.as_deref(),
                pelvis: pelvis.as_deref(),
                head: head.as_deref(),
                legs: [left_leg, right_leg],
                knees: [left_knee.as_deref(), right_knee.as_deref()],
                feet: [left_foot.as_deref(), right_foot.as_deref()],
                arms: [left_arm.as_deref(), right_arm.as_deref()],
                elbows: [left_elbow.as_deref(), right_elbow.as_deref()],
                secondary: secondary_parts,
                stride: *stride_deg,
                bend: *knee_bend_deg,
                elbow_bend: *elbow_bend_deg,
                lean: 0.0,
                bob: *bob_height,
                sway: *secondary_deg,
            }.emit(dur, out);
        }
        ModelAnimPresetSpec::RunBiped {
            body,
            left_leg,
            right_leg,
            left_arm,
            right_arm,
            left_knee,
            right_knee,
            left_foot,
            right_foot,
            left_elbow,
            right_elbow,
            head,
            secondary_parts,
            stride_deg,
            lean_deg,
            bob_height,
            knee_bend_deg,
            elbow_bend_deg,
            secondary_deg,
        } => {
            crate::gait::BipedCycle {
                running: true,
                body: body.as_deref(),
                pelvis: None,
                head: head.as_deref(),
                legs: [left_leg, right_leg],
                knees: [left_knee.as_deref(), right_knee.as_deref()],
                feet: [left_foot.as_deref(), right_foot.as_deref()],
                arms: [left_arm.as_deref(), right_arm.as_deref()],
                elbows: [left_elbow.as_deref(), right_elbow.as_deref()],
                secondary: secondary_parts,
                stride: *stride_deg,
                bend: *knee_bend_deg,
                elbow_bend: *elbow_bend_deg,
                lean: *lean_deg,
                bob: *bob_height,
                sway: *secondary_deg,
            }.emit(dur, out);
        }
        ModelAnimPresetSpec::Jump {
            body,
            left_leg,
            right_leg,
            left_arm,
            right_arm,
            left_knee,
            right_knee,
            secondary_parts,
            jump_height,
            tuck_deg,
        } => {
            if let Some(b) = body {
                push_trans_track(
                    out,
                    b,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.18, [0.0, -jump_height * 0.18, 0.0, 0.0]),
                        (dur * 0.55, [0.0, *jump_height, 0.0, 0.0]),
                        (dur * 0.85, [0.0, -jump_height * 0.12, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
                push_rot_track(
                    out,
                    b,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.18, [12.0, 0.0, 0.0, 0.0]),
                        (dur * 0.55, [-5.0, 0.0, 0.0, 0.0]),
                        (dur * 0.85, [8.0, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
            for leg in [left_leg.as_deref(), right_leg.as_deref()].into_iter().flatten() {
                push_rot_track(
                    out,
                    leg,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.18, [-tuck_deg * 0.45, 0.0, 0.0, 0.0]),
                        (dur * 0.55, [-*tuck_deg, 0.0, 0.0, 0.0]),
                        (dur * 0.85, [-tuck_deg * 0.3, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
            for knee in [left_knee.as_deref(), right_knee.as_deref()].into_iter().flatten() {
                push_rot_track(
                    out,
                    knee,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.18, [tuck_deg * 0.7, 0.0, 0.0, 0.0]),
                        (dur * 0.55, [tuck_deg * 1.4, 0.0, 0.0, 0.0]),
                        (dur * 0.85, [tuck_deg * 0.5, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
            for (idx, arm) in [left_arm.as_deref(), right_arm.as_deref()].into_iter().enumerate() {
                if let Some(a) = arm {
                    let z_flare = if idx == 0 { -16.0 } else { 16.0 };
                    push_rot_track(
                        out,
                        a,
                        vec![
                            (0.0, [0.0, 0.0, 0.0, 0.0]),
                            (dur * 0.18, [28.0, 0.0, 0.0, 0.0]),
                            (dur * 0.55, [-105.0, 0.0, z_flare, 0.0]),
                            (dur * 0.85, [-15.0, 0.0, 0.0, 0.0]),
                            (dur, [0.0, 0.0, 0.0, 0.0]),
                        ],
                    );
                }
            }
            for sp in secondary_parts {
                push_rot_track(
                    out,
                    sp,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.25, [-8.0, 0.0, 0.0, 0.0]),
                        (dur * 0.60, [22.0, 0.0, 0.0, 0.0]),
                        (dur * 0.88, [-10.0, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
        }
        ModelAnimPresetSpec::Interact {
            body,
            arm,
            forearm,
            reach_deg,
            lean_deg,
        } => {
            if let Some(b) = body {
                push_rot_track(
                    out,
                    b,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.35, [*lean_deg, 0.0, 0.0, 0.0]),
                        (dur * 0.65, [*lean_deg, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
            push_rot_track(
                out,
                arm,
                vec![
                    (0.0, [0.0, 0.0, 0.0, 0.0]),
                    (dur * 0.35, [-*reach_deg, 0.0, 0.0, 0.0]),
                    (dur * 0.65, [-reach_deg * 0.85, 0.0, 0.0, 0.0]),
                    (dur, [0.0, 0.0, 0.0, 0.0]),
                ],
            );
            if let Some(fa) = forearm {
                push_rot_track(
                    out,
                    fa,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.35, [-32.0, 0.0, 0.0, 0.0]),
                        (dur * 0.65, [-42.0, 0.0, 0.0, 0.0]),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
        }
        ModelAnimPresetSpec::SecondarySway {
            parts,
            angle_deg,
            axis,
            phase_offset,
        } => {
            for (idx, p) in parts.iter().enumerate() {
                let shift = (idx as f32 * *phase_offset).rem_euclid(1.0);
                let t1 = ((0.25 + shift * 0.5) * dur).min(dur * 0.48);
                let t3 = ((0.75 + shift * 0.2) * dur).min(dur * 0.96);
                push_rot_track(
                    out,
                    p,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (t1, axis_vec3(axis, *angle_deg)),
                        (dur * 0.5, [0.0, 0.0, 0.0, 0.0]),
                        (t3, axis_vec3(axis, -*angle_deg)),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
        }
        ModelAnimPresetSpec::Sway {
            parts,
            angle_deg,
            axis,
        } => {
            for p in parts {
                push_rot_track(
                    out,
                    p,
                    vec![
                        (0.0, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.25, axis_vec3(axis, *angle_deg)),
                        (dur * 0.5, [0.0, 0.0, 0.0, 0.0]),
                        (dur * 0.75, axis_vec3(axis, -*angle_deg)),
                        (dur, [0.0, 0.0, 0.0, 0.0]),
                    ],
                );
            }
        }
        ModelAnimPresetSpec::Swing {
            part,
            angle_deg,
            axis,
        } => {
            push_rot_track(
                out,
                part,
                vec![
                    (0.0, [0.0, 0.0, 0.0, 0.0]),
                    (dur * 0.5, axis_vec3(axis, *angle_deg)),
                    (dur, [0.0, 0.0, 0.0, 0.0]),
                ],
            );
        }
    }
}

fn compute_cubic_tangents_v3(times: &[f32], vals: &[Vec3]) -> Vec<Vec3> {
    let n = vals.len();
    let mut tans = vec![Vec3::ZERO; n];
    if n <= 1 {
        return tans;
    }
    let is_loop = n >= 3 && (vals[0] - vals[n - 1]).length_squared() < 1e-6;
    for i in 0..n {
        if i == 0 || i == n - 1 {
            if is_loop {
                let dt_prev = (times[n - 1] - times[n - 2]).max(1e-4);
                let dt_next = (times[1] - times[0]).max(1e-4);
                tans[i] = (vals[1] - vals[n - 2]) / (dt_prev + dt_next);
            }
        } else {
            let dt = (times[i + 1] - times[i - 1]).max(1e-4);
            tans[i] = (vals[i + 1] - vals[i - 1]) / dt;
        }
    }
    tans
}

fn compute_cubic_tangents_v4(times: &[f32], vals: &[Vec4]) -> Vec<Vec4> {
    let n = vals.len();
    let mut tans = vec![Vec4::ZERO; n];
    if n <= 1 {
        return tans;
    }
    let is_loop = n >= 3 && (vals[0] - vals[n - 1]).length_squared() < 1e-6;
    for i in 0..n {
        if i == 0 || i == n - 1 {
            if is_loop {
                let dt_prev = (times[n - 1] - times[n - 2]).max(1e-4);
                let dt_next = (times[1] - times[0]).max(1e-4);
                tans[i] = (vals[1] - vals[n - 2]) / (dt_prev + dt_next);
            }
        } else {
            let dt = (times[i + 1] - times[i - 1]).max(1e-4);
            tans[i] = (vals[i + 1] - vals[i - 1]) / dt;
        }
    }
    tans
}
