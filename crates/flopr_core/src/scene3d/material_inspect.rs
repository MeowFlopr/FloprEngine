use crate::components::{EntityMeta, Mesh3D, MeshKind};
use crate::scene3d::components3d::{
    AlphaMode3D, Material3D, MaterialField3D, MaterialMergeMode3D, MaterialPattern3D,
    MaterialSlotOverride3D,
};
use crate::scene3d::gltf_io::{
    GltfMaterialEntry, GltfSceneAsset, linear_to_srgb, parse_gltf_bytes, srgb_to_linear_channel,
};
use crate::scene3d::material_presets::find_surface_preset;
use crate::scene3d::terrain3d::Terrain3D;
use crate::world::EngineWorld;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn is_default_white_rgba(c: [f32; 4]) -> bool {
    approx_eq(c[0], 1.0) && approx_eq(c[1], 1.0) && approx_eq(c[2], 1.0) && approx_eq(c[3], 1.0)
}

fn apply_tex_override(
    apply: bool,
    src: &Option<String>,
    dst: &mut Option<String>,
    emb_slot: &mut Option<usize>,
) {
    if !apply {
        return;
    }
    if let Some(s) = src.as_deref().filter(|s| !s.trim().is_empty()) {
        *dst = Some(s.trim().to_string());
    } else {
        *dst = None;
    }
    *emb_slot = None;
}

pub fn merge_gltf_material(
    embedded: &GltfMaterialEntry,
    override_mat: &Material3D,
) -> (Material3D, [Option<usize>; 5]) {
    match override_mat.merge_mode {
        MaterialMergeMode3D::Replace => (override_mat.clone(), [None; 5]),
        MaterialMergeMode3D::Legacy => {
            if override_mat.is_legacy_implicit_full_replace() {
                return (override_mat.clone(), [None; 5]);
            }
            merge_with_embedded(embedded, override_mat, false, false)
        }
        MaterialMergeMode3D::Tint => merge_with_embedded(embedded, override_mat, true, true),
        MaterialMergeMode3D::Override => merge_with_embedded(embedded, override_mat, false, true),
    }
}

fn merge_with_embedded(
    embedded: &GltfMaterialEntry,
    override_mat: &Material3D,
    tint_base_color: bool,
    allow_explicit_clear: bool,
) -> (Material3D, [Option<usize>; 5]) {
    let def = Material3D::default();
    let mut merged = embedded.material.clone();
    let mut emb = [
        embedded.albedo_tex_index,
        embedded.normal_tex_index,
        embedded.mr_tex_index,
        embedded.ao_tex_index,
        embedded.emissive_tex_index,
    ];
    let use_mask = allow_explicit_clear && !override_mat.set_fields.is_empty();
    let has = |f: MaterialField3D| override_mat.is_field_set(f);

    if tint_base_color {
        if !is_default_white_rgba(override_mat.base_color) {
            let lin_e = [
                srgb_to_linear_channel(merged.base_color[0]),
                srgb_to_linear_channel(merged.base_color[1]),
                srgb_to_linear_channel(merged.base_color[2]),
            ];
            let lin_t = [
                srgb_to_linear_channel(override_mat.base_color[0]),
                srgb_to_linear_channel(override_mat.base_color[1]),
                srgb_to_linear_channel(override_mat.base_color[2]),
            ];
            merged.base_color = [
                linear_to_srgb(lin_e[0] * lin_t[0]),
                linear_to_srgb(lin_e[1] * lin_t[1]),
                linear_to_srgb(lin_e[2] * lin_t[2]),
                (merged.base_color[3] * override_mat.base_color[3]).clamp(0.0, 1.0),
            ];
        }
    } else if allow_explicit_clear
        && if use_mask {
            has(MaterialField3D::BaseColor)
        } else {
            !is_default_white_rgba(override_mat.base_color)
        }
    {
        merged.base_color = override_mat.base_color;
    }

    let custom_tex_set = |opt: &Option<String>| opt.as_deref().is_some_and(|s| !s.trim().is_empty());
    apply_tex_override(
        allow_explicit_clear
            && if use_mask {
                has(MaterialField3D::AlbedoTexture)
            } else {
                custom_tex_set(&override_mat.albedo_texture)
            },
        &override_mat.albedo_texture,
        &mut merged.albedo_texture,
        &mut emb[0],
    );
    apply_tex_override(
        if use_mask {
            has(MaterialField3D::NormalTexture)
        } else {
            custom_tex_set(&override_mat.normal_texture)
        },
        &override_mat.normal_texture,
        &mut merged.normal_texture,
        &mut emb[1],
    );
    apply_tex_override(
        if use_mask {
            has(MaterialField3D::MetallicRoughnessTexture)
        } else {
            custom_tex_set(&override_mat.metallic_roughness_texture)
        },
        &override_mat.metallic_roughness_texture,
        &mut merged.metallic_roughness_texture,
        &mut emb[2],
    );
    apply_tex_override(
        if use_mask {
            has(MaterialField3D::AoTexture)
        } else {
            custom_tex_set(&override_mat.ao_texture)
        },
        &override_mat.ao_texture,
        &mut merged.ao_texture,
        &mut emb[3],
    );
    apply_tex_override(
        if use_mask {
            has(MaterialField3D::EmissiveTexture)
        } else {
            custom_tex_set(&override_mat.emissive_texture)
        },
        &override_mat.emissive_texture,
        &mut merged.emissive_texture,
        &mut emb[4],
    );

    if if use_mask { has(MaterialField3D::Metallic) } else { !approx_eq(override_mat.metallic, def.metallic) } {
        merged.metallic = override_mat.metallic;
    }
    if if use_mask { has(MaterialField3D::Roughness) } else { !approx_eq(override_mat.roughness, def.roughness) } {
        merged.roughness = override_mat.roughness;
    }
    if if use_mask { has(MaterialField3D::NormalScale) } else { !approx_eq(override_mat.normal_scale, def.normal_scale) } {
        merged.normal_scale = override_mat.normal_scale;
    }
    if if use_mask { has(MaterialField3D::AoStrength) } else { !approx_eq(override_mat.ao_strength, def.ao_strength) } {
        merged.ao_strength = override_mat.ao_strength;
    }
    if if use_mask {
        has(MaterialField3D::Emissive)
    } else {
        !approx_eq(override_mat.emissive[0], def.emissive[0])
            || !approx_eq(override_mat.emissive[1], def.emissive[1])
            || !approx_eq(override_mat.emissive[2], def.emissive[2])
    } {
        merged.emissive = override_mat.emissive;
    }
    if if use_mask { has(MaterialField3D::EmissiveStrength) } else { !approx_eq(override_mat.emissive_strength, def.emissive_strength) } {
        merged.emissive_strength = override_mat.emissive_strength;
    }
    if if use_mask { has(MaterialField3D::AlphaMode) } else { !matches!(override_mat.alpha_mode, AlphaMode3D::Opaque) } {
        merged.alpha_mode = override_mat.alpha_mode;
    }
    if use_mask {
        if has(MaterialField3D::DoubleSided) {
            merged.double_sided = override_mat.double_sided;
        }
        if has(MaterialField3D::Unlit) {
            merged.unlit = override_mat.unlit;
        }
    } else {
        merged.double_sided = merged.double_sided || override_mat.double_sided;
        if override_mat.unlit {
            merged.unlit = true;
        }
    }
    if if use_mask {
        has(MaterialField3D::UvScale)
    } else {
        !approx_eq(override_mat.uv_scale[0], def.uv_scale[0])
            || !approx_eq(override_mat.uv_scale[1], def.uv_scale[1])
    } {
        merged.uv_scale = override_mat.uv_scale;
    }
    if if use_mask {
        has(MaterialField3D::UvOffset)
    } else {
        !approx_eq(override_mat.uv_offset[0], def.uv_offset[0])
            || !approx_eq(override_mat.uv_offset[1], def.uv_offset[1])
    } {
        merged.uv_offset = override_mat.uv_offset;
    }
    if if use_mask { has(MaterialField3D::ToonSteps) } else { override_mat.toon_steps > 0 } {
        merged.toon_steps = override_mat.toon_steps;
    }
    if if use_mask { has(MaterialField3D::DiffuseWrap) } else { override_mat.diffuse_wrap > 0.0 } {
        merged.diffuse_wrap = override_mat.diffuse_wrap;
    }
    if if use_mask { has(MaterialField3D::RimStrength) } else { override_mat.rim_strength > 0.0 } {
        merged.rim_strength = override_mat.rim_strength;
        if !use_mask {
            merged.rim_color = override_mat.rim_color;
        }
    }
    if use_mask && has(MaterialField3D::RimColor) {
        merged.rim_color = override_mat.rim_color;
    }
    if if use_mask { has(MaterialField3D::ShadowColor) } else { override_mat.shadow_color.is_some() } {
        merged.shadow_color = override_mat.shadow_color;
    }
    if if use_mask { has(MaterialField3D::OutlineWidth) } else { override_mat.outline_width > 0.0 } {
        merged.outline_width = override_mat.outline_width;
        if !use_mask {
            merged.outline_color = override_mat.outline_color;
        }
    }
    if use_mask && has(MaterialField3D::OutlineColor) {
        merged.outline_color = override_mat.outline_color;
    }
    if if use_mask { has(MaterialField3D::Clearcoat) } else { override_mat.clearcoat > 0.0 } {
        merged.clearcoat = override_mat.clearcoat;
        if !use_mask {
            merged.clearcoat_roughness = override_mat.clearcoat_roughness;
        }
    }
    if use_mask && has(MaterialField3D::ClearcoatRoughness) {
        merged.clearcoat_roughness = override_mat.clearcoat_roughness;
    }
    if if use_mask { has(MaterialField3D::Subsurface) } else { override_mat.subsurface > 0.0 } {
        merged.subsurface = override_mat.subsurface;
        if !use_mask {
            merged.subsurface_color = override_mat.subsurface_color;
        }
    }
    if use_mask && has(MaterialField3D::SubsurfaceColor) {
        merged.subsurface_color = override_mat.subsurface_color;
    }
    if if use_mask { has(MaterialField3D::Sheen) } else { override_mat.sheen > 0.0 } {
        merged.sheen = override_mat.sheen;
    }
    if if use_mask { has(MaterialField3D::PixelArt) } else { override_mat.pixel_art } {
        merged.pixel_art = override_mat.pixel_art;
    }
    if if use_mask { has(MaterialField3D::Pattern) } else { override_mat.pattern != MaterialPattern3D::None } {
        merged.pattern = override_mat.pattern;
        if !use_mask {
            merged.pattern_scale = override_mat.pattern_scale;
            merged.pattern_strength = override_mat.pattern_strength;
        }
    }
    if use_mask && has(MaterialField3D::PatternScale) {
        merged.pattern_scale = override_mat.pattern_scale;
    }
    if use_mask && has(MaterialField3D::PatternStrength) {
        merged.pattern_strength = override_mat.pattern_strength;
    }
    if if use_mask { has(MaterialField3D::TileSizeM) } else { override_mat.tile_size_m.is_some() } {
        merged.tile_size_m = override_mat.tile_size_m;
    }
    if if use_mask { has(MaterialField3D::Triplanar) } else { override_mat.triplanar } {
        merged.triplanar = override_mat.triplanar;
    }
    if if use_mask {
        has(MaterialField3D::SurfacePreset)
    } else {
        override_mat.surface_preset.is_some()
    } {
        merged.surface_preset = override_mat.surface_preset.clone();
    }
    if if use_mask {
        has(MaterialField3D::Wetness)
    } else {
        override_mat.wetness > 0.001
    } {
        merged.wetness = override_mat.wetness;
    }
    if if use_mask {
        has(MaterialField3D::VariationSeed)
    } else {
        override_mat.variation_seed != 0
    } {
        merged.variation_seed = override_mat.variation_seed;
    }
    if if use_mask {
        has(MaterialField3D::Shader)
    } else {
        override_mat.shader.is_some()
    } {
        merged.shader = override_mat.shader.clone();
    }
    if if use_mask {
        has(MaterialField3D::ShaderParams)
    } else {
        override_mat.shader_params != [0.0; 4]
    } {
        merged.shader_params = override_mat.shader_params;
    }

    (merged, emb)
}

fn slot_matches_material(
    slot: &MaterialSlotOverride3D,
    asset_materials: &[GltfMaterialEntry],
    material_index: usize,
) -> bool {
    if let Some(si) = slot.slot_index
        && si != material_index
    {
        return false;
    }
    if let Some(ref raw_name) = slot.slot_name {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let name_matches = asset_materials
            .get(material_index)
            .is_some_and(|m| m.name.trim() == trimmed);
        let unique = asset_materials
            .iter()
            .filter(|m| m.name.trim() == trimmed)
            .count()
            == 1;
        return name_matches && unique;
    }
    slot.slot_index.is_some()
}

pub fn resolve_asset_submesh_material_indexed(
    override_mat: Option<&Material3D>,
    asset_materials: &[GltfMaterialEntry],
    material_index: Option<usize>,
    mesh_unlit: bool,
) -> (Material3D, [Option<usize>; 5], bool) {
    let embedded = material_index.and_then(|mi| asset_materials.get(mi));
    let (mut mat, mut emb) = match (override_mat, embedded) {
        (Some(ov), Some(gm)) => {
            if ov.has_only_slot_overrides() {
                (
                    gm.material.clone(),
                    [
                        gm.albedo_tex_index,
                        gm.normal_tex_index,
                        gm.mr_tex_index,
                        gm.ao_tex_index,
                        gm.emissive_tex_index,
                    ],
                )
            } else {
                merge_gltf_material(gm, ov)
            }
        }
        (Some(ov), None) => (ov.clone(), [None; 5]),
        (None, Some(gm)) => (
            gm.material.clone(),
            [
                gm.albedo_tex_index,
                gm.normal_tex_index,
                gm.mr_tex_index,
                gm.ao_tex_index,
                gm.emissive_tex_index,
            ],
        ),
        (None, None) => (Material3D::default(), [None; 5]),
    };

    let mut slot_override_applied = false;
    if let (Some(ov), Some(mi)) = (override_mat, material_index) {
        for slot in &ov.slot_overrides {
            if slot_matches_material(slot, asset_materials, mi) {
                let mut slot_mat = slot.material.clone();
                slot_mat.merge_mode = slot.mode;
                let base_entry = GltfMaterialEntry {
                    name: embedded.map(|e| e.name.clone()).unwrap_or_default(),
                    material: mat,
                    albedo_tex_index: emb[0],
                    normal_tex_index: emb[1],
                    mr_tex_index: emb[2],
                    ao_tex_index: emb[3],
                    emissive_tex_index: emb[4],
                };
                let (next_mat, next_emb) = merge_gltf_material(&base_entry, &slot_mat);
                mat = next_mat;
                emb = next_emb;
                slot_override_applied = true;
            }
        }
    }

    if mesh_unlit {
        mat.unlit = true;
    }
    (mat, emb, slot_override_applied)
}

pub fn pattern_roughness_range(pattern: MaterialPattern3D) -> Option<[f32; 2]> {
    match pattern {
        MaterialPattern3D::None => None,
        MaterialPattern3D::Grass => Some([0.82, 0.96]),
        MaterialPattern3D::Stone => Some([0.72, 0.92]),
        MaterialPattern3D::Brick => Some([0.75, 0.95]),
        MaterialPattern3D::Wood => Some([0.55, 0.78]),
        MaterialPattern3D::Metal => Some([0.28, 0.48]),
        MaterialPattern3D::Sand => Some([0.85, 0.96]),
        MaterialPattern3D::Snow => Some([0.65, 0.85]),
        MaterialPattern3D::Cobble => Some([0.72, 0.92]),
        MaterialPattern3D::Grid => Some([0.62, 0.75]),
        MaterialPattern3D::Fabric => Some([0.82, 0.95]),
    }
}

pub fn image_dimensions_from_bytes(bytes: &[u8]) -> Option<[u32; 2]> {
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some([w, h]);
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if marker == 0x00 || (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
                i += 2;
                continue;
            }
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if len < 2 || i + 2 + len > bytes.len() {
                break;
            }
            if matches!(
                marker,
                0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
            ) && i + 9 <= bytes.len()
            {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some([w, h]);
            }
            i += 2 + len;
        }
    }
    None
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelInspection {
    pub channel: String,
    pub source: String,
    pub color_space: String,
    pub resolution: Option<[u32; 2]>,
    pub factor: String,
    pub missing: bool,
    pub fallback_applied: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedMaterialReport {
    pub entity_id: u64,
    pub entity_name: String,
    pub source_kind: String,
    pub asset_path: Option<String>,
    pub slot_index: Option<usize>,
    pub slot_name: Option<String>,
    pub merge_mode: String,
    pub slot_override_applied: bool,
    pub legacy_full_replace: bool,
    pub base_color_srgb: [f32; 4],
    pub base_color_linear: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub effective_roughness_range: [f32; 2],
    pub normal_scale: f32,
    pub ao_strength: f32,
    pub emissive_srgb: [f32; 3],
    pub emissive_strength: f32,
    pub alpha_mode: String,
    pub double_sided: bool,
    pub unlit: bool,
    pub pattern: String,
    pub uv_mode: String,
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
    pub tile_size_m: Option<[f32; 2]>,
    pub triplanar: bool,
    pub surface_preset: Option<String>,
    pub wetness: f32,
    pub variation_seed: u32,
    pub world_axis_scale_m: [f32; 3],
    pub effective_face_repeats: Option<BTreeMap<String, [f32; 2]>>,
    pub channels: Vec<ChannelInspection>,
    pub missing_files: Vec<String>,
    pub substitutions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SceneMaterialsReport {
    pub total_materials: usize,
    pub entities_inspected: usize,
    pub missing_file_count: usize,
    pub materials: Vec<ResolvedMaterialReport>,
}

#[allow(clippy::too_many_arguments)]
fn inspect_channel(
    world: &EngineWorld,
    asset: Option<&GltfSceneAsset>,
    asset_path: Option<&str>,
    channel: &str,
    explicit_path: Option<&str>,
    emb_idx: Option<usize>,
    proc_source: Option<&str>,
    color_space: &str,
    factor: String,
    default_desc: &str,
    missing_files: &mut Vec<String>,
    substitutions: &mut Vec<String>,
) -> ChannelInspection {
    if let Some(rel) = explicit_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(bytes) = world.read_project_bytes(rel) {
            return ChannelInspection {
                channel: channel.to_string(),
                source: format!("file:{rel}"),
                color_space: color_space.to_string(),
                resolution: image_dimensions_from_bytes(&bytes),
                factor,
                missing: false,
                fallback_applied: None,
            };
        }
        missing_files.push(format!("{channel}: {rel}"));
        let fb = format!("missing '{rel}' -> {default_desc}");
        substitutions.push(format!("{channel}: {fb}"));
        return ChannelInspection {
            channel: channel.to_string(),
            source: format!("missing:{rel}"),
            color_space: color_space.to_string(),
            resolution: None,
            factor,
            missing: true,
            fallback_applied: Some(fb),
        };
    }

    if let (Some(a), Some(idx)) = (asset, emb_idx) {
        let res = a
            .textures
            .get(idx)
            .and_then(|t| image_dimensions_from_bytes(&t.bytes));
        let ap = asset_path.unwrap_or("asset.glb");
        return ChannelInspection {
            channel: channel.to_string(),
            source: format!("glb:{ap}#tex_{idx}"),
            color_space: color_space.to_string(),
            resolution: res,
            factor,
            missing: false,
            fallback_applied: None,
        };
    }

    if let Some(psrc) = proc_source {
        return ChannelInspection {
            channel: channel.to_string(),
            source: psrc.to_string(),
            color_space: color_space.to_string(),
            resolution: Some([256, 256]),
            factor,
            missing: false,
            fallback_applied: None,
        };
    }

    substitutions.push(format!("{channel}: {default_desc}"));
    ChannelInspection {
        channel: channel.to_string(),
        source: String::from("default_solid"),
        color_space: color_space.to_string(),
        resolution: Some([1, 1]),
        factor,
        missing: false,
        fallback_applied: Some(default_desc.to_string()),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_report_entry(
    world: &EngineWorld,
    entity_id: u64,
    entity_name: &str,
    source_kind: &str,
    asset: Option<&GltfSceneAsset>,
    asset_path: Option<&str>,
    slot_index: Option<usize>,
    slot_name: Option<String>,
    merge_mode: MaterialMergeMode3D,
    slot_override_applied: bool,
    legacy_full_replace: bool,
    mat: &Material3D,
    emb: [Option<usize>; 5],
    world_axis_scale_m: [f32; 3],
    mesh_kind: Option<MeshKind>,
) -> ResolvedMaterialReport {
    let mut missing_files = Vec::new();
    let mut substitutions = Vec::new();
    if legacy_full_replace {
        substitutions.push(String::from(
            "legacy_merge_mode replaced embedded GLB submaterial and textures",
        ));
    }

    let preset_spec = mat.surface_preset.as_deref().and_then(find_surface_preset);
    let preset_src = preset_spec.map(|sp| {
        format!(
            "preset:{}:seed_{}:wet_{:.2}",
            sp.id,
            mat.variation_seed,
            mat.wetness.clamp(0.0, 1.0)
        )
    });
    let has_proc = mat.pattern != MaterialPattern3D::None;
    let proc_tag = if let Some(ref s) = preset_src {
        Some(s.clone())
    } else if has_proc {
        Some(format!("procedural:{}", mat.pattern.as_str()))
    } else {
        None
    };
    let eff_normal_scale = if has_proc && preset_spec.is_none() && mat.normal_texture.is_none() && emb[1].is_none() {
        mat.normal_scale * mat.pattern_strength.clamp(0.0, 2.0)
    } else {
        mat.normal_scale
    };
    let eff_uv_scale = if has_proc && preset_spec.is_none() {
        let ps = mat.pattern_scale.max(0.01);
        [mat.uv_scale[0] * ps, mat.uv_scale[1] * ps]
    } else {
        mat.uv_scale
    };

    let channels = vec![
        inspect_channel(
            world,
            asset,
            asset_path,
            "albedo",
            mat.albedo_texture.as_deref(),
            emb[0],
            proc_tag.as_deref(),
            "sRGB (Rgba8UnormSrgb)",
            format!(
                "base_color_srgb=[{:.3},{:.3},{:.3},{:.3}]",
                mat.base_color[0], mat.base_color[1], mat.base_color[2], mat.base_color[3]
            ),
            "1x1 white sRGB (uses base_color directly)",
            &mut missing_files,
            &mut substitutions,
        ),
        inspect_channel(
            world,
            asset,
            asset_path,
            "normal",
            mat.normal_texture.as_deref(),
            emb[1],
            proc_tag.as_deref(),
            "Linear (Rgba8Unorm)",
            format!("normal_scale={eff_normal_scale:.3}"),
            "1x1 flat normal (128,128,255)",
            &mut missing_files,
            &mut substitutions,
        ),
        inspect_channel(
            world,
            asset,
            asset_path,
            "metallic_roughness",
            mat.metallic_roughness_texture.as_deref(),
            emb[2],
            proc_tag.as_deref(),
            "Linear (Rgba8Unorm)",
            format!("metallic={:.3}, roughness={:.3}", mat.metallic, mat.roughness),
            "1x1 white linear (uses metallic/roughness scalars directly)",
            &mut missing_files,
            &mut substitutions,
        ),
        inspect_channel(
            world,
            asset,
            asset_path,
            "ao",
            mat.ao_texture.as_deref(),
            emb[3],
            preset_src.as_deref(),
            "Linear (Rgba8Unorm)",
            format!("ao_strength={:.3}", mat.ao_strength),
            "1x1 white linear (no baked texture AO)",
            &mut missing_files,
            &mut substitutions,
        ),
        inspect_channel(
            world,
            asset,
            asset_path,
            "emissive",
            mat.emissive_texture.as_deref(),
            emb[4],
            None,
            "sRGB (Rgba8UnormSrgb)",
            format!(
                "emissive_srgb=[{:.3},{:.3},{:.3}] * {:.3}",
                mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.emissive_strength
            ),
            "1x1 white sRGB (multiplied by emissive color)",
            &mut missing_files,
            &mut substitutions,
        ),
    ];

    let mr_uses_proc = mat.metallic_roughness_texture.is_none() && emb[2].is_none() && (has_proc || preset_spec.is_some());
    let effective_roughness_range = if let Some(sp) = preset_spec.filter(|_| mat.metallic_roughness_texture.is_none() && emb[2].is_none()) {
        let wet = mat.wetness.clamp(0.0, 1.0);
        let rmin = if wet > 0.05 { 0.06 } else { sp.roughness_range[0] };
        [
            (rmin * mat.roughness).clamp(0.045, 1.0),
            (sp.roughness_range[1] * mat.roughness).clamp(0.045, 1.0),
        ]
    } else if mr_uses_proc {
        if let Some([rmin, rmax]) = pattern_roughness_range(mat.pattern) {
            [
                (rmin * mat.roughness).clamp(0.045, 1.0),
                (rmax * mat.roughness).clamp(0.045, 1.0),
            ]
        } else {
            [mat.roughness, mat.roughness]
        }
    } else {
        [mat.roughness, mat.roughness]
    };

    let uv_mode = match (mat.triplanar, mat.tile_size_m) {
        (true, Some(_)) => String::from("triplanar_tile_m"),
        (true, None) => String::from("triplanar_uv"),
        (false, Some(_)) => String::from("tile_size_m"),
        (false, None) => String::from("explicit_uv"),
    };

    let effective_face_repeats = if let Some([tx, ty]) = mat.tile_size_m {
        let tx = tx.max(0.001);
        let ty = ty.max(0.001);
        let [sx, sy, sz] = world_axis_scale_m;
        let mut faces = BTreeMap::new();
        match mesh_kind {
            Some(MeshKind::Plane) => {
                faces.insert(
                    String::from("top"),
                    [(sx / tx) * eff_uv_scale[0], (sz / ty) * eff_uv_scale[1]],
                );
            }
            Some(MeshKind::Cube) | Some(MeshKind::Pyramid) | None => {
                faces.insert(
                    String::from("top_bottom"),
                    [(sx / tx) * eff_uv_scale[0], (sz / ty) * eff_uv_scale[1]],
                );
                faces.insert(
                    String::from("front_back"),
                    [(sx / tx) * eff_uv_scale[0], (sy / ty) * eff_uv_scale[1]],
                );
                faces.insert(
                    String::from("left_right"),
                    [(sz / tx) * eff_uv_scale[0], (sy / ty) * eff_uv_scale[1]],
                );
            }
            _ => {
                faces.insert(
                    String::from("scaled"),
                    [(sx / tx) * eff_uv_scale[0], (sy / ty) * eff_uv_scale[1]],
                );
            }
        }
        Some(faces)
    } else {
        None
    };

    let alpha_mode = match mat.alpha_mode {
        AlphaMode3D::Opaque => String::from("opaque"),
        AlphaMode3D::Mask { cutoff } => format!("mask(cutoff={cutoff:.2})"),
        AlphaMode3D::Blend => String::from("blend"),
    };

    let base_color_linear = [
        srgb_to_linear_channel(mat.base_color[0]),
        srgb_to_linear_channel(mat.base_color[1]),
        srgb_to_linear_channel(mat.base_color[2]),
        mat.base_color[3],
    ];

    ResolvedMaterialReport {
        entity_id,
        entity_name: entity_name.to_string(),
        source_kind: source_kind.to_string(),
        asset_path: asset_path.map(ToString::to_string),
        slot_index,
        slot_name,
        merge_mode: merge_mode.as_str().to_string(),
        slot_override_applied,
        legacy_full_replace,
        base_color_srgb: mat.base_color,
        base_color_linear,
        metallic: mat.metallic,
        roughness: mat.roughness,
        effective_roughness_range,
        normal_scale: eff_normal_scale,
        ao_strength: mat.ao_strength,
        emissive_srgb: mat.emissive,
        emissive_strength: mat.emissive_strength,
        alpha_mode,
        double_sided: mat.double_sided,
        unlit: mat.unlit,
        pattern: mat.pattern.as_str().to_string(),
        uv_mode,
        uv_scale: eff_uv_scale,
        uv_offset: mat.uv_offset,
        tile_size_m: mat.tile_size_m,
        triplanar: mat.triplanar,
        surface_preset: mat.surface_preset.clone(),
        wetness: mat.wetness,
        variation_seed: mat.variation_seed,
        world_axis_scale_m,
        effective_face_repeats,
        channels,
        missing_files,
        substitutions,
    }
}

fn load_glb_for_inspect(world: &EngineWorld, rel: &str) -> Option<GltfSceneAsset> {
    let bytes = world.read_project_bytes(rel).ok()?;
    let base = Path::new(rel).parent().unwrap_or(Path::new(""));
    let resolver = |uri: &str| world.read_project_bytes(base.join(uri).to_str()?).ok();
    parse_gltf_bytes(&bytes, Some(&resolver)).ok()
}

pub fn inspect_entity_materials(
    world: &EngineWorld,
    entity_id: u64,
    preloaded_glb: Option<&GltfSceneAsset>,
) -> Vec<ResolvedMaterialReport> {
    let Some(data) = world.get_entity_data(entity_id) else {
        return Vec::new();
    };
    let wm = world.world_matrix(entity_id);
    let world_axis_scale_m = [
        wm.x_axis.truncate().length(),
        wm.y_axis.truncate().length(),
        wm.z_axis.truncate().length(),
    ];

    if let Some(ref mesh) = data.mesh {
        if mesh.kind == MeshKind::Asset
            && let Some(ref ap) = mesh.asset_path
        {
            let loaded_owned = if preloaded_glb.is_none() {
                load_glb_for_inspect(world, ap)
            } else {
                None
            };
            let asset_opt = preloaded_glb.or(loaded_owned.as_ref());
            if let Some(asset) = asset_opt
                && !asset.materials.is_empty()
            {
                let mut out = Vec::with_capacity(asset.materials.len());
                let ov_opt = data.material3d.as_ref();
                let merge_mode = ov_opt.map_or(MaterialMergeMode3D::Legacy, |m| m.merge_mode);
                for (mi, gm) in asset.materials.iter().enumerate() {
                    let (resolved, emb, slot_applied) = resolve_asset_submesh_material_indexed(
                        ov_opt,
                        &asset.materials,
                        Some(mi),
                        mesh.unlit,
                    );
                    let legacy_replace = ov_opt.is_some_and(|ov| {
                        !ov.has_only_slot_overrides() && ov.is_legacy_implicit_full_replace()
                    });
                    out.push(build_report_entry(
                        world,
                        entity_id,
                        &data.name,
                        "glb_submaterial",
                        Some(asset),
                        Some(ap),
                        Some(mi),
                        (!gm.name.trim().is_empty()).then(|| gm.name.clone()),
                        merge_mode,
                        slot_applied,
                        legacy_replace,
                        &resolved,
                        emb,
                        world_axis_scale_m,
                        Some(MeshKind::Asset),
                    ));
                }
                return out;
            }
            let mat = data.material3d.clone().unwrap_or(Material3D {
                unlit: mesh.unlit,
                ..Default::default()
            });
            return vec![build_report_entry(
                world,
                entity_id,
                &data.name,
                "asset_fallback",
                None,
                Some(ap),
                None,
                None,
                mat.merge_mode,
                false,
                false,
                &mat,
                [None; 5],
                world_axis_scale_m,
                Some(MeshKind::Asset),
            )];
        }
        let mut mat = data.material3d.clone().unwrap_or(Material3D {
            base_color: mesh.color,
            unlit: mesh.unlit,
            ..Default::default()
        });
        if data.material3d.is_none() && mesh.unlit {
            mat.unlit = true;
        }
        return vec![build_report_entry(
            world,
            entity_id,
            &data.name,
            "primitive",
            None,
            None,
            None,
            None,
            mat.merge_mode,
            false,
            false,
            &mat,
            [None; 5],
            world_axis_scale_m,
            Some(mesh.kind),
        )];
    }

    if data.terrain3d.is_some() || data.material3d.is_some() {
        let mat = data.material3d.clone().unwrap_or(Material3D {
            roughness: 0.92,
            metallic: 0.0,
            pattern: MaterialPattern3D::Grass,
            pattern_scale: 1.0,
            pattern_strength: 0.45,
            ..Default::default()
        });
        return vec![build_report_entry(
            world,
            entity_id,
            &data.name,
            if data.terrain3d.is_some() { "terrain3d" } else { "material3d_only" },
            None,
            None,
            None,
            None,
            mat.merge_mode,
            false,
            false,
            &mat,
            [None; 5],
            world_axis_scale_m,
            None,
        )];
    }

    Vec::new()
}

pub fn inspect_scene_materials(
    world: &EngineWorld,
    entity_filter: Option<&str>,
    entity_id_filter: Option<u64>,
) -> SceneMaterialsReport {
    let mut glb_cache: HashMap<String, Option<GltfSceneAsset>> = HashMap::new();
    let mut targets: Vec<(u64, Option<String>)> = Vec::new();
    for (meta, mesh, mat, ter) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&Mesh3D>,
            Option<&Material3D>,
            Option<&Terrain3D>,
        )>()
        .iter()
    {
        if mesh.is_none() && mat.is_none() && ter.is_none() {
            continue;
        }
        if let Some(eid) = entity_id_filter
            && meta.id != eid
        {
            continue;
        }
        if let Some(name) = entity_filter
            && meta.name != name
        {
            continue;
        }
        let ap = mesh
            .filter(|m| m.kind == MeshKind::Asset)
            .and_then(|m| m.asset_path.clone());
        targets.push((meta.id, ap));
    }
    targets.sort_by_key(|(id, _)| *id);

    let mut materials = Vec::new();
    let entities_inspected = targets.len();
    for (id, ap_opt) in targets {
        let cached = ap_opt.as_ref().and_then(|ap| {
            glb_cache
                .entry(ap.clone())
                .or_insert_with(|| load_glb_for_inspect(world, ap))
                .as_ref()
        });
        materials.extend(inspect_entity_materials(world, id, cached));
    }

    let missing_file_count = materials.iter().map(|m| m.missing_files.len()).sum();
    SceneMaterialsReport {
        total_materials: materials.len(),
        entities_inspected,
        missing_file_count,
        materials,
    }
}
