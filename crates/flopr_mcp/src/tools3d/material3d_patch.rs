use super::{c4, opt_str, v2, v3};
use flopr_core::{
    AlphaMode3D, EngineWorld, EntityData, GltfSceneAsset, Material3D, MaterialField3D,
    MaterialMergeMode3D, MaterialSlotOverride3D, MeshKind,
};
use serde_json::Value;

fn parse_mode(val: &Value) -> Result<MaterialMergeMode3D, String> {
    let raw = val
        .as_str()
        .ok_or_else(|| String::from("material3d.mode must be a string (tint|override|replace|legacy)"))?;
    MaterialMergeMode3D::from_str_loose(raw)
        .ok_or_else(|| format!("Unknown material3d mode '{raw}'. Expected tint, override, replace, or legacy."))
}

fn parse_slot_target(obj: &Value) -> Result<(Option<usize>, Option<String>), String> {
    let mut slot_index = if let Some(v) = obj.get("slot_index") {
        if v.is_null() {
            None
        } else {
            Some(
                v.as_u64()
                    .ok_or_else(|| String::from("slot_index must be a non-negative integer"))?
                    as usize,
            )
        }
    } else {
        None
    };
    let mut slot_name = if let Some(v) = obj.get("slot_name") {
        if v.is_null() {
            None
        } else {
            let s = v
                .as_str()
                .ok_or_else(|| String::from("slot_name must be a string"))?
                .trim()
                .to_string();
            if s.is_empty() {
                return Err(String::from("slot_name cannot be empty"));
            }
            Some(s)
        }
    } else {
        None
    };
    if let Some(sv) = obj.get("slot") {
        if let Some(idx) = sv.as_u64() {
            if slot_index.is_some() && slot_index != Some(idx as usize) {
                return Err(String::from("Conflicting slot and slot_index"));
            }
            slot_index = Some(idx as usize);
        } else if let Some(s) = sv.as_str() {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err(String::from("slot cannot be empty"));
            }
            if slot_name.as_deref().is_some_and(|n| n != trimmed) {
                return Err(String::from("Conflicting slot and slot_name"));
            }
            slot_name = Some(trimmed.to_string());
        } else if !sv.is_null() {
            return Err(String::from("slot must be a material index or unambiguous name"));
        }
    }
    Ok((slot_index, slot_name))
}

fn validate_slot_target(
    asset: Option<&GltfSceneAsset>,
    slot_index: Option<usize>,
    slot_name: Option<&str>,
) -> Result<(), String> {
    if slot_index.is_none() && slot_name.is_none() {
        return Err(String::from("Slot override requires slot_index or slot_name"));
    }
    let Some(asset) = asset else {
        return Ok(());
    };
    if asset.materials.is_empty() {
        return Err(String::from("Target GLB contains no embedded material slots"));
    }
    let available = || {
        asset
            .materials
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if m.name.trim().is_empty() {
                    format!("{i}")
                } else {
                    format!("{i}:'{}'", m.name.trim())
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(idx) = slot_index
        && idx >= asset.materials.len()
    {
        return Err(format!(
            "GLB material slot_index {idx} out of range (available: [{}])",
            available()
        ));
    }
    if let Some(name) = slot_name {
        let matches: Vec<usize> = asset
            .materials
            .iter()
            .enumerate()
            .filter(|(_, m)| m.name.trim() == name)
            .map(|(i, _)| i)
            .collect();
        if matches.is_empty() {
            return Err(format!(
                "Unknown GLB material slot_name '{name}' (available: [{}])",
                available()
            ));
        }
        if matches.len() > 1 {
            return Err(format!(
                "Ambiguous GLB material slot_name '{name}' matches indices {:?}; specify slot_index instead",
                matches
            ));
        }
        if let Some(idx) = slot_index
            && matches[0] != idx
        {
            return Err(format!(
                "slot_index {idx} does not match slot_name '{name}' (index {})",
                matches[0]
            ));
        }
    }
    Ok(())
}

fn patch_material_fields(mat: &mut Material3D, mv: &Value) -> Result<bool, String> {
    let mut explicit_mode_set = false;
    if let Some(mode_val) = mv.get("mode").or_else(|| mv.get("merge_mode")) {
        mat.merge_mode = parse_mode(mode_val)?;
        explicit_mode_set = true;
    }

    if let Some(preset_val) = mv.get("surface_preset").or_else(|| mv.get("preset")) {
        if preset_val.is_null() {
            mat.surface_preset = None;
            mat.mark_field_set(MaterialField3D::SurfacePreset);
        } else if let Some(ps) = preset_val.as_str() {
            let trimmed = ps.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                mat.surface_preset = None;
                mat.mark_field_set(MaterialField3D::SurfacePreset);
            } else {
                flopr_core::apply_surface_preset(mat, trimmed, None, None, None)?;
            }
        } else {
            return Err(String::from("material3d.surface_preset must be a string or null"));
        }
    }
    if let Some(w) = mv.get("wetness").and_then(|v| v.as_f64()) {
        mat.wetness = (w as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::Wetness);
    }
    if let Some(seed) = mv.get("variation_seed").and_then(|v| v.as_u64()) {
        mat.variation_seed = seed as u32;
        mat.mark_field_set(MaterialField3D::VariationSeed);
    }

    if let Some(v) = mv.get("base_color") {
        let c = c4(v).ok_or_else(|| String::from("material3d.base_color must be [r,g,b] or [r,g,b,a]"))?;
        mat.base_color = c;
        mat.mark_field_set(MaterialField3D::BaseColor);
    }
    if let Some(v) = mv.get("albedo_texture") {
        mat.albedo_texture = opt_str(v);
        mat.mark_field_set(MaterialField3D::AlbedoTexture);
    }
    if let Some(m) = mv.get("metallic").and_then(|v| v.as_f64()) {
        mat.metallic = (m as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::Metallic);
    }
    if let Some(r) = mv.get("roughness").and_then(|v| v.as_f64()) {
        mat.roughness = (r as f32).clamp(0.04, 1.0);
        mat.mark_field_set(MaterialField3D::Roughness);
    }
    if let Some(v) = mv.get("metallic_roughness_texture") {
        mat.metallic_roughness_texture = opt_str(v);
        mat.mark_field_set(MaterialField3D::MetallicRoughnessTexture);
    }
    if let Some(v) = mv.get("normal_texture") {
        mat.normal_texture = opt_str(v);
        mat.mark_field_set(MaterialField3D::NormalTexture);
    }
    if let Some(v) = mv.get("normal_scale").and_then(|v| v.as_f64()) {
        mat.normal_scale = v as f32;
        mat.mark_field_set(MaterialField3D::NormalScale);
    }
    if let Some(v) = mv.get("ao_texture") {
        mat.ao_texture = opt_str(v);
        mat.mark_field_set(MaterialField3D::AoTexture);
    }
    if let Some(v) = mv.get("ao_strength").and_then(|v| v.as_f64()) {
        mat.ao_strength = (v as f32).clamp(0.0, 2.0);
        mat.mark_field_set(MaterialField3D::AoStrength);
    }
    if let Some(e) = mv.get("emissive").and_then(v3) {
        mat.emissive = e;
        mat.mark_field_set(MaterialField3D::Emissive);
    }
    if let Some(es) = mv.get("emissive_strength").and_then(|v| v.as_f64()) {
        mat.emissive_strength = (es as f32).max(0.0);
        mat.mark_field_set(MaterialField3D::EmissiveStrength);
    }
    if let Some(v) = mv.get("emissive_texture") {
        mat.emissive_texture = opt_str(v);
        mat.mark_field_set(MaterialField3D::EmissiveTexture);
    }
    if let Some(am) = mv.get("alpha_mode").and_then(|v| v.as_str()) {
        let cutoff = mv
            .get("alpha_cutoff")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5) as f32;
        mat.alpha_mode = match am.trim().to_ascii_lowercase().as_str() {
            "blend" => AlphaMode3D::Blend,
            "mask" => AlphaMode3D::Mask { cutoff },
            _ => AlphaMode3D::Opaque,
        };
        mat.mark_field_set(MaterialField3D::AlphaMode);
    } else if let Some(ac) = mv.get("alpha_cutoff").and_then(|v| v.as_f64())
        && let AlphaMode3D::Mask { ref mut cutoff } = mat.alpha_mode
    {
        *cutoff = ac as f32;
        mat.mark_field_set(MaterialField3D::AlphaMode);
    }
    if let Some(ds) = mv.get("double_sided").and_then(|v| v.as_bool()) {
        mat.double_sided = ds;
        mat.mark_field_set(MaterialField3D::DoubleSided);
    }
    if let Some(u) = mv.get("unlit").and_then(|v| v.as_bool()) {
        mat.unlit = u;
        mat.mark_field_set(MaterialField3D::Unlit);
    }
    if let Some(s) = mv.get("uv_scale").and_then(v2) {
        mat.uv_scale = s;
        mat.mark_field_set(MaterialField3D::UvScale);
    }
    if let Some(o) = mv.get("uv_offset").and_then(v2) {
        mat.uv_offset = o;
        mat.mark_field_set(MaterialField3D::UvOffset);
    }
    if let Some(ts) = mv.get("toon_steps").and_then(|v| v.as_u64()) {
        mat.toon_steps = ts.min(16) as u8;
        mat.mark_field_set(MaterialField3D::ToonSteps);
    }
    if let Some(dw) = mv.get("diffuse_wrap").and_then(|v| v.as_f64()) {
        mat.diffuse_wrap = (dw as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::DiffuseWrap);
    }
    if let Some(rs) = mv.get("rim_strength").and_then(|v| v.as_f64()) {
        mat.rim_strength = (rs as f32).clamp(0.0, 20.0);
        mat.mark_field_set(MaterialField3D::RimStrength);
    }
    if let Some(rc) = mv.get("rim_color").and_then(v3) {
        mat.rim_color = rc;
        mat.mark_field_set(MaterialField3D::RimColor);
    }
    if let Some(sc) = mv.get("shadow_color") {
        mat.shadow_color = if sc.is_null() { None } else { v3(sc) };
        mat.mark_field_set(MaterialField3D::ShadowColor);
    }
    if let Some(ow) = mv.get("outline_width").and_then(|v| v.as_f64()) {
        mat.outline_width = (ow as f32).clamp(0.0, 0.25);
        mat.mark_field_set(MaterialField3D::OutlineWidth);
    }
    if let Some(oc) = mv.get("outline_color").and_then(v3) {
        mat.outline_color = oc;
        mat.mark_field_set(MaterialField3D::OutlineColor);
    }
    if let Some(cc) = mv.get("clearcoat").and_then(|v| v.as_f64()) {
        mat.clearcoat = (cc as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::Clearcoat);
    }
    if let Some(cr) = mv.get("clearcoat_roughness").and_then(|v| v.as_f64()) {
        mat.clearcoat_roughness = (cr as f32).clamp(0.04, 1.0);
        mat.mark_field_set(MaterialField3D::ClearcoatRoughness);
    }
    if let Some(sss) = mv.get("subsurface").and_then(|v| v.as_f64()) {
        mat.subsurface = (sss as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::Subsurface);
    }
    if let Some(sc) = mv.get("subsurface_color").and_then(v3) {
        mat.subsurface_color = sc;
        mat.mark_field_set(MaterialField3D::SubsurfaceColor);
    }
    if let Some(sh) = mv.get("sheen").and_then(|v| v.as_f64()) {
        mat.sheen = (sh as f32).clamp(0.0, 1.0);
        mat.mark_field_set(MaterialField3D::Sheen);
    }
    if let Some(pa) = mv.get("pixel_art").and_then(|v| v.as_bool()) {
        mat.pixel_art = pa;
        mat.mark_field_set(MaterialField3D::PixelArt);
    }
    if let Some(pat_str) = mv.get("pattern").and_then(|v| v.as_str())
        && let Some(pat) = flopr_core::MaterialPattern3D::from_str_loose(pat_str)
    {
        mat.pattern = pat;
        mat.mark_field_set(MaterialField3D::Pattern);
    }
    if let Some(ps) = mv.get("pattern_scale").and_then(|v| v.as_f64()) {
        mat.pattern_scale = (ps as f32).clamp(0.05, 64.0);
        mat.mark_field_set(MaterialField3D::PatternScale);
    }
    if let Some(pstr) = mv.get("pattern_strength").and_then(|v| v.as_f64()) {
        mat.pattern_strength = (pstr as f32).clamp(0.0, 2.0);
        mat.mark_field_set(MaterialField3D::PatternStrength);
    }
    if let Some(ts) = mv.get("tile_size_m") {
        if ts.is_null() {
            mat.tile_size_m = None;
        } else if let Some(pair) = v2(ts) {
            mat.tile_size_m = Some([pair[0].clamp(0.05, 500.0), pair[1].clamp(0.05, 500.0)]);
        } else if let Some(s) = ts.as_f64() {
            let v = (s as f32).clamp(0.05, 500.0);
            mat.tile_size_m = Some([v, v]);
        } else {
            return Err(String::from("material3d.tile_size_m must be [w, h], positive number, or null"));
        }
        mat.mark_field_set(MaterialField3D::TileSizeM);
    }
    if let Some(tp) = mv.get("triplanar").and_then(|v| v.as_bool()) {
        mat.triplanar = tp;
        mat.mark_field_set(MaterialField3D::Triplanar);
    }
    if let Some(sh) = mv.get("shader") {
        mat.shader = opt_str(sh);
        mat.mark_field_set(MaterialField3D::Shader);
    }
    if let Some(sp) = mv.get("shader_params") {
        let arr = c4(sp).ok_or_else(|| {
            String::from("material3d.shader_params must be [x, y, z] or [x, y, z, w]")
        })?;
        mat.shader_params = arr;
        mat.mark_field_set(MaterialField3D::ShaderParams);
    }
    Ok(explicit_mode_set)
}

fn upsert_slot_override(
    asset: Option<&GltfSceneAsset>,
    slot_overrides: &mut Vec<MaterialSlotOverride3D>,
    slot_index: Option<usize>,
    slot_name: Option<String>,
    item: &Value,
) -> Result<(), String> {
    validate_slot_target(asset, slot_index, slot_name.as_deref())?;
    let index_for = |index: Option<usize>, name: Option<&str>| {
        index.or_else(|| {
            let name = name?.trim();
            let mut matches = asset?.materials.iter().enumerate()
                .filter(|(_, mat)| mat.name.trim() == name);
            let (idx, _) = matches.next()?;
            matches.next().is_none().then_some(idx)
        })
    };
    let target = index_for(slot_index, slot_name.as_deref());
    let same_slot = |slot: &MaterialSlotOverride3D| {
        if let Some(idx) = target {
            index_for(slot.slot_index, slot.slot_name.as_deref()) == Some(idx)
        } else {
            slot.slot_index == slot_index && slot.slot_name == slot_name
        }
    };
    if item.get("reset").and_then(Value::as_bool).unwrap_or(false) {
        slot_overrides.retain(|slot| !same_slot(slot));
        return Ok(());
    }
    let mat_obj = item.get("material").unwrap_or(item);
    if !mat_obj.is_object() {
        return Err(String::from("slot_override must be an object"));
    }
    let pos = slot_overrides.iter().position(same_slot);
    let mut entry = pos
        .map(|idx| slot_overrides[idx].clone())
        .unwrap_or_else(|| MaterialSlotOverride3D {
            slot_index,
            slot_name: slot_name.clone(),
            mode: MaterialMergeMode3D::Override,
            material: Material3D {
                merge_mode: MaterialMergeMode3D::Override,
                ..Default::default()
            },
        });
    if let Some(mv) = item.get("mode").or_else(|| mat_obj.get("mode")) {
        entry.mode = parse_mode(mv)?;
    }
    patch_material_fields(&mut entry.material, mat_obj)?;
    entry.material.merge_mode = entry.mode;
    if let Some(idx) = pos {
        slot_overrides[idx] = entry;
    } else {
        slot_overrides.push(entry);
    }
    Ok(())
}

pub(crate) fn apply_material3d_patch(
    world: &EngineWorld,
    data: &mut EntityData,
    mv: &Value,
) -> Result<Vec<String>, String> {
    if mv.is_null() {
        data.material3d = None;
        return Ok(Vec::new());
    }
    if !mv.is_object() {
        return Err(String::from("material3d must be an object or null"));
    }
    let asset = data
        .mesh
        .as_ref()
        .filter(|m| m.kind == MeshKind::Asset)
        .and_then(|m| m.asset_path.as_deref())
        .and_then(|p| crate::character_quality::load_asset(world, p).ok());

    let mut mat = data.material3d.clone().unwrap_or_default();
    let has_top_slot =
        mv.get("slot").is_some() || mv.get("slot_index").is_some() || mv.get("slot_name").is_some();

    if let Some(so_val) = mv.get("slot_overrides") {
        if so_val.is_null() {
            mat.slot_overrides.clear();
        } else {
            let arr = so_val
                .as_array()
                .ok_or_else(|| String::from("material3d.slot_overrides must be an array or null"))?;
            for item in arr {
                let (si, sn) = parse_slot_target(item)?;
                upsert_slot_override(asset.as_ref(), &mut mat.slot_overrides, si, sn, item)?;
            }
        }
    }

    let mut explicit_mode = false;
    if has_top_slot {
        let (si, sn) = parse_slot_target(mv)?;
        upsert_slot_override(asset.as_ref(), &mut mat.slot_overrides, si, sn, mv)?;
    } else {
        explicit_mode = patch_material_fields(&mut mat, mv)?;
    }

    let mut warnings = Vec::new();
    if !has_top_slot
        && !explicit_mode
        && mat.merge_mode == MaterialMergeMode3D::Legacy
        && mat.is_legacy_implicit_full_replace()
        && let Some(ref glb) = asset
    {
        let mat_count = glb.materials.len();
        let has_textures = glb.materials.iter().any(|m| {
            m.albedo_tex_index.is_some()
                || m.normal_tex_index.is_some()
                || m.mr_tex_index.is_some()
                || m.ao_tex_index.is_some()
                || m.emissive_tex_index.is_some()
        });
        if mat_count > 1 || has_textures {
            warnings.push(format!(
                "Entity '{}' uses legacy Material3D merge mode on a GLB with {} material slot(s); setting non-white base_color or albedo_texture replaces ALL embedded submaterials and textures. Pass material3d.mode: 'tint', 'override', or 'replace' explicitly.",
                data.name, mat_count
            ));
        }
    }

    data.material3d = Some(mat);
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use flopr_core::{MaterialField3D, MaterialMergeMode3D};
    use serde_json::json;
    use std::fs;

    fn write_two_mat_glb(path: &std::path::Path) {
        let pos: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mut bin = Vec::new();
        for f in pos {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        for idx in [0u16, 1, 2] {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let json_str = format!(
            concat!(
                "{{\"asset\":{{\"version\":\"2.0\"}},",
                "\"buffers\":[{{\"byteLength\":{}}}],",
                "\"bufferViews\":[",
                "{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":36}},",
                "{{\"buffer\":0,\"byteOffset\":36,\"byteLength\":6}}",
                "],",
                "\"accessors\":[",
                "{{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[1,1,0]}},",
                "{{\"bufferView\":1,\"componentType\":5123,\"count\":3,\"type\":\"SCALAR\"}}",
                "],",
                "\"materials\":[",
                "{{\"name\":\"Ink\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.1,0.1,0.3,1],\"roughnessFactor\":0.7}}}},",
                "{{\"name\":\"Gold\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.9,0.7,0.2,1],\"metallicFactor\":0.8,\"roughnessFactor\":0.25}}}},",
                "{{\"name\":\"Dup\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.5,0.5,0.5,1]}}}},",
                "{{\"name\":\"Dup\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.2,0.2,0.2,1]}}}}",
                "],",
                "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}},\"indices\":1,\"material\":0,\"mode\":4}}]}}],",
                "\"nodes\":[{{\"mesh\":0}}],",
                "\"scenes\":[{{\"nodes\":[0]}}],\"scene\":0}}"
            ),
            bin.len()
        );
        let mut jb = json_str.into_bytes();
        while !jb.len().is_multiple_of(4) {
            jb.push(b' ');
        }
        let total = 12 + 8 + jb.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&jb);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        fs::write(path, glb).unwrap();
    }

    #[test]
    fn material3d_preset_matches_inspector_and_glb_slot() {
        use flopr_core::{Material3D, apply_surface_preset};
        let dir = std::env::temp_dir().join(format!("flopr_preset_{}", std::process::id()));
        let mut rt = EngineRuntime::new_headless();
        assert!(rt.execute_tool("create_project", &json!({
            "path":dir, "name":"Presets", "view_mode":"3d"
        }), None).ok);
        fs::create_dir_all(dir.join("assets/models")).unwrap();
        write_two_mat_glb(&dir.join("assets/models/multi.glb"));
        for (i, mesh) in [
            json!({"kind":"cube"}),
            json!({"kind":"asset","asset_path":"assets/models/multi.glb"}),
        ].into_iter().enumerate() {
            let created = rt.execute_tool("spawn_entity", &json!({
                "name":format!("Sample{i}"),"mesh":mesh
            }), None);
            let id = created.result["id"].as_u64().unwrap();
            let mut editor = Material3D {
                merge_mode: MaterialMergeMode3D::Override, ..Default::default()
            };
            for preset in ["ceramic_tile_dry", "concrete"] {
                let spec = apply_surface_preset(&mut editor, preset, None, None, None).unwrap();
                let mut patch = json!({"mode":"override", "surface_preset":preset});
                if i == 1 { patch["slot_index"] = json!(0); }
                let res = rt.execute_tool("update_entity", &json!({
                    "id":id, "material3d":patch
                }), None);
                assert!(res.ok, "{:?}", res.error);
                let mat = rt.world.get_entity_data(id).unwrap().material3d.unwrap();
                let actual = if i == 0 { &mat } else { &mat.slot_overrides[0].material };
                assert_eq!(actual, &editor);
                assert_eq!(actual.tile_size_m, Some(spec.default_tile_size_m));
                assert_eq!(actual.base_color, spec.base_color);
                assert_eq!(actual.roughness, spec.roughness);
                assert_eq!(actual.metallic, spec.metallic);
                assert_eq!(actual.wetness, spec.default_wetness);
                assert!(actual.is_field_set(MaterialField3D::TileSizeM));
            }
            let mut explicit = json!({"surface_preset":"ceramic_tile_dry",
                "base_color":[1,1,1,1],"metallic":0,"roughness":0,"wetness":0,
                "variation_seed":0,"normal_texture":null,"tile_size_m":null});
            if i == 1 { explicit["slot_index"] = json!(0); }
            assert!(rt.execute_tool("update_entity", &json!({
                "id":id, "material3d":explicit
            }), None).ok);
            let mat = rt.world.get_entity_data(id).unwrap().material3d.unwrap();
            let m = if i == 0 { &mat } else { &mat.slot_overrides[0].material };
            assert_eq!(m.base_color, [1.0; 4]);
            assert_eq!((m.metallic, m.roughness, m.wetness, m.variation_seed), (0.,0.04,0.,0));
            assert!(m.tile_size_m.is_none() && m.normal_texture.is_none());
            assert!(m.is_field_set(MaterialField3D::NormalTexture));
            assert!(m.is_field_set(MaterialField3D::VariationSeed));
            assert!(rt.execute_tool("save_scene", &json!({}), None).ok);
            let mut reopened = EngineRuntime::new_headless();
            assert!(reopened.execute_tool("open_project", &json!({"path":dir}), None).ok);
            assert_eq!(reopened.world.get_entity_data(id).unwrap().material3d, Some(mat));
            if i == 1 {
                assert!(rt.execute_tool("update_entity", &json!({
                    "id":id,"material3d":{"slot_index":0,"reset":true}
                }), None).ok);
                assert!(rt.world.get_entity_data(id).unwrap().material3d.unwrap().slot_overrides.is_empty());
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn mcp_material3d_modes_slots_warnings_and_roundtrip() {
        let dir = std::env::temp_dir().join(format!("flopr_mcp_mat_modes_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "MatModes", "view_mode": "3d" }),
                None,
            )
            .ok
        );
        fs::create_dir_all(dir.join("assets/models")).unwrap();
        write_two_mat_glb(&dir.join("assets/models/multi.glb"));
        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Prop", "mesh": { "kind": "asset", "asset_path": "assets/models/multi.glb" } }),
            None,
        );
        assert!(sp.ok, "{:?}", sp.error);
        let id = sp.result["id"].as_u64().unwrap();

        let legacy_warn = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "base_color": [0.99, 1.0, 1.0, 1.0] } }),
            None,
        );
        assert!(legacy_warn.ok);
        assert!(
            legacy_warn.result["warnings"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );

        let tint_res = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "mode": "tint", "base_color": [0.99, 1.0, 1.0, 1.0] } }),
            None,
        );
        assert!(tint_res.ok, "{:?}", tint_res.error);
        assert!(tint_res.result.get("warnings").is_none());
        let mat = rt.world.get_entity_data(id).unwrap().material3d.unwrap();
        assert_eq!(mat.merge_mode, MaterialMergeMode3D::Tint);

        let ov_res = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "mode": "override", "metallic": 0.0, "normal_texture": null } }),
            None,
        );
        assert!(ov_res.ok);
        let ov_res2 = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "roughness": 0.5 } }),
            None,
        );
        assert!(ov_res2.ok);
        let mat2 = rt.world.get_entity_data(id).unwrap().material3d.unwrap();
        assert_eq!(mat2.merge_mode, MaterialMergeMode3D::Override);
        assert!(mat2.is_field_set(MaterialField3D::Metallic));
        assert!(mat2.is_field_set(MaterialField3D::Roughness));
        assert!(mat2.is_field_set(MaterialField3D::NormalTexture));

        let slot_ok = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "slot_name": "Gold", "mode": "override", "roughness": 0.12 } }),
            None,
        );
        assert!(slot_ok.ok, "{:?}", slot_ok.error);

        let by_index = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "slot_index": 1, "metallic": 0.0 } }),
            None,
        );
        assert!(by_index.ok);
        let slots = rt.world.get_entity_data(id).unwrap().material3d.unwrap().slot_overrides;
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].material.roughness, 0.12);
        assert!(slots[0].material.is_field_set(MaterialField3D::Metallic));

        let slot_amb = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "slot_name": "Dup", "mode": "tint", "base_color": [0.8, 0.8, 1.0, 1.0] } }),
            None,
        );
        assert!(!slot_amb.ok);
        assert!(slot_amb.error.as_deref().unwrap_or("").contains("Ambiguous"));

        let slot_bad_idx = rt.execute_tool(
            "update_entity",
            &json!({ "id": id, "material3d": { "slot_index": 9, "mode": "replace" } }),
            None,
        );
        assert!(!slot_bad_idx.ok);

        assert!(rt.execute_tool("save_scene", &json!({}), None).ok);
        let mut rt2 = EngineRuntime::new_headless();
        assert!(
            rt2.execute_tool("open_project", &json!({ "path": dir.display().to_string() }), None)
                .ok
        );
        let loaded = rt2.world.get_entity_data(id).unwrap().material3d.unwrap();
        assert_eq!(loaded, rt.world.get_entity_data(id).unwrap().material3d.unwrap());

        assert!(
            rt2.execute_tool("update_entity", &json!({ "id": id, "material3d": null }), None)
                .ok
        );
        assert!(rt2.world.get_entity_data(id).unwrap().material3d.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_inspect_materials_tile_size_missing_files_and_audit_slop() {
        let dir = std::env::temp_dir().join(format!("flopr_s2_mcp_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "S2Inspect" }),
                None
            )
            .ok
        );
        assert!(rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None).ok);
        fs::create_dir_all(dir.join("assets/models")).unwrap();
        let marker = dir.join("should_not_execute_rhai.txt");
        fs::write(
            dir.join("assets/models/dummy.model3d.rhai"),
            format!("// invalid or side-effecting script\nthrow \"must not execute\";"),
        )
        .unwrap();

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "BrickWall",
                "mesh": { "kind": "cube" },
                "scale": [8.0, 3.0, 0.5],
                "material3d": {
                    "base_color": [0.5, 0.5, 0.5, 1.0],
                    "roughness": 0.85,
                    "pattern": "fabric",
                    "tile_size_m": [2.0, 1.5],
                    "triplanar": true,
                    "normal_texture": "assets/tex/does_not_exist.png"
                }
            }),
            None,
        );
        assert!(sp.ok, "{:?}", sp.error);
        let id = sp.result["id"].as_u64().unwrap();

        let insp = rt.execute_tool("inspect_materials", &json!({ "entity_id": id }), None);
        assert!(insp.ok, "{:?}", insp.error);
        assert_eq!(insp.result["total_materials"].as_u64(), Some(1));
        let m = &insp.result["materials"][0];
        assert_eq!(m["pattern"].as_str(), Some("fabric"));
        assert_eq!(m["triplanar"].as_bool(), Some(true));
        assert!((m["base_color_linear"][0].as_f64().unwrap() - 0.214).abs() < 0.01);
        assert_eq!(m["missing_files"].as_array().unwrap().len(), 1);
        assert!(
            m["substitutions"][0]
                .as_str()
                .unwrap()
                .contains("does_not_exist.png")
        );
        assert!(!marker.exists());

        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok, "{:?}", audit.error);
        assert!(audit.result["metrics"]["scene_materials_checked"].as_u64().unwrap() >= 1);
        assert!(audit.result["metrics"]["total_materials"].as_u64().unwrap() >= 1);
        let warns = audit.result["warnings"].as_array().unwrap();
        assert!(
            warns
                .iter()
                .any(|w| w.as_str().unwrap_or("").contains("does_not_exist.png")),
            "expected missing texture warning in audit_slop, got {warns:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
