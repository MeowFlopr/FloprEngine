use crate::parse_helpers::{
    asset_exists_in_world, collect_initial_collider_overlaps, parse_color, parse_u32_pair,
    parse_vec2, parse_vec3, parse_view_mode, require_str, resolve_target_id,
    validate_entity_assets,
};
use crate::{
    EngineRuntime, android_export, anti_slop, apply_scene_settings_patch, design_pipeline,
    native_export, plugin_tools, project_checks, validate3d, wasm_export,
};
use flopr_core::{
    AssetPack, EntityData, EntityMeta, PrefabData, ProjectConfig, SceneData, UiElement, UiKind,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

pub(crate) fn dispatch(
    rt: &mut EngineRuntime,
    tool: &str,
    args: &Value,
) -> Option<Result<(Value, Option<String>), String>> {
    let mut run = || -> Result<(Value, Option<String>), String> {
        match tool {
            "get_project_info" => {
                let info = json!({
                    "project_root": rt.world.project_root.as_ref().map(|p| p.display().to_string()),
                    "project_name": rt.world.project_config.as_ref().map(|c| c.name.clone()),
                    "scene_name": rt.world.scene_name,
                    "active_scene_path": rt.world.active_scene_path.as_ref().map(|p| p.display().to_string()),
                    "view_mode": format!("{:?}", rt.world.view_mode),
                    "gravity": rt.world.gravity,
                    "tick": rt.world.tick,
                    "elapsed": rt.world.elapsed,
                    "playing": rt.world.playing,
                    "entity_count": rt.world.id_to_entity.len(),
                });
                Ok((info, None))
            }
            "open_project" => {
                let path = require_str(args, "path")?;
                rt.open_project(path)?;
                Ok((json!({ "opened": path }), None))
            }
            "create_project" => {
                let path = PathBuf::from(require_str(args, "path")?);
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NewFloprGame");
                let view_mode = parse_view_mode(args.get("view_mode").and_then(|v| v.as_str()));
                fs::create_dir_all(path.join("scenes")).map_err(|e| e.to_string())?;
                fs::create_dir_all(path.join("scripts")).map_err(|e| e.to_string())?;
                fs::create_dir_all(path.join("prefabs")).map_err(|e| e.to_string())?;
                fs::create_dir_all(path.join("assets/textures")).map_err(|e| e.to_string())?;
                fs::create_dir_all(path.join("assets/audio")).map_err(|e| e.to_string())?;
                let config = ProjectConfig {
                    name: name.to_string(),
                    default_view: view_mode,
                    ui_reference_size: [1280.0, 720.0],
                    ..Default::default()
                };
                let cfg_text = ron::ser::to_string_pretty(&config, Default::default())
                    .map_err(|e| e.to_string())?;
                fs::write(path.join("project.ron"), cfg_text).map_err(|e| e.to_string())?;
                let scene = SceneData {
                    name: String::from("Main"),
                    view_mode,
                    ..Default::default()
                };
                let scene_text = ron::ser::to_string_pretty(&scene, Default::default())
                    .map_err(|e| e.to_string())?;
                fs::write(path.join("scenes/main.ron"), scene_text).map_err(|e| e.to_string())?;
                rt.open_project(&path)?;
                Ok((json!({ "created": path.display().to_string() }), None))
            }
            "list_files" | "list_assets" => Ok((project_checks::inventory(&rt.world)?, None)),
            "load_scene" => {
                let rel = require_str(args, "path")?;
                let full = rt.resolve_project_path(rel)?;
                rt.world.load_scene_file(full).map_err(|e| e.to_string())?;
                rt.scripts.reset_runtime();
                rt.scripts.reload_if_changed(&mut rt.world);
                Ok((
                    json!({ "loaded": rel, "entities": rt.world.id_to_entity.len() }),
                    None,
                ))
            }
            "save_scene" => {
                let target = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(|p| rt.resolve_project_path(p))
                    .transpose()?;
                let saved = rt
                    .world
                    .save_scene_file(target.as_deref())
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "saved": saved.display().to_string() }), None))
            }
            "save_prefab" => {
                let id = resolve_target_id(&rt.world, args)?;
                let rel = require_str(args, "path")?;
                let saved = rt.world.save_prefab(id, rel).map_err(|e| e.to_string())?;
                Ok((json!({ "saved": saved.display().to_string(), "path": rel }), None))
            }
            "spawn_prefab" => {
                let rel = require_str(args, "path")?;
                let pos = args.get("position").and_then(parse_vec3);
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let id = rt
                    .world
                    .spawn_prefab(rel, pos, name)
                    .map_err(|e| e.to_string())?;
                let created = rt.world.get_entity_data(id);
                Ok((json!({ "id": id, "entity": created }), None))
            }
            "set_view_mode" => {
                let mode = parse_view_mode(Some(require_str(args, "mode")?));
                rt.world.view_mode = mode;
                Ok((json!({ "view_mode": format!("{:?}", mode) }), None))
            }
            "set_scene_settings" => {
                apply_scene_settings_patch(&mut rt.world, args);
                Ok((
                    json!({
                        "light2d_ambient": rt.world.light2d_ambient,
                        "post_process": rt.world.post_process,
                        "ambient_color": rt.world.ambient_color,
                        "light_dir": rt.world.light_dir,
                        "env3d": rt.world.env3d
                    }),
                    None,
                ))
            }
            "set_project_settings" => {
                if rt.world.project_config.is_none() {
                    return Err(String::from("No project loaded"));
                }
                if let Some(cfg) = rt.world.project_config.as_mut() {
                    if let Some(n) = args.get("name").and_then(|v| v.as_str()) {
                        cfg.name = n.to_string();
                    }
                    if let Some(s) = args.get("start_scene").and_then(|v| v.as_str()) {
                        cfg.start_scene = s.to_string();
                    }
                    if let Some(df) = args.get("default_font") {
                        cfg.default_font = if df.is_null() {
                            None
                        } else {
                            df.as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string)
                        };
                    }
                    if let Some(ip) = args.get("icon_path") {
                        cfg.icon_path = if ip.is_null() {
                            None
                        } else {
                            ip.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToString::to_string)
                        };
                    }
                    if let Some(ws) = args.get("window_size").and_then(parse_u32_pair) {
                        cfg.window_size = [ws[0].max(64), ws[1].max(64)];
                    }
                    if let Some(fs) = args.get("fullscreen").and_then(|v| v.as_bool()) {
                        cfg.fullscreen = fs;
                        rt.world.fullscreen = fs;
                    }
                    if let Some(vs) = args.get("vsync").and_then(|v| v.as_bool()) {
                        cfg.vsync = vs;
                        rt.world.vsync = vs;
                    }
                    if let Some(urs) = args.get("ui_reference_size").and_then(parse_vec2) {
                        cfg.ui_reference_size = [urs[0].max(0.0), urs[1].max(0.0)];
                    }
                    if let Some(g) = args.get("gravity").and_then(parse_vec2) {
                        cfg.gravity = g;
                        rt.world.gravity = g;
                    }
                    if let Some(g3) = args.get("gravity_3d").and_then(parse_vec3) {
                        cfg.gravity_3d = g3;
                        rt.world.gravity_3d = g3;
                    }
                    if let Some(im) = args.get("input_map").and_then(|v| v.as_object()) {
                        for (action, keys_val) in im {
                            if keys_val.is_null() {
                                cfg.input_map.remove(action);
                                rt.world.input_map.remove(action);
                            } else if let Some(arr) = keys_val.as_array() {
                                let keys: Vec<String> = arr
                                    .iter()
                                    .filter_map(|k| k.as_str().map(ToString::to_string))
                                    .collect();
                                cfg.input_map.insert(action.clone(), keys.clone());
                                rt.world.input_map.insert(action.clone(), keys);
                            }
                        }
                    }
                    if let Some(st) = args.get("startup").and_then(|v| v.as_object()) {
                        if let Some(v) = st.get("enabled").and_then(|v| v.as_bool()) {
                            cfg.startup.enabled = v;
                        }
                        if let Some(mode) = st.get("logo_mode").and_then(|v| v.as_str()) {
                            cfg.startup.logo_mode = match mode.trim().to_ascii_lowercase().as_str() {
                                "custom_image" | "custom" => flopr_core::StartupLogoMode::CustomImage,
                                "none" => flopr_core::StartupLogoMode::None,
                                _ => flopr_core::StartupLogoMode::EngineLogo,
                            };
                        }
                        if let Some(v) = st.get("custom_logo_path") {
                            cfg.startup.custom_logo_path = if v.is_null() {
                                None
                            } else {
                                v.as_str()
                                    .filter(|s| !s.trim().is_empty())
                                    .map(ToString::to_string)
                            };
                        }
                        if let Some(c) = st.get("background_color").and_then(parse_color) {
                            cfg.startup.background_color = c;
                        }
                        if let Some(c) = st.get("accent_color").and_then(parse_color) {
                            cfg.startup.accent_color = c;
                        }
                        if let Some(v) = st.get("show_progress_bar").and_then(|v| v.as_bool()) {
                            cfg.startup.show_progress_bar = v;
                        }
                        if let Some(v) = st.get("show_title").and_then(|v| v.as_bool()) {
                            cfg.startup.show_title = v;
                        }
                        if let Some(v) = st.get("subtitle") {
                            cfg.startup.subtitle = if v.is_null() {
                                None
                            } else {
                                v.as_str()
                                    .filter(|s| !s.trim().is_empty())
                                    .map(ToString::to_string)
                            };
                        }
                        if let Some(v) = st.get("skippable").and_then(|v| v.as_bool()) {
                            cfg.startup.skippable = v;
                        }
                        if let Some(v) = st.get("min_duration").and_then(|v| v.as_f64()) {
                            cfg.startup.min_duration = (v as f32).clamp(0.0, 10.0);
                        }
                        if let Some(v) = st.get("fade_out_secs").and_then(|v| v.as_f64()) {
                            cfg.startup.fade_out_secs = (v as f32).clamp(0.0, 2.0);
                        }
                        if let Some(v) = st.get("scene_transition_overlay").and_then(|v| v.as_bool()) {
                            cfg.startup.scene_transition_overlay = v;
                        }
                    }
                    if let Some(and) = args.get("android").and_then(|v| v.as_object()) {
                        if let Some(v) = and.get("package_id").and_then(|v| v.as_str()) {
                            let trimmed = v.trim();
                            if !trimmed.is_empty() {
                                cfg.android.package_id = trimmed.to_string();
                            }
                        }
                        if let Some(v) = and.get("version_name").and_then(|v| v.as_str()) {
                            let trimmed = v.trim();
                            if !trimmed.is_empty() {
                                cfg.android.version_name = trimmed.to_string();
                            }
                        }
                        if let Some(v) = and.get("version_code").and_then(|v| v.as_u64()) {
                            cfg.android.version_code = (v as u32).max(1);
                        }
                        if let Some(v) = and.get("min_sdk").and_then(|v| v.as_u64()) {
                            cfg.android.min_sdk = (v as u32).clamp(21, 36);
                        }
                        if let Some(v) = and.get("target_sdk").and_then(|v| v.as_u64()) {
                            cfg.android.target_sdk = (v as u32).clamp(cfg.android.min_sdk, 36);
                        }
                        if let Some(v) = and.get("orientation").and_then(|v| v.as_str()) {
                            let trimmed = v.trim();
                            if !trimmed.is_empty() {
                                cfg.android.orientation = trimmed.to_string();
                            }
                        }
                        if let Some(v) = and.get("icon_path") {
                            cfg.android.icon_path = if v.is_null() {
                                None
                            } else {
                                v.as_str()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(ToString::to_string)
                            };
                        }
                    }
                }
                rt.world
                    .save_project_config()
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "project_config": rt.world.project_config }), None))
            }
            "export_game" => {
                let root = rt
                    .world
                    .project_root
                    .as_ref()
                    .ok_or_else(|| String::from("No project loaded"))?;
                let out_dir = if let Some(out) = args.get("output_dir").and_then(|v| v.as_str()) {
                    let p = PathBuf::from(out);
                    if p.is_absolute() { p } else { root.join(p) }
                } else {
                    root.join("export")
                };
                let pack_assets = args
                    .get("pack_assets")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let target = args
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or("native")
                    .to_ascii_lowercase();
                fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                if target == "android" {
                    let opts = android_export::AndroidExportOptions {
                        package_id: args
                            .get("package_id")
                            .and_then(|v| v.as_str())
                            .map(String::from),
                        orientation: args
                            .get("orientation")
                            .and_then(|v| v.as_str())
                            .map(String::from),
                        build_apk: args
                            .get("build_apk")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        rebuild_native: args
                            .get("rebuild_native")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                    };
                    let val = android_export::export_android_project(
                        root,
                        &out_dir,
                        rt.world.project_config.as_ref(),
                        &opts,
                    )?;
                    return Ok((val, None));
                }
                if target == "wasm" {
                    let val = wasm_export::export_wasm_bundle(
                        root,
                        &out_dir,
                        rt.world.project_config.as_ref(),
                    )?;
                    return Ok((val, None));
                }
                let exe_name = native_export::exe_filename_for_project(
                    rt.world.project_config.as_ref().map(|c| c.name.as_str()),
                );
                let icon_path = rt
                    .world
                    .project_config
                    .as_ref()
                    .and_then(|c| c.icon_path.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|rel| {
                        let p = PathBuf::from(rel);
                        if p.is_absolute() { p } else { root.join(p) }
                    });
                native_export::check_destination(&out_dir, &exe_name)?;
                let bundle = args.get("bundle_player").and_then(Value::as_bool).unwrap_or(true);
                let data = if pack_assets {
                    let pack_path = out_dir.join("game.fpk");
                    let (files_packed, pack_bytes) =
                        AssetPack::pack_project_dir(root, &pack_path).map_err(|e| e.to_string())?;
                    json!({
                        "exported_dir": out_dir.display().to_string(),
                        "files_copied": files_packed,
                        "packed": true,
                        "pack_file": pack_path.display().to_string(),
                        "pack_bytes": pack_bytes
                    })
                } else {
                    let copied = native_export::copy_project(root, &out_dir)?;
                    json!({
                        "exported_dir": out_dir.display().to_string(),
                        "files_copied": copied,
                        "packed": false
                    })
                };
                Ok((
                    native_export::finish(data, &out_dir, bundle, &exe_name, icon_path.as_deref()),
                    None,
                ))
            }
            "validate_project" => {
                let res = validate_project_impl(rt, args)?;
                Ok((res, None))
            }
            "inspect_ui_layout" => {
                let res = inspect_ui_layout_impl(rt, args);
                Ok((res, None))
            }
            _ => unreachable!(),
        }
    };
    match tool {
        "get_project_info"
        | "open_project"
        | "create_project"
        | "list_files"
        | "list_assets"
        | "load_scene"
        | "save_scene"
        | "save_prefab"
        | "spawn_prefab"
        | "set_view_mode"
        | "set_scene_settings"
        | "set_project_settings"
        | "export_game"
        | "validate_project"
        | "inspect_ui_layout" => Some(run()),
        _ => None,
    }
}

    pub(crate) fn validate_project_impl(rt: &EngineRuntime, args: &Value) -> Result<Value, String> {
        let mut errors: Vec<String> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();

        let target_scene = if let Some(rel) = args.get("scene_path").and_then(|v| v.as_str()) {
            let raw = rt
                .world
                .read_project_string(rel)
                .map_err(|e| e.to_string())?;
            let parsed: SceneData =
                ron::from_str(&raw).map_err(|e| format!("Failed to parse {rel}: {e}"))?;
            parsed
        } else {
            rt.world.to_scene_data()
        };

        if let Some(cfg) = &rt.world.project_config {
            if let Some(font) = &cfg.default_font {
                let trimmed = font.trim();
                if !trimmed.is_empty()
                    && trimmed != "system"
                    && !asset_exists_in_world(&rt.world, trimmed)
                {
                    errors.push(format!("project.ron default_font not found: {trimmed}"));
                }
            }
            if let Some(logo) = &cfg.startup.custom_logo_path {
                let trimmed = logo.trim();
                if !trimmed.is_empty() && !asset_exists_in_world(&rt.world, trimmed) {
                    errors.push(format!(
                        "project.ron startup.custom_logo_path not found: {trimmed}"
                    ));
                }
            }
            if let Some(icon) = &cfg.icon_path {
                let trimmed = icon.trim();
                if !trimmed.is_empty() && !asset_exists_in_world(&rt.world, trimmed) {
                    errors.push(format!("project.ron icon_path not found: {trimmed}"));
                }
            }
            if let Some(icon) = &cfg.android.icon_path {
                let trimmed = icon.trim();
                if !trimmed.is_empty() && !asset_exists_in_world(&rt.world, trimmed) {
                    errors.push(format!("project.ron android.icon_path not found: {trimmed}"));
                }
            }
        }

        let mut scene_entity_names: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let mut seen_names: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let mut active_cameras = 0usize;
        let mut assets_3d = validate3d::Audit3D::default();
        assets_3d.environment(&rt.world, &target_scene, "active scene", &mut errors);

        for ent in &target_scene.entities {
            scene_entity_names.insert(ent.name.clone());
            *seen_names.entry(ent.name.clone()).or_insert(0) += 1;
            if let Some(cam) = &ent.camera
                && cam.active
                && ent.active
                && cam.normalized_render_target().is_none()
            {
                active_cameras += 1;
            }
            validate_entity_assets(&mut assets_3d, ent, &format!("scene:{}", ent.name), &rt.world, &mut errors);
        }
        if active_cameras == 0 {
            warnings.push(String::from("Scene has no active Camera entity"));
        }
        for (name, count) in &seen_names {
            if *count > 1 && !name.is_empty() {
                warnings.push(format!("Duplicate entity name '{name}' ({count} instances)"));
            }
        }

        let registry = plugin_tools::registry(&rt.world).unwrap_or_default();
        warnings.extend(registry.diagnostics.iter().map(|d| format!("Plugin: {d}")));
        let files = project_checks::Sources::gather(&rt.world, &registry);
        let names = args.get("scene_path").is_none().then_some(&scene_entity_names);
        for rel in &files.scripts {
            project_checks::check_script(rt, &registry, rel, names, &mut errors, &mut warnings);
        }
        for rel in &files.scenes {
            let raw = match rt.world.read_project_string(rel) {
                Ok(raw) => raw,
                Err(err) => {
                    errors.push(format!("Cannot read scene {rel}: {err}"));
                    continue;
                }
            };
            match ron::from_str::<SceneData>(&raw) {
                Ok(sc) => {
                    assets_3d.environment(&rt.world, &sc, rel, &mut errors);
                    for ent in &sc.entities {
                        validate_entity_assets(
                            &mut assets_3d,
                            ent,
                            &format!("{rel}:{}", ent.name),
                            &rt.world,
                            &mut errors,
                        );
                    }
                }
                Err(err) => errors.push(format!("Scene parse error in {rel}: {err}")),
            }
        }
        for rel in &files.prefabs {
            let raw = match rt.world.read_project_string(rel) {
                Ok(raw) => raw,
                Err(err) => {
                    errors.push(format!("Cannot read prefab {rel}: {err}"));
                    continue;
                }
            };
            let mut check = |ent: &EntityData| {
                validate_entity_assets(
                    &mut assets_3d,
                    ent,
                    &format!("{rel}:{}", ent.name),
                    &rt.world,
                    &mut errors,
                );
            };
            if let Ok(prefab) = ron::from_str::<PrefabData>(&raw) {
                check(&prefab.root);
                for child in &prefab.children {
                    check(child);
                }
            } else if let Ok(ent) = ron::from_str::<EntityData>(&raw) {
                check(&ent);
            } else {
                errors.push(format!("Prefab parse error in {rel}"));
            }
        }

        if let Some(root) = &rt.world.project_root {
            let sb_path = root.join("story_bible.ron");
            if sb_path.is_file() {
                match fs::read_to_string(&sb_path)
                    .ok()
                    .and_then(|s| ron::from_str::<design_pipeline::StoryBibleSpec>(&s).ok())
                {
                    Some(sb) => {
                        let (sb_errs, sb_warns) = design_pipeline::validate_story_bible(&sb);
                        errors.extend(sb_errs);
                        warnings.extend(sb_warns);
                    }
                    None => errors.push(String::from("story_bible.ron exists but failed to parse")),
                }
            }
            let ps_path = root.join("pacing_spec.ron");
            if ps_path.is_file() {
                match fs::read_to_string(&ps_path)
                    .ok()
                    .and_then(|s| ron::from_str::<design_pipeline::PacingSpec>(&s).ok())
                {
                    Some(ps) => {
                        let analysis = design_pipeline::analyze_pacing_spec(&ps, Some(root), 80);
                        errors.extend(analysis.blockers);
                        warnings.extend(analysis.warnings);
                    }
                    None => errors.push(String::from("pacing_spec.ron exists but failed to parse")),
                }
            }
        }

        if args.get("scene_path").is_none() {
            let overlaps = collect_initial_collider_overlaps(&rt.world);
            for (a, b) in overlaps {
                warnings.push(format!(
                    "Initial collider overlap between '{a}' and '{b}'"
                ));
            }
        }

        Ok(json!({
            "ok": errors.is_empty(),
            "error_count": errors.len(),
            "warning_count": warnings.len(),
            "errors": errors,
            "warnings": warnings,
            "stats": {
                "entities": target_scene.entities.len(),
                "assets_3d": assets_3d.stats(),
                "scripts_checked": files.scripts.len(),
                "scenes_checked": files.scenes.len(),
                "prefabs_checked": files.prefabs.len(),
                "active_plugins": registry.load_order.len(),
                "plugin_diagnostics": registry.diagnostics.len(),
            }
        }))
    }

    pub(crate) fn inspect_ui_layout_impl(rt: &EngineRuntime, args: &Value) -> Value {
        let w = args
            .get("width")
            .and_then(|v| v.as_u64())
            .map(|v| v.max(1) as u32)
            .unwrap_or_else(|| rt.world.viewport_size[0].max(1));
        let h = args
            .get("height")
            .and_then(|v| v.as_u64())
            .map(|v| v.max(1) as u32)
            .unwrap_or_else(|| rt.world.viewport_size[1].max(1));
        let vw = w as f32;
        let vh = h as f32;
        let safe_rect = rt.world.compute_camera_viewport_rect(vw, vh);
        let resolved = rt.world.resolve_all_ui_rects(vw, vh);

        let mut elements = Vec::new();
        let mut interactive: Vec<(u64, String, [f32; 4])> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();

        for (meta, ui) in rt.world.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
            if !ui.visible || !rt.world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let Some(&(rect, scale)) = resolved.get(&meta.id) else {
                continue;
            };
            let out_of_bounds = rect[0] < safe_rect[0] - 2.0
                || rect[1] < safe_rect[1] - 2.0
                || rect[0] + rect[2] > safe_rect[0] + safe_rect[2] + 2.0
                || rect[1] + rect[3] > safe_rect[1] + safe_rect[3] + 2.0;
            if out_of_bounds {
                warnings.push(format!(
                    "UI '{}' rect [{:.1}, {:.1}, {:.1}, {:.1}] extends outside safe_rect [{:.1}, {:.1}, {:.1}, {:.1}]",
                    meta.name, rect[0], rect[1], rect[2], rect[3],
                    safe_rect[0], safe_rect[1], safe_rect[2], safe_rect[3]
                ));
            }
            let text_overflow = match &ui.kind {
                UiKind::Label {
                    text,
                    font_size,
                    wrap,
                    ..
                } if !wrap && !text.is_empty() => {
                    let est_w = text.chars().count() as f32 * (*font_size * scale) * 0.54;
                    est_w > rect[2] * 1.05
                }
                UiKind::Button {
                    text, font_size, ..
                } if !text.is_empty() => {
                    let est_w = text.chars().count() as f32 * (*font_size * scale) * 0.54;
                    est_w > rect[2] * 1.05
                }
                _ => false,
            };
            if text_overflow {
                warnings.push(format!(
                    "UI '{}' text may overflow width {:.1}",
                    meta.name, rect[2]
                ));
            }
            let kind_name = match &ui.kind {
                UiKind::Panel { .. } => "panel",
                UiKind::Label { .. } => "label",
                UiKind::ProgressBar { .. } => "progress_bar",
                UiKind::Keycap { .. } => "keycap",
                UiKind::Button { .. } => "button",
                UiKind::Image { .. } => "image",
                UiKind::HBox { .. } => "hbox",
                UiKind::VBox { .. } => "vbox",
                UiKind::Margin { .. } => "margin",
                UiKind::ScrollContainer { .. } => "scroll_container",
                UiKind::GridContainer { .. } => "grid_container",
                UiKind::Slider { .. } => "slider",
                UiKind::Toggle { .. } => "toggle",
                UiKind::TextInput { .. } => "text_input",
            };
            if matches!(
                ui.kind,
                UiKind::Button { .. }
                    | UiKind::Slider { .. }
                    | UiKind::Toggle { .. }
                    | UiKind::TextInput { .. }
            ) {
                interactive.push((meta.id, meta.name.clone(), rect));
            }
            elements.push(json!({
                "id": meta.id,
                "name": meta.name,
                "kind": kind_name,
                "layer": ui.layer,
                "anchor": format!("{:?}", ui.anchor),
                "rect": rect,
                "scale": scale,
                "out_of_bounds": out_of_bounds,
                "text_overflow": text_overflow,
            }));
        }

        interactive.sort_by_key(|(id, _, _)| *id);
        let mut overlaps = Vec::new();
        for i in 0..interactive.len() {
            for j in (i + 1)..interactive.len() {
                let (_, ref na, ra) = interactive[i];
                let (_, ref nb, rb) = interactive[j];
                let ix0 = ra[0].max(rb[0]);
                let iy0 = ra[1].max(rb[1]);
                let ix1 = (ra[0] + ra[2]).min(rb[0] + rb[2]);
                let iy1 = (ra[1] + ra[3]).min(rb[1] + rb[3]);
                if ix1 - ix0 > 2.0 && iy1 - iy0 > 2.0 {
                    warnings.push(format!(
                        "Interactive UI overlap between '{na}' and '{nb}'"
                    ));
                    overlaps.push(json!({
                        "a": na,
                        "b": nb,
                        "rect": [ix0, iy0, ix1 - ix0, iy1 - iy0],
                    }));
                }
            }
        }

        let panel_overlaps_raw = anti_slop::collect_ui_panel_overlaps(&rt.world, vw, vh);
        let mut panel_overlaps = Vec::with_capacity(panel_overlaps_raw.len());
        for (na, nb, rect, kind) in panel_overlaps_raw {
            warnings.push(format!(
                "Cross-hierarchy UI overlap ({kind}) between '{na}' and '{nb}'"
            ));
            panel_overlaps.push(json!({
                "a": na,
                "b": nb,
                "kind": kind,
                "rect": rect,
            }));
        }

        json!({
            "viewport": [w, h],
            "safe_rect": safe_rect,
            "visible_count": elements.len(),
            "elements": elements,
            "overlaps": overlaps,
            "panel_overlaps": panel_overlaps,
            "warnings": warnings,
        })
    }
