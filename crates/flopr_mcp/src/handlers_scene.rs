use crate::parse_helpers::{
    entity_summary_json, json_to_script_value, parse_music_spec_from_args,
    parse_sfx_spec_from_args, parse_vec2, require_str, resolve_target_id, script_map_to_json,
    suffixed_asset_rel,
};
use crate::{
    EngineRuntime, anti_slop, api_docs, apply_entity_patch_with_warnings, apply_tilemap_ops, batch,
    composite, design_pipeline, encode_base64, floorplan, model_review, optional_output_dir,
    playtest, plugin_tools, sim_seq, spawn_entity_from_value_with_warnings, spatial, tools3d,
    tools_video,
};
use flopr_core::{EntityData, TileMap2D};
use flopr_render::{RenderOptions, SceneRenderer};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn dispatch(
    rt: &mut EngineRuntime,
    tool: &str,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    match tool {
            "list_plugins" => Ok((plugin_tools::list(&rt.world)?, None)),
            "spawn_plugin_prefab" => Ok((plugin_tools::spawn(&mut rt.world, args)?, None)),
            "query_entities" => {
                let name_filter = args.get("name_contains").and_then(|v| v.as_str());
                let tag_filter = args.get("tag").and_then(|v| v.as_str());
                let summary = args
                    .get("summary")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let include_nulls = args
                    .get("include_nulls")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);

                let filtered: Vec<EntityData> = rt
                    .world
                    .list_entities()
                    .into_iter()
                    .filter(|e| {
                        let name_ok = name_filter
                            .map(|f| e.name.to_lowercase().contains(&f.to_lowercase()))
                            .unwrap_or(true);
                        let tag_ok = tag_filter.map(|t| e.tag == t).unwrap_or(true);
                        name_ok && tag_ok
                    })
                    .collect();
                let total_count = filtered.len();
                let sliced: Vec<EntityData> = filtered
                    .into_iter()
                    .skip(offset)
                    .take(limit.unwrap_or(usize::MAX))
                    .collect();

                let entities: Vec<Value> = if summary {
                    sliced
                        .iter()
                        .map(entity_summary_json)
                        .collect()
                } else if include_nulls {
                    sliced
                        .into_iter()
                        .filter_map(|e| serde_json::to_value(e).ok())
                        .collect()
                } else {
                    sliced
                        .into_iter()
                        .filter_map(|e| {
                            let mut val = serde_json::to_value(e).ok()?;
                            if let Some(obj) = val.as_object_mut() {
                                obj.retain(|_, v| !v.is_null());
                            }
                            Some(val)
                        })
                        .collect()
                };
                let count = entities.len();
                Ok((
                    json!({
                        "entities": entities,
                        "count": count,
                        "total_count": total_count
                    }),
                    None,
                ))
            }
            "spawn_entity" => {
                let (id, warnings) = spawn_entity_from_value_with_warnings(&mut rt.world, args, "Entity")?;
                let created = rt.world.get_entity_data(id);
                let mut res = json!({ "id": id, "entity": created });
                if !warnings.is_empty() {
                    res["warnings"] = json!(warnings);
                }
                Ok((res, None))
            }
            "spawn_entities" => {
                let items = args
                    .get("entities")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| String::from("Missing array argument 'entities'"))?;
                let mut created = Vec::with_capacity(items.len());
                let mut warnings = Vec::new();
                for item in items {
                    let (id, w) = spawn_entity_from_value_with_warnings(&mut rt.world, item, "Entity")?;
                    warnings.extend(w);
                    let name = rt
                        .world
                        .get_entity_data(id)
                        .map(|d| d.name)
                        .unwrap_or_else(|| String::from("Entity"));
                    created.push(json!({ "id": id, "name": name }));
                }
                let count = created.len();
                let mut res = json!({ "entities": created, "count": count });
                if !warnings.is_empty() {
                    res["warnings"] = json!(warnings);
                }
                Ok((res, None))
            }
            "update_entity" => {
                let id = resolve_target_id(&rt.world, args)?;
                let mut data = rt
                    .world
                    .get_entity_data(id)
                    .ok_or_else(|| format!("Entity {id} not found"))?;
                let warnings = apply_entity_patch_with_warnings(&rt.world, &mut data, args)?;
                if let Some(pid) = data.parent
                    && (pid == id || rt.world.would_create_cycle(id, pid))
                {
                    return Err(format!("Parenting entity {id} under {pid} creates a cycle"));
                }
                rt.world
                    .update_entity_data(data.clone())
                    .map_err(|e| e.to_string())?;
                spatial::apply_post_spawn_spatial_opts(&mut rt.world, id, args);
                let updated = rt.world.get_entity_data(id);
                let mut res = json!({ "entity": updated });
                if !warnings.is_empty() {
                    res["warnings"] = json!(warnings);
                }
                Ok((res, None))
            }
            "update_entities" => {
                let items = args
                    .get("updates")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| String::from("Missing array argument 'updates'"))?;
                let mut updated = Vec::with_capacity(items.len());
                let mut warnings = Vec::new();
                for item in items {
                    let id = resolve_target_id(&rt.world, item)?;
                    let mut data = rt
                        .world
                        .get_entity_data(id)
                        .ok_or_else(|| format!("Entity {id} not found"))?;
                    warnings.extend(apply_entity_patch_with_warnings(&rt.world, &mut data, item)?);
                    if let Some(pid) = data.parent
                        && (pid == id || rt.world.would_create_cycle(id, pid))
                    {
                        return Err(format!("Parenting entity {id} under {pid} creates a cycle"));
                    }
                    let name = data.name.clone();
                    rt.world
                        .update_entity_data(data)
                        .map_err(|e| e.to_string())?;
                    spatial::apply_post_spawn_spatial_opts(&mut rt.world, id, item);
                    updated.push(json!({ "id": id, "name": name }));
                }
                let count = updated.len();
                let mut res = json!({ "updated": updated, "count": count });
                if !warnings.is_empty() {
                    res["warnings"] = json!(warnings);
                }
                Ok((res, None))
            }
            "set_tiles" => {
                let id = resolve_target_id(&rt.world, args)?;
                let mut data = rt
                    .world
                    .get_entity_data(id)
                    .ok_or_else(|| format!("Entity {id} not found"))?;
                let tm = data.tilemap.get_or_insert_with(TileMap2D::default);
                let autotiled = apply_tilemap_ops(tm, args);
                let count = tm.tiles.len();
                rt.world
                    .update_entity_data(data)
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "entity_id": id, "tile_count": count, "autotiled": autotiled }), None))
            }
            "despawn_entity" => {
                let id = resolve_target_id(&rt.world, args)?;
                rt.world.despawn(id).map_err(|e| e.to_string())?;
                Ok((json!({ "despawned_id": id }), None))
            }
            "read_script" => {
                let rel = require_str(args, "path")?;
                let full = rt.resolve_project_path(rel)?;
                let content = fs::read_to_string(&full).map_err(|e| e.to_string())?;
                Ok((json!({ "path": rel, "source": content }), None))
            }
            "write_script" => {
                let rel = require_str(args, "path")?;
                let source = require_str(args, "source")?;
                rt.scripts.validate_source(source)?;
                let full = rt.resolve_project_path(rel)?;
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&full, source).map_err(|e| e.to_string())?;
                rt.scripts.invalidate_all();
                let reloaded = rt.scripts.reload_if_changed(&mut rt.world);
                Ok((json!({ "path": rel, "reloaded": reloaded }), None))
            }
            "step_simulation" => {
                let frames = args
                    .get("frames")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1)
                    .min(3600);
                let dt = args
                    .get("dt")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0 / 60.0) as f32;
                for _ in 0..frames {
                    rt.step_one_frame(dt);
                }
                Ok((
                    json!({
                        "tick": rt.world.tick,
                        "elapsed": rt.world.elapsed,
                        "frames_stepped": frames
                    }),
                    None,
                ))
            }
            "simulate_input" => {
                if args
                    .get("clear_all")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    rt.world.input.injected_keys.clear();
                    rt.world.input.injected_mouse.clear();
                    rt.world.input.clear_touches();
                }
                if let Some(key) = args.get("key").and_then(|v| v.as_str()) {
                    let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
                    rt.world.input.inject_key(key, down);
                }
                if let Some(btn) = args.get("mouse_button").and_then(|v| v.as_str()) {
                    let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
                    rt.world.input.inject_mouse_button(btn, down);
                }
                if let Some(mp) = args.get("mouse_pos").and_then(parse_vec2) {
                    rt.world.input.mouse_pos = mp;
                }
                if let Some(md) = args.get("mouse_delta").and_then(parse_vec2) {
                    rt.world.input.add_mouse_delta(md[0], md[1]);
                }
                if let Some(mw) = args.get("mouse_world").and_then(parse_vec2) {
                    rt.world.input.mouse_world = mw;
                }
                if let Some(wf) = args.get("window_focused").and_then(|v| v.as_bool()) {
                    rt.world.input.set_window_focused(wf);
                }
                if let Some(tid) = args.get("touch_id").and_then(|v| v.as_u64()) {
                    let phase = args
                        .get("touch_phase")
                        .and_then(|v| v.as_str())
                        .unwrap_or("start")
                        .to_ascii_lowercase();
                    let tpos = args
                        .get("touch_pos")
                        .and_then(parse_vec2)
                        .unwrap_or(rt.world.input.mouse_pos);
                    let tworld = rt.world.screen_to_world_2d(
                        tpos,
                        rt.world.viewport_size,
                        None,
                    );
                    match phase.as_str() {
                        "move" | "moved" => rt.world.input.on_touch_move(tid, tpos, tworld),
                        "end" | "ended" | "cancel" | "cancelled" => {
                            rt.world.input.on_touch_end(tid, tpos, tworld)
                        }
                        _ => rt.world.input.on_touch_start(tid, tpos, tworld),
                    }
                }
                let active_keys: Vec<String> =
                    rt.world.input.injected_keys.iter().cloned().collect();
                let active_mouse: Vec<String> =
                    rt.world.input.injected_mouse.iter().cloned().collect();
                Ok((
                    json!({
                        "injected_keys": active_keys,
                        "injected_mouse": active_mouse,
                        "mouse_pos": rt.world.input.mouse_pos,
                        "mouse_world": rt.world.input.mouse_world,
                        "touch_count": rt.world.input.touch_count()
                    }),
                    None,
                ))
            }
            "run_input_sequence" => sim_seq::execute_run_input_sequence(rt, args, gpu),
            "set_play_state" => {
                let play = args
                    .get("playing")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if play {
                    rt.start_play();
                } else {
                    rt.stop_play();
                }
                Ok((
                    json!({ "playing": rt.world.playing, "tick": rt.world.tick }),
                    None,
                ))
            }
            "get_globals" => {
                let map = script_map_to_json(&rt.world.globals);
                Ok((json!({ "globals": map }), None))
            }
            "set_global" => {
                let key = require_str(args, "key")?;
                let val = args
                    .get("value")
                    .ok_or_else(|| String::from("Missing 'value'"))?;
                let sv = json_to_script_value(val);
                rt.world.globals.insert(key.to_string(), sv);
                Ok((json!({ "globals": script_map_to_json(&rt.world.globals) }), None))
            }
            "screenshot" => {
                let (device, queue, renderer) =
                    gpu.ok_or_else(|| String::from("GPU renderer unavailable"))?;
                let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(800) as u32;
                let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(600) as u32;
                let show_grid = args
                    .get("show_grid")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let show_colliders = args
                    .get("show_colliders")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let show_ui = args
                    .get("show_ui")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                rt.world.viewport_size = [width.max(1), height.max(1)];
                let png_bytes = renderer
                    .render_to_png(
                        device,
                        queue,
                        &rt.world,
                        width,
                        height,
                        RenderOptions {
                            show_grid,
                            show_colliders,
                            show_camera_bounds: false,
                            show_ui,
                            ..Default::default()
                        },
                    )
                    .map_err(|e| e.to_string())?;

                let (saved_path, b64) =
                    if let Some(out) = args.get("output_path").and_then(|v| v.as_str()) {
                        let p = PathBuf::from(out);
                        if let Some(parent) = p.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        fs::write(&p, &png_bytes).map_err(|e| e.to_string())?;
                        (Some(p.display().to_string()), encode_base64(&png_bytes))
                    } else {
                        (None, crate::write_temp_png_and_encode("shot", &png_bytes)?)
                    };
                Ok((
                    json!({
                        "width": width,
                        "height": height,
                        "tick": rt.world.tick,
                        "saved_path": saved_path
                    }),
                    Some(b64),
                ))
            }
            "get_logs" => {
                let clear = args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
                let entries: Vec<_> = rt.world.logs.iter().cloned().collect();
                if clear {
                    rt.world.clear_logs();
                }
                Ok((json!({ "logs": entries }), None))
            }
            "generate_pixel_sprite" => {
                let rel = require_str(args, "path")?;
                let spec: flopr_pixel::SpriteSpec = serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid sprite spec: {e}"))?;
                let rendered = flopr_pixel::render_spec(&spec).map_err(|e| e.to_string())?;
                let full = rt.resolve_generator_output_path(rel, "sprites", optional_output_dir(args))?;
                if let Some(parent) = full.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                rendered.canvas.save_png(&full).map_err(|e| e.to_string())?;
                if let Some((_, _, renderer)) = gpu {
                    renderer.invalidate_texture(rt.world.project_root.as_deref(), rel);
                }
                let explicit_preview = args
                    .get("preview_path")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let preview_scale = args
                    .get("preview_scale")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                let (preview_path, preview_b64) = if preview_scale > 1 {
                    let preview_canvas = rendered
                        .canvas
                        .upscale_nearest(preview_scale)
                        .map_err(|e| e.to_string())?;
                    if let Some(rel_prev) = explicit_preview {
                        let p_path = rt.resolve_generator_output_path(
                            rel_prev,
                            "sprites",
                            optional_output_dir(args),
                        )?;
                        if let Some(parent) = p_path.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        preview_canvas
                            .save_png(&p_path)
                            .map_err(|e| e.to_string())?;
                        let bytes = fs::read(&p_path).map_err(|e| e.to_string())?;
                        (Some(p_path.display().to_string()), Some(encode_base64(&bytes)))
                    } else {
                        let tmp_dir = std::env::temp_dir().join("flopr_mcp_tmp");
                        let _ = fs::create_dir_all(&tmp_dir);
                        let tmp_path = tmp_dir.join(format!(
                            "sprite_preview_{}_{}.png",
                            std::process::id(),
                            crate::next_temp_seq()
                        ));
                        let _guard = crate::TempFileGuard(tmp_path.clone());
                        preview_canvas
                            .save_png(&tmp_path)
                            .map_err(|e| e.to_string())?;
                        let bytes = fs::read(&tmp_path).map_err(|e| e.to_string())?;
                        (None, Some(encode_base64(&bytes)))
                    }
                } else {
                    (None, None)
                };
                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
                        "standalone": rt.world.project_root.is_none(),
                        "preview_path": preview_path,
                        "width": rendered.canvas.width(),
                        "height": rendered.canvas.height(),
                        "frame_size": [rendered.frame_width, rendered.frame_height],
                        "sheet_grid": rendered.sheet_grid,
                        "frame_count": rendered.frame_count
                    }),
                    preview_b64,
                ))
            }
            "generate_sfx" => {
                let rel = require_str(args, "path")?;
                let spec = parse_sfx_spec_from_args(args)?;
                let variations = args
                    .get("variations")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1)
                    .clamp(1, 16) as usize;
                let save_spec = args
                    .get("save_spec")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let play_preview = args
                    .get("play_preview")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let out_dir = optional_output_dir(args);
                let full = rt.resolve_generator_output_path(rel, "sfx", out_dir)?;

                if rel.to_ascii_lowercase().ends_with(".sfx.ron") {
                    let rendered = flopr_sfx::render_spec(&spec).map_err(|e| e.to_string())?;
                    let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                    if let Some(parent) = full.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(&full, ron_text).map_err(|e| e.to_string())?;
                    rt.audio
                        .invalidate_audio(rt.world.project_root.as_deref(), rel);
                    if play_preview {
                        let _ = rt.audio.play_sfx_buffer(&rendered.buffer, 0.8);
                    }
                    let full_str = full.display().to_string();
                    Ok((
                        json!({
                            "path": rel,
                            "saved_path": full_str,
                            "saved_paths": [full_str],
                            "standalone": rt.world.project_root.is_none(),
                            "spec_path": full_str,
                            "duration": rendered.buffer.duration(),
                            "sample_rate": rendered.buffer.sample_rate,
                            "channels": 2,
                            "peak": rendered.peak,
                            "rms": rendered.rms,
                            "crest_factor": rendered.crest_factor,
                            "waveform": rendered.buffer.ascii_waveform(56, 9)
                        }),
                        None,
                    ))
                } else {
                    let mut saved_paths = Vec::new();
                    let first = if variations > 1 {
                        let rendered_list = flopr_sfx::render_variations(&spec, variations)
                            .map_err(|e| e.to_string())?;
                        let p = Path::new(rel);
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("sfx");
                        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("wav");
                        for (i, r) in rendered_list.iter().enumerate() {
                            let rel_i = match p.parent() {
                                Some(parent) if !parent.as_os_str().is_empty() => format!(
                                    "{}/{}_{}.{}",
                                    parent.display().to_string().replace('\\', "/"),
                                    stem,
                                    i + 1,
                                    ext
                                ),
                                _ => format!("{}_{}.{}", stem, i + 1, ext),
                            };
                            let full_i = rt.resolve_generator_output_path(&rel_i, "sfx", out_dir)?;
                            if let Some(parent) = full_i.parent()
                                && !parent.as_os_str().is_empty()
                            {
                                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                            }
                            r.buffer.save_wav(&full_i).map_err(|e| e.to_string())?;
                            rt.audio
                                .invalidate_audio(rt.world.project_root.as_deref(), &rel_i);
                            saved_paths.push(full_i.display().to_string());
                        }
                        rendered_list.into_iter().next().unwrap()
                    } else {
                        let rendered = flopr_sfx::render_spec(&spec).map_err(|e| e.to_string())?;
                        if let Some(parent) = full.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        rendered.buffer.save_wav(&full).map_err(|e| e.to_string())?;
                        rt.audio
                            .invalidate_audio(rt.world.project_root.as_deref(), rel);
                        saved_paths.push(full.display().to_string());
                        rendered
                    };

                    let spec_path = if save_spec {
                        let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                        let sp = full.with_extension("sfx.ron");
                        if let Some(parent) = sp.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        fs::write(&sp, ron_text).map_err(|e| e.to_string())?;
                        Some(sp.display().to_string())
                    } else {
                        None
                    };

                    if play_preview {
                        let _ = rt.audio.play_sfx_buffer(&first.buffer, 0.8);
                    }

                    Ok((
                        json!({
                            "path": rel,
                            "saved_path": saved_paths[0],
                            "saved_paths": saved_paths,
                            "standalone": rt.world.project_root.is_none(),
                            "spec_path": spec_path,
                            "duration": first.buffer.duration(),
                            "sample_rate": first.buffer.sample_rate,
                            "channels": 2,
                            "peak": first.peak,
                            "rms": first.rms,
                            "crest_factor": first.crest_factor,
                            "waveform": first.buffer.ascii_waveform(56, 9)
                        }),
                        None,
                    ))
                }
            }
            "generate_music" => {
                let rel = require_str(args, "path")?;
                let spec = parse_music_spec_from_args(args)?;
                let save_spec = args
                    .get("save_spec")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let play_preview = args
                    .get("play_preview")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let full = rt.resolve_generator_output_path(rel, "music", optional_output_dir(args))?;
                if let Some(parent) = full.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let rendered = flopr_music::render_spec(&spec).map_err(|e| e.to_string())?;

                let spec_path = if rel.to_ascii_lowercase().ends_with(".music.ron") {
                    let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                    fs::write(&full, ron_text).map_err(|e| e.to_string())?;
                    Some(full.display().to_string())
                } else {
                    rendered.buffer.save_wav(&full).map_err(|e| e.to_string())?;
                    if save_spec {
                        let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                        let sp = full.with_extension("music.ron");
                        if let Some(parent) = sp.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        fs::write(&sp, ron_text).map_err(|e| e.to_string())?;
                        Some(sp.display().to_string())
                    } else {
                        None
                    }
                };

                rt.audio
                    .invalidate_audio(rt.world.project_root.as_deref(), rel);
                if play_preview {
                    let _ = rt.audio.play_sfx_buffer(&rendered.buffer, 0.7);
                }

                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
                        "standalone": rt.world.project_root.is_none(),
                        "spec_path": spec_path,
                        "duration": rendered.buffer.duration(),
                        "bpm": rendered.bpm,
                        "bars": rendered.bars,
                        "seamless_loop": rendered.seamless_loop,
                        "sample_rate": rendered.buffer.sample_rate,
                        "channels": 2,
                        "peak": rendered.peak,
                        "rms": rendered.rms,
                        "crest_factor": rendered.crest_factor,
                        "waveform": rendered.buffer.ascii_waveform(56, 9)
                    }),
                    None,
                ))
            }
            "generate_model3d" => {
                let rel = require_str(args, "path")?;
                let full = rt.resolve_generator_output_path(rel, "models", optional_output_dir(args))?;
                tools3d::execute_generate_model3d(&rt.world, args, full, rel, gpu)
            }
            "generate_art" => {
                let rel = require_str(args, "path")?;
                let spec: flopr_art::ArtSpec = serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid art spec: {e}"))?;
                let save_spec = args
                    .get("save_spec")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let out_dir = optional_output_dir(args);
                let (rendered, variant_renders) = if spec.variants.is_empty() {
                    (
                        flopr_art::render_spec(&spec).map_err(|e| e.to_string())?,
                        Vec::new(),
                    )
                } else {
                    flopr_art::render_spec_with_variants(&spec).map_err(|e| e.to_string())?
                };
                let full = rt.resolve_generator_output_path(rel, "art", out_dir)?;
                if let Some(parent) = full.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                rendered.canvas.save_png(&full).map_err(|e| e.to_string())?;
                let mut gpu = gpu;
                if let Some((_, _, renderer)) = gpu.as_mut() {
                    renderer.invalidate_texture(rt.world.project_root.as_deref(), rel);
                }
                let mut variant_entries = Vec::with_capacity(variant_renders.len());
                for (suffix, v_art) in &variant_renders {
                    let v_rel = suffixed_asset_rel(rel, suffix);
                    let v_full = rt.resolve_generator_output_path(&v_rel, "art", out_dir)?;
                    if let Some(parent) = v_full.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    v_art.canvas.save_png(&v_full).map_err(|e| e.to_string())?;
                    if let Some((_, _, renderer)) = gpu.as_mut() {
                        renderer.invalidate_texture(rt.world.project_root.as_deref(), &v_rel);
                    }
                    variant_entries.push(json!({
                        "suffix": suffix,
                        "path": v_rel,
                        "saved_path": v_full.display().to_string(),
                        "width": v_art.canvas.width(),
                        "height": v_art.canvas.height(),
                        "frame_size": [v_art.frame_width, v_art.frame_height],
                        "sheet_grid": v_art.sheet_grid,
                        "frame_count": v_art.frame_count
                    }));
                }
                let spec_path = if save_spec {
                    let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                    let sp = full.with_extension("art.ron");
                    if let Some(parent) = sp.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(&sp, ron_text).map_err(|e| e.to_string())?;
                    Some(sp.display().to_string())
                } else {
                    None
                };
                let art_quality = anti_slop::art2d::review_generated_art(&spec, args);
                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
                        "standalone": rt.world.project_root.is_none(),
                        "spec_path": spec_path,
                        "width": rendered.canvas.width(),
                        "height": rendered.canvas.height(),
                        "frame_size": [rendered.frame_width, rendered.frame_height],
                        "sheet_grid": rendered.sheet_grid,
                        "frame_count": rendered.frame_count,
                        "variants": variant_entries,
                        "pixel_art": false,
                        "art_quality": art_quality
                    }),
                    None,
                ))
            }
            "inspect_models" => model_review::execute(&mut rt.world, args, gpu),
            "inspect_materials" => tools3d::execute_inspect_materials(&rt.world, args),
            "list_surface_presets" => tools3d::stage3_catalog::execute_list_surface_presets(&rt.world, args),
            "list_env_kit" => tools3d::stage3_catalog::execute_list_env_kit(args),
            "spawn_env_kit_piece" => tools3d::stage3_catalog::execute_spawn_env_kit_piece(&mut rt.world, args),
            "compare_lighting" => tools3d::lighting_compare::execute_compare_lighting(rt, args, gpu),
            "inspect_scene_layout" => spatial::execute_inspect_scene_layout(&mut rt.world, args),
            "scatter_entities" => spatial::execute_scatter_entities(&mut rt.world, args),
            "set_art_direction" => anti_slop::execute_set_art_direction(rt, args),
            "set_story_bible" => design_pipeline::execute_set_story_bible(rt, args),
            "set_pacing_spec" => design_pipeline::execute_set_pacing_spec(rt, args),
            "simulate_pacing" => design_pipeline::execute_simulate_pacing(rt, args),
            "audit_slop" => anti_slop::execute_audit_slop(rt, args),
            "build_ui_screen" => composite::execute_build_ui_screen(rt, args),
            "build_scene_blueprint" => composite::execute_build_scene_blueprint(rt, args),
            "plan_floorplan_3d" => floorplan::execute_plan_floorplan_3d(args),
            "build_floorplan_3d" => floorplan::execute_build_floorplan_3d(rt, args, gpu),
            "verify_playtest" => playtest::execute_verify_playtest(rt, args, gpu),
            "run_batch" => batch::execute_run_batch(rt, args, gpu),
            "get_engine_api" => {
                let section = args.get("section").and_then(|v| v.as_str());
                Ok((api_docs::build_engine_api(section), None))
            }
            "create_sequence" => tools_video::handle_create_sequence(rt, args),
            "evaluate_sequence" => tools_video::handle_evaluate_sequence(rt, args, gpu),
            "export_video" => tools_video::handle_export_video(rt, args, gpu),
            other => Err(format!("Unknown tool: {other}")),
        }
}
