use flopr_core::{
    EngineWorld, generate_surface_preset_maps, search_surface_presets,
};
use flopr_mesh::env_kit::{EnvKitSpec, build_env_kit_glb, env_kit_catalog};
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn tool_definition_list_surface_presets() -> Value {
    json!({
        "name": "list_surface_presets",
        "description": "Search and list calibrated architectural & prop PBR surface presets (dry/wet ceramic tile, grout, concrete, plaster, painted_steel, rusted_metal, brushed_metal, wood_oak, wood_damp, brick_aged, fabric_linen, asphalt, terrazzo). Optionally generates deterministic preview swatches or PBR texture maps into the project without external assets.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Optional search keyword matching name, category, or tags" },
                "category": { "type": "string", "description": "Optional category filter: ceramic|masonry|metal|wood|fabric|ground" },
                "wetness": { "type": "number", "description": "Optional preview/bake wetness (0..1)" },
                "variation_seed": { "type": "integer", "description": "Optional seed (default 0) for local variation preview" },
                "preview_dir": { "type": "string", "description": "Optional directory path to save swatch PNG previews" },
                "bake_preset": { "type": "string", "description": "Optional single preset ID to bake into _albedo.png, _normal.png, _mr.png, _ao.png under bake_dir (default assets/materials/<id>)" },
                "bake_dir": { "type": "string", "description": "Optional project-relative or absolute directory for baked PNGs" }
            }
        }
    })
}

pub(crate) fn tool_definition_list_env_kit() -> Value {
    json!({
        "name": "list_env_kit",
        "description": "List modular architectural 3D environment kit pieces (wall_corner, window_frame, pipe_bracket, floor_drain, wall_lamp, sign_plate, metal_grate) with real dimensions in meters, pivot conventions, recommended surface preset, and snap sockets.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "category": { "type": "string", "description": "Optional category filter: structure|openings|mep|floor|lighting|props" }
            }
        }
    })
}

pub(crate) fn tool_definition_spawn_env_kit_piece() -> Value {
    json!({
        "name": "spawn_env_kit_piece",
        "description": "Export a modular architectural kit piece to a multi-material .glb (under assets/models/kit/<piece>.glb by default) and spawn it as an EntityData 3D asset in the active scene with optional position, rotation_deg, scale, snap_to_surface, auto_collider3d, and surface_preset.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "piece": { "type": "string", "description": "Kit ID: wall_corner|window_frame|pipe_bracket|floor_drain|wall_lamp|sign_plate|metal_grate" },
                "path": { "type": "string", "description": "Optional project-relative output .glb path (defaults to assets/models/kit/<piece>.glb)" },
                "name": { "type": "string", "description": "Optional entity name" },
                "position": { "type": "array", "items": { "type": "number" } },
                "rotation_deg": { "type": "array", "items": { "type": "number" } },
                "scale": { "type": "array", "items": { "type": "number" } },
                "parent": { "type": ["integer", "string", "null"] },
                "snap_to_surface": { "type": "boolean" },
                "auto_collider3d": { "type": ["boolean", "string"] },
                "surface_preset": { "type": "string", "description": "Optional surface preset override applied in override mode with metric tile_size_m" },
                "wetness": { "type": "number" },
                "variation_seed": { "type": "integer" }
            },
            "required": ["piece"]
        }
    })
}

fn write_rgba_png(path: &Path, rgba: &[u8], size: u32) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let img = RgbaImage::from_raw(size, size, rgba.to_vec())
        .ok_or_else(|| String::from("Invalid RGBA buffer size for PNG"))?;
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(img.as_raw(), size, size, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    fs::write(path, out).map_err(|e| e.to_string())
}

pub(crate) fn ensure_env_kit_glb(
    root: Option<&Path>,
    piece: &str,
    rel_override: Option<&str>,
) -> Result<(String, EnvKitSpec), String> {
    let (bytes, meta) = build_env_kit_glb(piece)?;
    let rel = rel_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(meta.default_asset_rel)
        .replace('\\', "/");
    let root_dir = root.ok_or_else(|| String::from("No project loaded"))?;
    let abs = root_dir.join(&rel);
    if !abs.is_file() {
        if let Some(p) = abs.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::write(&abs, &bytes).map_err(|e| e.to_string())?;
    }
    Ok((rel, meta))
}

pub(crate) fn execute_list_surface_presets(
    world: &EngineWorld,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let query = args.get("query").and_then(|v| v.as_str());
    let category = args.get("category").and_then(|v| v.as_str());
    let matches = search_surface_presets(query, category);
    let preview_dir = args
        .get("preview_dir")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let preview_wetness = args.get("wetness").and_then(|v| v.as_f64()).map(|w| w as f32);
    let seed = args
        .get("variation_seed")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;

    let mut preview_files = Vec::new();
    if let Some(raw_dir) = preview_dir {
        let dir_path = {
            let p = PathBuf::from(raw_dir);
            if p.is_absolute() {
                p
            } else if let Some(root) = &world.project_root {
                root.join(p)
            } else {
                p
            }
        };
        for spec in &matches {
            let w = preview_wetness.unwrap_or(spec.default_wetness);
            if let Some(maps) = generate_surface_preset_maps(spec.id, w, seed, 128) {
                let fp = dir_path.join(format!("{}.png", spec.id));
                let mut tinted = maps.albedo_rgba.clone();
                for px in tinted.chunks_exact_mut(4) {
                    px[0] = ((px[0] as f32 * spec.base_color[0]).clamp(0.0, 255.0)) as u8;
                    px[1] = ((px[1] as f32 * spec.base_color[1]).clamp(0.0, 255.0)) as u8;
                    px[2] = ((px[2] as f32 * spec.base_color[2]).clamp(0.0, 255.0)) as u8;
                }
                write_rgba_png(&fp, &tinted, maps.size)?;
                preview_files.push(fp.display().to_string());
            }
        }
    }

    let mut baked_maps: Option<Value> = None;
    if let Some(bake_id) = args
        .get("bake_preset")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let spec = flopr_core::find_surface_preset(bake_id)
            .ok_or_else(|| format!("Unknown bake_preset '{bake_id}'"))?;
        let w = preview_wetness.unwrap_or(spec.default_wetness);
        let maps = generate_surface_preset_maps(spec.id, w, seed, 256)
            .ok_or_else(|| String::from("Failed generating preset maps"))?;
        let raw_dir = args
            .get("bake_dir")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let base_rel = raw_dir
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("assets/materials/{}", spec.id));
        let abs_dir = {
            let p = PathBuf::from(&base_rel);
            if p.is_absolute() {
                p
            } else if let Some(root) = &world.project_root {
                root.join(p)
            } else {
                p
            }
        };
        let alb = abs_dir.join("albedo.png");
        let nrm = abs_dir.join("normal.png");
        let mr = abs_dir.join("mr.png");
        let ao = abs_dir.join("ao.png");
        write_rgba_png(&alb, &maps.albedo_rgba, maps.size)?;
        write_rgba_png(&nrm, &maps.normal_rgba, maps.size)?;
        write_rgba_png(&mr, &maps.mr_rgba, maps.size)?;
        write_rgba_png(&ao, &maps.ao_rgba, maps.size)?;
        baked_maps = Some(json!({
            "preset": spec.id,
            "resolution": maps.size,
            "albedo": format!("{base_rel}/albedo.png"),
            "normal": format!("{base_rel}/normal.png"),
            "mr": format!("{base_rel}/mr.png"),
            "ao": format!("{base_rel}/ao.png"),
        }));
    }

    Ok((
        json!({
            "count": matches.len(),
            "presets": matches,
            "preview_files": preview_files,
            "baked_maps": baked_maps,
        }),
        None,
    ))
}

pub(crate) fn execute_list_env_kit(args: &Value) -> Result<(Value, Option<String>), String> {
    let cat = args
        .get("category")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let items: Vec<EnvKitSpec> = env_kit_catalog()
        .into_iter()
        .filter(|s| cat.is_none_or(|c| s.category.eq_ignore_ascii_case(c)))
        .collect();
    Ok((json!({ "count": items.len(), "pieces": items }), None))
}

pub(crate) fn execute_spawn_env_kit_piece(
    world: &mut EngineWorld,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let piece = args
        .get("piece")
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Missing string argument 'piece'"))?;
    let rel_override = args.get("path").and_then(|v| v.as_str());
    let (asset_rel, meta) = ensure_env_kit_glb(world.project_root.as_deref(), piece, rel_override)?;

    let mut patch = args.as_object().cloned().unwrap_or_default();
    patch.insert(
        String::from("name"),
        Value::String(
            args.get("name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| String::from(meta.id)),
        ),
    );
    patch.insert(
        String::from("mesh"),
        json!({ "kind": "asset", "asset_path": asset_rel }),
    );
    if let Some(sp) = args.get("surface_preset").and_then(|v| v.as_str()) {
        let mut mat = serde_json::Map::new();
        mat.insert(String::from("mode"), json!("override"));
        mat.insert(String::from("preset"), json!(sp));
        if let Some(w) = args.get("wetness") {
            mat.insert(String::from("wetness"), w.clone());
        }
        if let Some(vs) = args.get("variation_seed") {
            mat.insert(String::from("variation_seed"), vs.clone());
        }
        patch.insert(String::from("material3d"), Value::Object(mat));
    }

    let (id, warnings) =
        crate::spawn_entity_from_value_with_warnings(world, &Value::Object(patch), meta.id)?;
    let created = world.get_entity_data(id);
    let mut res = json!({
        "id": id,
        "piece": meta.id,
        "asset_path": asset_rel,
        "dimensions_m": meta.dimensions_m,
        "pivot": meta.pivot,
        "snap_points": meta.snap_points,
        "entity": created,
    });
    if !warnings.is_empty() {
        res["warnings"] = json!(warnings);
    }
    Ok((res, None))
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use flopr_core::AssetPack;
    use serde_json::json;
    use std::fs;

    #[test]
    fn stage3_presets_env_kit_and_fpk_standalone_packing() {
        let dir = std::env::temp_dir().join(format!("flopr_s3_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "S3Bath" }),
                None
            )
            .ok
        );
        assert!(rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None).ok);

        let ls = rt.execute_tool(
            "list_surface_presets",
            &json!({ "query": "ceramic", "preview_dir": "assets/previews", "bake_preset": "ceramic_tile_wet" }),
            None,
        );
        assert!(ls.ok, "{:?}", ls.error);
        assert_eq!(ls.result["count"].as_u64(), Some(2));
        assert!(dir.join("assets/previews/ceramic_tile_wet.png").is_file());
        assert!(dir.join("assets/materials/ceramic_tile_wet/albedo.png").is_file());

        let floor = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "BathFloor",
                "mesh": { "kind": "plane" },
                "scale": [6.0, 1.0, 6.0],
                "material3d": { "preset": "ceramic_tile_wet", "wetness": 0.85, "variation_seed": 7 }
            }),
            None,
        );
        assert!(floor.ok, "{:?}", floor.error);
        let fid = floor.result["id"].as_u64().unwrap();

        let insp = rt.execute_tool("inspect_materials", &json!({ "entity_id": fid }), None);
        assert!(insp.ok);
        assert_eq!(insp.result["materials"][0]["surface_preset"].as_str(), Some("ceramic_tile_wet"));
        assert!((insp.result["materials"][0]["wetness"].as_f64().unwrap() - 0.85).abs() < 1e-4);
        assert_eq!(insp.result["materials"][0]["variation_seed"].as_u64(), Some(7));

        let kit_list = rt.execute_tool("list_env_kit", &json!({}), None);
        assert_eq!(kit_list.result["count"].as_u64(), Some(7));

        let sp_kit = rt.execute_tool(
            "spawn_env_kit_piece",
            &json!({ "piece": "wall_lamp", "position": [0.0, 2.2, -2.5], "surface_preset": "painted_steel" }),
            None,
        );
        assert!(sp_kit.ok, "{:?}", sp_kit.error);
        assert!(dir.join("assets/models/kit/wall_lamp.glb").is_file());

        assert!(rt.execute_tool("save_scene", &json!({}), None).ok);
        let export_dir = dir.join("export_pkg");
        let ex = rt.execute_tool(
            "export_game",
            &json!({ "output_dir": export_dir.display().to_string(), "pack_assets": true }),
            None,
        );
        assert!(ex.ok, "{:?}", ex.error);
        let pack_path = export_dir.join("game.fpk");
        assert!(pack_path.is_file());
        let pack = AssetPack::from_file(&pack_path).unwrap();
        assert!(pack.contains("assets/models/kit/wall_lamp.glb"));
        assert!(pack.contains("scenes/main.ron"));
        let _ = fs::remove_dir_all(&dir);
    }
}
