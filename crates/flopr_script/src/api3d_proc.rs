//! Runtime procedural 3D mesh, primitive spawning, and material/shader-param Rhai API.

use crate::state::{EntityMutation, MaterialPatch3D, SharedScriptFrame};
use flopr_core::{
    AlphaMode3D, Collider3D, ColliderShape3D, EngineWorld, EntityData, LogLevel, Material3D,
    MaterialField3D, MaterialMergeMode3D, MaterialPattern3D, Mesh3D, MeshData3D, MeshKind,
    MeshVertex3D, build_primitive_mesh_key, compute_aabb, compute_vertex_normals,
    mesh_kind_from_key,
};
use rhai::{Array, Dynamic, Engine, Map};
use std::sync::{Arc, Mutex};

fn dyn_to_f32(d: &Dynamic) -> Option<f32> {
    if let Ok(v) = d.as_float() {
        Some(v as f32)
    } else if let Ok(v) = d.as_int() {
        Some(v as f32)
    } else {
        None
    }
}

fn dyn_to_i64(d: &Dynamic) -> Option<i64> {
    if let Ok(v) = d.as_int() {
        Some(v)
    } else if let Ok(v) = d.as_float() {
        Some(v as i64)
    } else {
        None
    }
}

fn dyn_to_vec2(d: &Dynamic) -> Option<[f32; 2]> {
    let arr = d.clone().try_cast::<Array>()?;
    if arr.len() < 2 {
        return None;
    }
    Some([dyn_to_f32(&arr[0])?, dyn_to_f32(&arr[1])?])
}

fn dyn_to_vec3(d: &Dynamic) -> Option<[f32; 3]> {
    let arr = d.clone().try_cast::<Array>()?;
    if arr.len() < 3 {
        return None;
    }
    Some([
        dyn_to_f32(&arr[0])?,
        dyn_to_f32(&arr[1])?,
        dyn_to_f32(&arr[2])?,
    ])
}

fn dyn_to_vec4(d: &Dynamic) -> Option<[f32; 4]> {
    let arr = d.clone().try_cast::<Array>()?;
    if arr.len() < 4 {
        return None;
    }
    Some([
        dyn_to_f32(&arr[0])?,
        dyn_to_f32(&arr[1])?,
        dyn_to_f32(&arr[2])?,
        dyn_to_f32(&arr[3])?,
    ])
}

fn dyn_to_color4(d: &Dynamic) -> Option<[f32; 4]> {
    let arr = d.clone().try_cast::<Array>()?;
    if arr.len() < 3 {
        return None;
    }
    let r = dyn_to_f32(&arr[0])?;
    let g = dyn_to_f32(&arr[1])?;
    let b = dyn_to_f32(&arr[2])?;
    let a = arr.get(3).and_then(dyn_to_f32).unwrap_or(1.0);
    Some([r, g, b, a])
}

fn array_to_vec3_or_default(arr: &Array, default: [f32; 3]) -> Option<[f32; 3]> {
    if arr.is_empty() {
        return Some(default);
    }
    if arr.len() < 3 {
        return None;
    }
    Some([
        dyn_to_f32(&arr[0])?,
        dyn_to_f32(&arr[1])?,
        dyn_to_f32(&arr[2])?,
    ])
}

fn parse_vec3_list(arr: &Array, label: &str) -> Result<Vec<[f32; 3]>, String> {
    if arr.is_empty() {
        return Ok(Vec::new());
    }
    if arr[0].is::<Array>() {
        let mut out = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let Some(v) = dyn_to_vec3(item) else {
                return Err(format!("{label}[{i}] must be a numeric [x, y, z] array"));
            };
            out.push(v);
        }
        return Ok(out);
    }
    if !arr.len().is_multiple_of(3) {
        return Err(format!(
            "{label} flat length {} is not divisible by 3",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(arr.len() / 3);
    for (i, chunk) in arr.chunks_exact(3).enumerate() {
        let (Some(x), Some(y), Some(z)) = (
            dyn_to_f32(&chunk[0]),
            dyn_to_f32(&chunk[1]),
            dyn_to_f32(&chunk[2]),
        ) else {
            return Err(format!("{label} triple {i} contains a non-numeric value"));
        };
        out.push([x, y, z]);
    }
    Ok(out)
}

fn parse_vec2_list(arr: &Array, label: &str) -> Result<Vec<[f32; 2]>, String> {
    if arr.is_empty() {
        return Ok(Vec::new());
    }
    if arr[0].is::<Array>() {
        let mut out = Vec::with_capacity(arr.len());
        for (i, item) in arr.iter().enumerate() {
            let Some(v) = dyn_to_vec2(item) else {
                return Err(format!("{label}[{i}] must be a numeric [u, v] array"));
            };
            out.push(v);
        }
        return Ok(out);
    }
    if !arr.len().is_multiple_of(2) {
        return Err(format!(
            "{label} flat length {} is not divisible by 2",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(arr.len() / 2);
    for (i, chunk) in arr.chunks_exact(2).enumerate() {
        let (Some(u), Some(v)) = (dyn_to_f32(&chunk[0]), dyn_to_f32(&chunk[1])) else {
            return Err(format!("{label} pair {i} contains a non-numeric value"));
        };
        out.push([u, v]);
    }
    Ok(out)
}

fn parse_indices(arr: &Array, vert_count: usize) -> Result<Vec<u32>, String> {
    if arr.is_empty() {
        return Err(String::from("indices array must not be empty"));
    }
    if !arr.len().is_multiple_of(3) {
        return Err(format!(
            "indices length {} is not divisible by 3",
            arr.len()
        ));
    }
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let Some(raw) = dyn_to_i64(item) else {
            return Err(format!("indices[{i}] is not numeric"));
        };
        if raw < 0 || raw as usize >= vert_count {
            return Err(format!(
                "indices[{i}] = {raw} is out of bounds for {vert_count} vertices"
            ));
        }
        out.push(raw as u32);
    }
    Ok(out)
}

fn generate_default_uvs(positions: &[[f32; 3]]) -> Vec<[f32; 2]> {
    if positions.is_empty() {
        return Vec::new();
    }
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in positions {
        for axis in 0..3 {
            min_p[axis] = min_p[axis].min(p[axis]);
            max_p[axis] = max_p[axis].max(p[axis]);
        }
    }
    let ext = [max_p[0] - min_p[0], max_p[1] - min_p[1], max_p[2] - min_p[2]];
    let (u_axis, v_axis) = if ext[1] <= ext[0] && ext[1] <= ext[2] {
        (0, 2)
    } else if ext[2] <= ext[0] && ext[2] <= ext[1] {
        (0, 1)
    } else {
        (2, 1)
    };
    let u_inv = if ext[u_axis] > 1e-5 {
        1.0 / ext[u_axis]
    } else {
        0.0
    };
    let v_inv = if ext[v_axis] > 1e-5 {
        1.0 / ext[v_axis]
    } else {
        0.0
    };
    positions
        .iter()
        .map(|p| [(p[u_axis] - min_p[u_axis]) * u_inv, (p[v_axis] - min_p[v_axis]) * v_inv])
        .collect()
}

fn parse_alpha_mode(val: &Dynamic, cutoff_override: Option<f32>) -> Option<AlphaMode3D> {
    let s = val.clone().into_string().ok()?;
    match s.trim().to_ascii_lowercase().as_str() {
        "opaque" => Some(AlphaMode3D::Opaque),
        "blend" | "transparent" => Some(AlphaMode3D::Blend),
        "mask" | "cutout" => Some(AlphaMode3D::Mask {
            cutoff: cutoff_override.unwrap_or(0.5).clamp(0.0, 1.0),
        }),
        _ => None,
    }
}

pub(crate) fn parse_material_patch(map: &Map) -> MaterialPatch3D {
    let mut patch = MaterialPatch3D::default();
    if let Some(c) = map
        .get("color")
        .or_else(|| map.get("base_color"))
        .and_then(dyn_to_color4)
    {
        patch.color = Some(c);
    }
    if let Some(v) = map.get("metallic").and_then(dyn_to_f32) {
        patch.metallic = Some(v.clamp(0.0, 1.0));
    }
    if let Some(v) = map.get("roughness").and_then(dyn_to_f32) {
        patch.roughness = Some(v.clamp(0.04, 1.0));
    }
    if let Some(e) = map.get("emissive").and_then(dyn_to_vec3) {
        patch.emissive = Some([e[0].max(0.0), e[1].max(0.0), e[2].max(0.0)]);
    }
    if let Some(v) = map.get("emissive_strength").and_then(dyn_to_f32) {
        patch.emissive_strength = Some(v.max(0.0));
    }
    if let Some(s) = map.get("pattern").and_then(|d| d.clone().into_string().ok())
        && let Some(pat) = MaterialPattern3D::from_str_loose(&s)
    {
        patch.pattern = Some(pat);
    }
    if let Some(v) = map.get("pattern_scale").and_then(dyn_to_f32) {
        patch.pattern_scale = Some(v.max(0.01));
    }
    if let Some(v) = map.get("pattern_strength").and_then(dyn_to_f32) {
        patch.pattern_strength = Some(v.clamp(0.0, 2.0));
    }
    if let Some(s) = map.get("shader").and_then(|d| d.clone().into_string().ok()) {
        let trimmed = s.trim();
        patch.shader = Some((!trimmed.is_empty()).then(|| trimmed.to_string()));
    }
    if let Some(sp) = map.get("shader_params").and_then(dyn_to_vec4) {
        patch.shader_params = Some(sp);
    }
    if let Some(v) = map.get("wetness").and_then(dyn_to_f32) {
        patch.wetness = Some(v.clamp(0.0, 1.0));
    }
    if let Some(v) = map.get("double_sided").and_then(|d| d.as_bool().ok()) {
        patch.double_sided = Some(v);
    }
    if let Some(v) = map.get("unlit").and_then(|d| d.as_bool().ok()) {
        patch.unlit = Some(v);
    }
    let cutoff = map.get("alpha_cutoff").and_then(dyn_to_f32);
    if let Some(am) = map.get("alpha_mode").and_then(|d| parse_alpha_mode(d, cutoff)) {
        patch.alpha_mode = Some(am);
    }
    if let Some(v) = map.get("clearcoat").and_then(dyn_to_f32) {
        patch.clearcoat = Some(v.clamp(0.0, 1.0));
    }
    if let Some(v) = map.get("clearcoat_roughness").and_then(dyn_to_f32) {
        patch.clearcoat_roughness = Some(v.clamp(0.04, 1.0));
    }
    if let Some(v) = map.get("subsurface").and_then(dyn_to_f32) {
        patch.subsurface = Some(v.clamp(0.0, 1.0));
    }
    if let Some(v) = map.get("sheen").and_then(dyn_to_f32) {
        patch.sheen = Some(v.clamp(0.0, 1.0));
    }
    if let Some(v) = map.get("uv_scale").and_then(dyn_to_vec2) {
        patch.uv_scale = Some(v);
    }
    if let Some(v) = map.get("uv_offset").and_then(dyn_to_vec2) {
        patch.uv_offset = Some(v);
    }
    patch
}

fn apply_patch_fields(mat: &mut Material3D, patch: MaterialPatch3D) {
    if let Some(c) = patch.color {
        mat.base_color = c;
        mat.mark_field_set(MaterialField3D::BaseColor);
    }
    if let Some(v) = patch.metallic {
        mat.metallic = v;
        mat.mark_field_set(MaterialField3D::Metallic);
    }
    if let Some(v) = patch.roughness {
        mat.roughness = v;
        mat.mark_field_set(MaterialField3D::Roughness);
    }
    if let Some(e) = patch.emissive {
        mat.emissive = e;
        mat.mark_field_set(MaterialField3D::Emissive);
    }
    if let Some(v) = patch.emissive_strength {
        mat.emissive_strength = v;
        mat.mark_field_set(MaterialField3D::EmissiveStrength);
    }
    if let Some(p) = patch.pattern {
        mat.pattern = p;
        mat.mark_field_set(MaterialField3D::Pattern);
    }
    if let Some(v) = patch.pattern_scale {
        mat.pattern_scale = v;
        mat.mark_field_set(MaterialField3D::PatternScale);
    }
    if let Some(v) = patch.pattern_strength {
        mat.pattern_strength = v;
        mat.mark_field_set(MaterialField3D::PatternStrength);
    }
    if let Some(sh) = patch.shader {
        mat.shader = sh;
        mat.mark_field_set(MaterialField3D::Shader);
    }
    if let Some(sp) = patch.shader_params {
        mat.shader_params = sp;
        mat.mark_field_set(MaterialField3D::ShaderParams);
    }
    if let Some(v) = patch.wetness {
        mat.wetness = v;
        mat.mark_field_set(MaterialField3D::Wetness);
    }
    if let Some(v) = patch.double_sided {
        mat.double_sided = v;
        mat.mark_field_set(MaterialField3D::DoubleSided);
    }
    if let Some(v) = patch.unlit {
        mat.unlit = v;
        mat.mark_field_set(MaterialField3D::Unlit);
    }
    if let Some(am) = patch.alpha_mode {
        mat.alpha_mode = am;
        mat.mark_field_set(MaterialField3D::AlphaMode);
    }
    if let Some(v) = patch.clearcoat {
        mat.clearcoat = v;
        mat.mark_field_set(MaterialField3D::Clearcoat);
    }
    if let Some(v) = patch.clearcoat_roughness {
        mat.clearcoat_roughness = v;
        mat.mark_field_set(MaterialField3D::ClearcoatRoughness);
    }
    if let Some(v) = patch.subsurface {
        mat.subsurface = v;
        mat.mark_field_set(MaterialField3D::Subsurface);
    }
    if let Some(v) = patch.sheen {
        mat.sheen = v;
        mat.mark_field_set(MaterialField3D::Sheen);
    }
    if let Some(v) = patch.uv_scale {
        mat.uv_scale = v;
        mat.mark_field_set(MaterialField3D::UvScale);
    }
    if let Some(v) = patch.uv_offset {
        mat.uv_offset = v;
        mat.mark_field_set(MaterialField3D::UvOffset);
    }
}

pub(crate) fn apply_material_patch_to_entity(
    world: &mut EngineWorld,
    id: u64,
    patch: MaterialPatch3D,
) {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    if let Ok(mut mat) = world.ecs.get::<&mut Material3D>(ent) {
        apply_patch_fields(&mut mat, patch);
    } else {
        let mut mat = Material3D {
            merge_mode: MaterialMergeMode3D::Override,
            ..Default::default()
        };
        apply_patch_fields(&mut mat, patch);
        let _ = world.ecs.insert_one(ent, mat);
    }
}

pub(crate) fn apply_shader_params_3d(world: &mut EngineWorld, id: u64, params: [f32; 4]) {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    if let Ok(mut mat) = world.ecs.get::<&mut Material3D>(ent) {
        mat.shader_params = params;
        mat.mark_field_set(MaterialField3D::ShaderParams);
    } else {
        let mut mat = Material3D {
            shader_params: params,
            merge_mode: MaterialMergeMode3D::Override,
            ..Default::default()
        };
        mat.mark_field_set(MaterialField3D::ShaderParams);
        let _ = world.ecs.insert_one(ent, mat);
    }
}

fn default_primitive_collider(kind: MeshKind) -> ColliderShape3D {
    match kind {
        MeshKind::Sphere => ColliderShape3D::Sphere { radius: 0.5 },
        MeshKind::Capsule => ColliderShape3D::Capsule {
            radius: 0.4,
            half_height: 0.4,
        },
        MeshKind::Cylinder => ColliderShape3D::Cylinder {
            radius: 0.5,
            half_height: 0.5,
        },
        MeshKind::Plane => ColliderShape3D::Box {
            half_extents: [0.5, 0.02, 0.5],
        },
        _ => ColliderShape3D::Box {
            half_extents: [0.5, 0.5, 0.5],
        },
    }
}

fn collider_from_bounds(shape: &str, aabb_min: [f32; 3], aabb_max: [f32; 3]) -> Option<(ColliderShape3D, [f32; 3])> {
    let center = [
        0.5 * (aabb_min[0] + aabb_max[0]),
        0.5 * (aabb_min[1] + aabb_max[1]),
        0.5 * (aabb_min[2] + aabb_max[2]),
    ];
    let half = [
        (0.5 * (aabb_max[0] - aabb_min[0])).max(0.01),
        (0.5 * (aabb_max[1] - aabb_min[1])).max(0.01),
        (0.5 * (aabb_max[2] - aabb_min[2])).max(0.01),
    ];
    match shape.trim().to_ascii_lowercase().as_str() {
        "box" | "cube" => Some((ColliderShape3D::Box { half_extents: half }, center)),
        "plane" | "quad" => Some((
            ColliderShape3D::Box {
                half_extents: [half[0], half[1].max(0.02), half[2]],
            },
            center,
        )),
        "sphere" => Some((
            ColliderShape3D::Sphere {
                radius: half[0].max(half[1]).max(half[2]),
            },
            center,
        )),
        "cylinder" => Some((
            ColliderShape3D::Cylinder {
                radius: half[0].max(half[2]),
                half_height: half[1],
            },
            center,
        )),
        "capsule" => {
            let r = half[0].max(half[2]);
            let hh = (half[1] - r).max(0.01);
            Some((ColliderShape3D::Capsule { radius: r, half_height: hh }, center))
        }
        "trimesh" => Some((ColliderShape3D::TriMesh, [0.0, 0.0, 0.0])),
        _ => None,
    }
}

fn parse_collider_option(
    opts: &Map,
    default_shape: ColliderShape3D,
    bounds: Option<([f32; 3], [f32; 3])>,
) -> Option<Collider3D> {
    let val = opts.get("collider")?;
    let (shape, offset) = if let Ok(enabled) = val.as_bool() {
        if !enabled {
            return None;
        }
        (default_shape, [0.0, 0.0, 0.0])
    } else if let Ok(s) = val.clone().into_string() {
        let low = s.trim().to_ascii_lowercase();
        if low.is_empty() || low == "none" || low == "false" {
            return None;
        }
        if let Some((min_b, max_b)) = bounds {
            collider_from_bounds(&low, min_b, max_b)?
        } else {
            let sh = match low.as_str() {
                "box" | "cube" => ColliderShape3D::Box {
                    half_extents: [0.5, 0.5, 0.5],
                },
                "plane" | "quad" => ColliderShape3D::Box {
                    half_extents: [0.5, 0.02, 0.5],
                },
                "sphere" => ColliderShape3D::Sphere { radius: 0.5 },
                "capsule" => ColliderShape3D::Capsule {
                    radius: 0.4,
                    half_height: 0.4,
                },
                "cylinder" => ColliderShape3D::Cylinder {
                    radius: 0.5,
                    half_height: 0.5,
                },
                "trimesh" => ColliderShape3D::TriMesh,
                _ => return None,
            };
            (sh, [0.0, 0.0, 0.0])
        }
    } else {
        return None;
    };
    let is_static = opts
        .get("is_static")
        .and_then(|d| d.as_bool().ok())
        .unwrap_or(true);
    let is_trigger = opts
        .get("is_trigger")
        .and_then(|d| d.as_bool().ok())
        .unwrap_or(false);
    Some(Collider3D {
        shape,
        offset,
        is_static,
        is_trigger,
        ..Default::default()
    })
}

fn spawn_primitive_3d_impl(
    shared: &Arc<Mutex<SharedScriptFrame>>,
    name: &str,
    shape: &str,
    pos: Array,
    rot_deg: Array,
    scale: Array,
    opts: &Map,
) -> i64 {
    let mut f = shared.lock().unwrap();
    let Some(key) = build_primitive_mesh_key(shape) else {
        f.logs.push((
            LogLevel::Warn,
            format!("spawn_primitive_3d: unknown shape '{shape}'"),
        ));
        return -1;
    };
    let Some(kind) = mesh_kind_from_key(key) else {
        f.logs.push((
            LogLevel::Warn,
            format!("spawn_primitive_3d: unsupported shape '{shape}'"),
        ));
        return -1;
    };
    let position = match array_to_vec3_or_default(&pos, [0.0, 0.0, 0.0]) {
        Some(v) => v,
        None => {
            f.logs.push((
                LogLevel::Warn,
                String::from("spawn_primitive_3d: invalid pos array, defaulting to [0,0,0]"),
            ));
            [0.0, 0.0, 0.0]
        }
    };
    let rotation_deg = match array_to_vec3_or_default(&rot_deg, [0.0, 0.0, 0.0]) {
        Some(v) => v,
        None => {
            f.logs.push((
                LogLevel::Warn,
                String::from("spawn_primitive_3d: invalid rot_deg array, defaulting to [0,0,0]"),
            ));
            [0.0, 0.0, 0.0]
        }
    };
    let scl = match array_to_vec3_or_default(&scale, [1.0, 1.0, 1.0]) {
        Some(v) => v,
        None => {
            f.logs.push((
                LogLevel::Warn,
                String::from("spawn_primitive_3d: invalid scale array, defaulting to [1,1,1]"),
            ));
            [1.0, 1.0, 1.0]
        }
    };

    let patch = parse_material_patch(opts);
    let color = patch.color.unwrap_or([1.0, 1.0, 1.0, 1.0]);
    let unlit = patch.unlit.unwrap_or(false);
    let mut mat = Material3D {
        merge_mode: MaterialMergeMode3D::Override,
        ..Default::default()
    };
    apply_patch_fields(&mut mat, patch);

    let id = f.next_spawn_id.max(1);
    f.next_spawn_id = id + 1;
    let mut ent = EntityData::new_empty(id, name);
    if let Some(tag) = opts.get("tag").and_then(|d| d.clone().into_string().ok()) {
        ent.tag = tag;
    }
    ent.transform.position = position;
    ent.transform.rotation_deg = rotation_deg;
    ent.transform.scale = scl;
    ent.mesh = Some(Mesh3D {
        kind,
        color,
        unlit,
        asset_path: None,
        submesh: 0,
        cast_shadows: opts
            .get("cast_shadows")
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(true),
        receive_shadows: opts
            .get("receive_shadows")
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(true),
    });
    ent.material3d = Some(mat);
    ent.collider3d = parse_collider_option(opts, default_primitive_collider(kind), None);
    f.spawn_queue.push(ent);
    id as i64
}

#[allow(clippy::too_many_arguments)]
fn spawn_proc_mesh_3d_impl(
    shared: &Arc<Mutex<SharedScriptFrame>>,
    name: &str,
    mesh_key: &str,
    positions_arr: Array,
    normals_arr: Array,
    uvs_arr: Array,
    indices_arr: Array,
    pos: Array,
    opts: &Map,
) -> i64 {
    let mut f = shared.lock().unwrap();
    let clean_key = mesh_key.trim();
    let stripped_key = clean_key.strip_prefix("proc:").unwrap_or(clean_key).trim();
    if stripped_key.is_empty() {
        f.logs.push((
            LogLevel::Warn,
            String::from("spawn_proc_mesh_3d: mesh_key must not be empty"),
        ));
        return -1;
    }
    let positions = match parse_vec3_list(&positions_arr, "positions") {
        Ok(v) if !v.is_empty() => v,
        Ok(_) => {
            f.logs.push((
                LogLevel::Warn,
                String::from("spawn_proc_mesh_3d: positions must not be empty"),
            ));
            return -1;
        }
        Err(msg) => {
            f.logs.push((LogLevel::Warn, format!("spawn_proc_mesh_3d: {msg}")));
            return -1;
        }
    };
    let vert_count = positions.len();
    let normals = match parse_vec3_list(&normals_arr, "normals") {
        Ok(v) if v.is_empty() || v.len() == vert_count => v,
        Ok(v) => {
            f.logs.push((
                LogLevel::Warn,
                format!(
                    "spawn_proc_mesh_3d: normals count {} does not match vertex count {vert_count}",
                    v.len()
                ),
            ));
            return -1;
        }
        Err(msg) => {
            f.logs.push((LogLevel::Warn, format!("spawn_proc_mesh_3d: {msg}")));
            return -1;
        }
    };
    let uvs = match parse_vec2_list(&uvs_arr, "uvs") {
        Ok(v) if v.is_empty() || v.len() == vert_count => v,
        Ok(v) => {
            f.logs.push((
                LogLevel::Warn,
                format!(
                    "spawn_proc_mesh_3d: uvs count {} does not match vertex count {vert_count}",
                    v.len()
                ),
            ));
            return -1;
        }
        Err(msg) => {
            f.logs.push((LogLevel::Warn, format!("spawn_proc_mesh_3d: {msg}")));
            return -1;
        }
    };
    let indices = match parse_indices(&indices_arr, vert_count) {
        Ok(v) => v,
        Err(msg) => {
            f.logs.push((LogLevel::Warn, format!("spawn_proc_mesh_3d: {msg}")));
            return -1;
        }
    };
    let position = match array_to_vec3_or_default(&pos, [0.0, 0.0, 0.0]) {
        Some(v) => v,
        None => {
            f.logs.push((
                LogLevel::Warn,
                String::from("spawn_proc_mesh_3d: invalid pos array, defaulting to [0,0,0]"),
            ));
            [0.0, 0.0, 0.0]
        }
    };

    let auto_uvs = if uvs.is_empty() {
        generate_default_uvs(&positions)
    } else {
        uvs
    };
    let compute_normals = normals.is_empty();
    let mut vertices = Vec::with_capacity(vert_count);
    for i in 0..vert_count {
        vertices.push(MeshVertex3D {
            position: positions[i],
            normal: if compute_normals {
                [0.0, 0.0, 0.0]
            } else {
                normals[i]
            },
            uv: auto_uvs[i],
            ..Default::default()
        });
    }
    if compute_normals {
        compute_vertex_normals(&mut vertices, &indices);
    }
    let (aabb_min, aabb_max) = compute_aabb(&vertices);
    let mut mesh_data = MeshData3D {
        vertices,
        indices,
        aabb_min,
        aabb_max,
    };
    mesh_data.recompute_tangents();

    let patch = parse_material_patch(opts);
    let color = patch.color.unwrap_or([1.0, 1.0, 1.0, 1.0]);
    let unlit = patch.unlit.unwrap_or(false);
    let mut mat = Material3D {
        merge_mode: MaterialMergeMode3D::Override,
        ..Default::default()
    };
    apply_patch_fields(&mut mat, patch);

    let asset_path = format!("proc:{stripped_key}");
    f.proc_mesh_queue.push((stripped_key.to_string(), mesh_data));

    let id = f.next_spawn_id.max(1);
    f.next_spawn_id = id + 1;
    let mut ent = EntityData::new_empty(id, name);
    if let Some(tag) = opts.get("tag").and_then(|d| d.clone().into_string().ok()) {
        ent.tag = tag;
    }
    ent.transform.position = position;
    if let Some(r) = opts.get("rot_deg").and_then(dyn_to_vec3) {
        ent.transform.rotation_deg = r;
    }
    if let Some(sc) = opts.get("scale").and_then(dyn_to_vec3) {
        ent.transform.scale = sc;
    }
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        color,
        unlit,
        asset_path: Some(asset_path),
        submesh: 0,
        cast_shadows: opts
            .get("cast_shadows")
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(true),
        receive_shadows: opts
            .get("receive_shadows")
            .and_then(|d| d.as_bool().ok())
            .unwrap_or(true),
    });
    ent.material3d = Some(mat);
    ent.collider3d = parse_collider_option(
        opts,
        ColliderShape3D::TriMesh,
        Some((aabb_min, aabb_max)),
    );
    f.spawn_queue.push(ent);
    id as i64
}

pub(crate) fn register_api_3d_proc(engine: &mut Engine, shared: Arc<Mutex<SharedScriptFrame>>) {
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_primitive_3d",
            move |name: &str,
                  shape: &str,
                  pos: Array,
                  rot_deg: Array,
                  scale: Array,
                  opts: Map|
                  -> i64 {
                spawn_primitive_3d_impl(&s, name, shape, pos, rot_deg, scale, &opts)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_primitive_3d",
            move |name: &str, shape: &str, pos: Array, rot_deg: Array, scale: Array| -> i64 {
                spawn_primitive_3d_impl(&s, name, shape, pos, rot_deg, scale, &Map::new())
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_proc_mesh_3d",
            move |name: &str,
                  mesh_key: &str,
                  positions: Array,
                  normals: Array,
                  uvs: Array,
                  indices: Array,
                  pos: Array,
                  opts: Map|
                  -> i64 {
                spawn_proc_mesh_3d_impl(
                    &s, name, mesh_key, positions, normals, uvs, indices, pos, &opts,
                )
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_proc_mesh_3d",
            move |name: &str,
                  mesh_key: &str,
                  positions: Array,
                  normals: Array,
                  uvs: Array,
                  indices: Array,
                  pos: Array|
                  -> i64 {
                spawn_proc_mesh_3d_impl(
                    &s,
                    name,
                    mesh_key,
                    positions,
                    normals,
                    uvs,
                    indices,
                    pos,
                    &Map::new(),
                )
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_material_3d", move |id: i64, mat_map: Map| {
            if id > 0 {
                let patch = parse_material_patch(&mat_map);
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetMaterial3D(id as u64, Box::new(patch)));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_shader_params_3d",
            move |id: i64, p0: f64, p1: f64, p2: f64, p3: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetShaderParams3D(
                            id as u64,
                            [p0 as f32, p1 as f32, p2 as f32, p3 as f32],
                        ));
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::ScriptHost;
    use flopr_core::{
        AlphaMode3D, ColliderShape3D, EngineWorld, EntityData, LogLevel, Material3D,
        MaterialPattern3D, MeshKind, Script, ScriptValue,
    };
    use std::fs;

    #[test]
    fn rhai_spawn_primitive_and_proc_mesh_3d_work() {
        let dir = std::env::temp_dir().join("flopr_script_proc3d_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let src = r#"
fn on_start() {
    let p_id = spawn_primitive_3d(
        "Orb",
        "sphere",
        [1.0, 2.0, -3.0],
        [0.0, 45.0, 0.0],
        [1.5, 1.5, 1.5],
        #{
            color: [0.2, 0.6, 0.9],
            metallic: 0.7,
            roughness: 0.25,
            emissive: [0.1, 0.2, 0.3],
            emissive_strength: 2.0,
            pattern: "metal",
            shader: "shaders/orb.wgsl",
            shader_params: [1.0, 2.0, 3.0, 4.0],
            collider: "sphere",
            is_static: false,
            tag: "orb_tag",
            double_sided: true,
            alpha_mode: "mask",
            alpha_cutoff: 0.4,
        }
    );
    set_global("prim_id", p_id);
    set_material_3d(p_id, #{ roughness: 0.12, wetness: 0.5, pattern: "grid" });
    set_shader_params_3d(p_id, 9.0, 8.0, 7.0, 6.0);

    let q_id = spawn_proc_mesh_3d(
        "CustomQuad",
        "quad_tile",
        [-1.0, 0.0, -1.0,  1.0, 0.0, -1.0,  1.0, 0.0, 1.0,  -1.0, 0.0, 1.0],
        [],
        [],
        [0, 2, 1, 0, 3, 2],
        [0.0, 0.5, 0.0],
        #{
            color: [0.8, 0.4, 0.2, 0.9],
            collider: true,
            tag: "proc_floor",
        }
    );
    set_global("proc_id", q_id);

    let bad_idx = spawn_proc_mesh_3d(
        "BadIdx",
        "bad_idx_key",
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        [],
        [],
        [0, 1, 99],
        [0.0, 0.0, 0.0],
        #{}
    );
    set_global("bad_idx", bad_idx);

    let bad_pos = spawn_proc_mesh_3d(
        "BadPos",
        "bad_pos_key",
        [0.0, 1.0],
        [],
        [],
        [0, 0, 0],
        [0.0, 0.0, 0.0],
        #{}
    );
    set_global("bad_pos", bad_pos);

    let bad_shape = spawn_primitive_3d("BadShape", "hypercube", [0, 0, 0], [0, 0, 0], [1, 1, 1], #{});
    set_global("bad_shape", bad_shape);
}
"#;
        fs::write(dir.join("scripts/proc3d.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let mut runner = EntityData::new_empty(0, "Runner");
        runner.script = Some(Script {
            path: String::from("scripts/proc3d.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(runner);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);

        let prim_id = match world.globals.get("prim_id") {
            Some(ScriptValue::Int(id)) => *id as u64,
            other => panic!("unexpected prim_id: {other:?}"),
        };
        let proc_id = match world.globals.get("proc_id") {
            Some(ScriptValue::Int(id)) => *id as u64,
            other => panic!("unexpected proc_id: {other:?}"),
        };
        assert_eq!(world.globals.get("bad_idx"), Some(&ScriptValue::Int(-1)));
        assert_eq!(world.globals.get("bad_pos"), Some(&ScriptValue::Int(-1)));
        assert_eq!(world.globals.get("bad_shape"), Some(&ScriptValue::Int(-1)));

        let warn_count = world
            .logs
            .iter()
            .filter(|l| matches!(l.level, LogLevel::Warn))
            .count();
        assert!(warn_count >= 3, "expected >= 3 warning logs, got {warn_count}");

        let prim = world.get_entity_data(prim_id).expect("prim entity missing");
        assert_eq!(prim.name, "Orb");
        assert_eq!(prim.tag, "orb_tag");
        assert_eq!(prim.mesh.as_ref().unwrap().kind, MeshKind::Sphere);
        assert!((prim.transform.position[0] - 1.0).abs() < 1e-4);
        assert!((prim.transform.position[1] - 2.0).abs() < 1e-2);
        assert!((prim.transform.position[2] - (-3.0)).abs() < 1e-4);
        assert_eq!(prim.transform.scale, [1.5, 1.5, 1.5]);
        assert!(matches!(
            prim.collider3d.as_ref().unwrap().shape,
            ColliderShape3D::Sphere { .. }
        ));
        assert!(!prim.collider3d.as_ref().unwrap().is_static);

        let pmat: Material3D = prim.material3d.expect("prim material missing");
        assert!((pmat.metallic - 0.7).abs() < 1e-4);
        assert!((pmat.roughness - 0.12).abs() < 1e-4);
        assert!((pmat.wetness - 0.5).abs() < 1e-4);
        assert_eq!(pmat.pattern, MaterialPattern3D::Grid);
        assert_eq!(pmat.shader.as_deref(), Some("shaders/orb.wgsl"));
        assert_eq!(pmat.shader_params, [9.0, 8.0, 7.0, 6.0]);
        assert!(pmat.double_sided);
        assert_eq!(pmat.alpha_mode, AlphaMode3D::Mask { cutoff: 0.4 });
        assert_eq!(pmat.base_color, [0.2, 0.6, 0.9, 1.0]);

        let proc_ent = world.get_entity_data(proc_id).expect("proc entity missing");
        assert_eq!(proc_ent.name, "CustomQuad");
        assert_eq!(proc_ent.tag, "proc_floor");
        assert_eq!(
            proc_ent.mesh.as_ref().unwrap().asset_path.as_deref(),
            Some("proc:quad_tile")
        );
        assert_eq!(
            proc_ent.collider3d.as_ref().unwrap().shape,
            ColliderShape3D::TriMesh
        );

        let stored = world
            .get_proc_mesh_3d("quad_tile")
            .expect("proc mesh missing in world.proc_meshes_3d");
        assert_eq!(stored.vertices.len(), 4);
        assert_eq!(stored.indices.len(), 6);
        assert!(stored.vertices.iter().all(|v| v.normal[1] > 0.99));

        assert!(world.get_proc_mesh_3d("bad_idx_key").is_none());
        assert!(world.get_proc_mesh_3d("bad_pos_key").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
