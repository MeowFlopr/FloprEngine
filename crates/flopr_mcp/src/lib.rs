use flopr_audio::AudioEngine;
use flopr_core::{
    AnimationPlayer, AssetPack, BlendMode2D, ColliderShape2D, EngineWorld, EntityData, LogLevel,
    MeshKind, PointLight2D, ProjectConfig, RigidBody2D, SceneData, Script, ScriptValue, TileMap2D,
    UiAnchor, UiKind, UiTextAlign, ViewMode, default_input_map,
};
use flopr_render::{RenderOptions, SceneRenderer};
use flopr_script::{ScriptHost, rhai_api_reference};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

mod android_export;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub tool: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub result: Value,
    pub error: Option<String>,
    pub screenshot_png_base64: Option<String>,
}

pub struct EngineRuntime {
    pub world: EngineWorld,
    pub scripts: ScriptHost,
    pub audio: AudioEngine,
    pub editor_snapshot: Option<SceneData>,
}

impl Default for EngineRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineRuntime {
    pub fn new() -> Self {
        Self {
            world: EngineWorld::new(),
            scripts: ScriptHost::new(),
            audio: AudioEngine::new(),
            editor_snapshot: None,
        }
    }

    pub fn new_headless() -> Self {
        Self {
            world: EngineWorld::new(),
            scripts: ScriptHost::new(),
            audio: AudioEngine::new_silent(),
            editor_snapshot: None,
        }
    }

    pub fn open_project(&mut self, root: impl AsRef<Path>) -> Result<(), String> {
        self.audio.stop_all();
        self.world
            .open_project(root)
            .map_err(|e| e.to_string())?;
        self.scripts.invalidate_all();
        self.scripts.reload_if_changed(&mut self.world);
        self.editor_snapshot = None;
        Ok(())
    }

    pub fn start_play(&mut self) {
        if !self.world.playing {
            self.editor_snapshot = Some(self.world.to_scene_data());
            self.scripts.reset_runtime();
            self.world.globals.clear();
            self.world.pending_events.clear();
            self.world.pending_scene_load = None;
            self.world.pending_audio.clear();
            self.world.clicked_ui_buttons.clear();
            self.world.clear_runtime_events();
            self.world.playing = true;
            self.world.log(LogLevel::Info, "runtime", "Play started");
        }
    }

    pub fn stop_play(&mut self) {
        if self.world.playing {
            self.world.playing = false;
            self.audio.stop_all();
            if let Some(snap) = self.editor_snapshot.take() {
                self.world.load_scene_data(&snap);
            }
            self.scripts.reset_runtime();
            self.world.input.injected_keys.clear();
            self.world.input.injected_mouse.clear();
            self.world.globals.clear();
            self.world.pending_events.clear();
            self.world.pending_scene_load = None;
            self.world.pending_audio.clear();
            self.world.clicked_ui_buttons.clear();
            self.world.clear_runtime_events();
            self.world
                .log(LogLevel::Info, "runtime", "Play stopped and scene restored");
        }
    }

    pub fn step_one_frame(&mut self, dt: f32) {
        self.scripts.step_world(&mut self.world, dt);

        let cmds = self.world.take_audio_commands();
        let errs = self.audio.process_commands_with_pack(
            self.world.project_root.as_deref(),
            self.world.asset_pack.as_deref(),
            cmds,
        );
        for e in errs {
            self.world.log(LogLevel::Warn, "audio", e);
        }
    }

    pub fn execute_tool(
        &mut self,
        tool: &str,
        args: &Value,
        gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
    ) -> IpcResponse {
        match self.execute_tool_inner(tool, args, gpu) {
            Ok((result, png_b64)) => IpcResponse {
                ok: true,
                result,
                error: None,
                screenshot_png_base64: png_b64,
            },
            Err(err) => IpcResponse {
                ok: false,
                result: Value::Null,
                error: Some(err),
                screenshot_png_base64: None,
            },
        }
    }

    fn execute_tool_inner(
        &mut self,
        tool: &str,
        args: &Value,
        gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
    ) -> Result<(Value, Option<String>), String> {
        match tool {
            "get_project_info" => {
                let info = json!({
                    "project_root": self.world.project_root.as_ref().map(|p| p.display().to_string()),
                    "project_name": self.world.project_config.as_ref().map(|c| c.name.clone()),
                    "scene_name": self.world.scene_name,
                    "active_scene_path": self.world.active_scene_path.as_ref().map(|p| p.display().to_string()),
                    "view_mode": format!("{:?}", self.world.view_mode),
                    "gravity": self.world.gravity,
                    "tick": self.world.tick,
                    "elapsed": self.world.elapsed,
                    "playing": self.world.playing,
                    "entity_count": self.world.id_to_entity.len(),
                });
                Ok((info, None))
            }
            "open_project" => {
                let path = require_str(args, "path")?;
                self.open_project(path)?;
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
                self.open_project(&path)?;
                Ok((json!({ "created": path.display().to_string() }), None))
            }
            "list_files" | "list_assets" => {
                let root = self
                    .world
                    .project_root
                    .as_ref()
                    .ok_or_else(|| String::from("No project loaded"))?;
                let scenes = collect_rel_files(&root.join("scenes"), root);
                let scripts = collect_rel_files(&root.join("scripts"), root);
                let prefabs = collect_rel_files(&root.join("prefabs"), root);
                let textures = collect_rel_files(&root.join("assets/textures"), root);
                let audio = collect_rel_files(&root.join("assets/audio"), root);
                let fonts = collect_rel_files(&root.join("assets/fonts"), root);
                Ok((
                    json!({
                        "scenes": scenes,
                        "scripts": scripts,
                        "prefabs": prefabs,
                        "textures": textures,
                        "audio": audio,
                        "fonts": fonts
                    }),
                    None,
                ))
            }
            "load_scene" => {
                let rel = require_str(args, "path")?;
                let full = self.resolve_project_path(rel)?;
                self.world.load_scene_file(full).map_err(|e| e.to_string())?;
                self.scripts.reset_runtime();
                self.scripts.reload_if_changed(&mut self.world);
                Ok((
                    json!({ "loaded": rel, "entities": self.world.id_to_entity.len() }),
                    None,
                ))
            }
            "save_scene" => {
                let target = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(|p| self.resolve_project_path(p))
                    .transpose()?;
                let saved = self
                    .world
                    .save_scene_file(target.as_deref())
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "saved": saved.display().to_string() }), None))
            }
            "save_prefab" => {
                let id = resolve_target_id(&self.world, args)?;
                let rel = require_str(args, "path")?;
                let saved = self.world.save_prefab(id, rel).map_err(|e| e.to_string())?;
                Ok((json!({ "saved": saved.display().to_string(), "path": rel }), None))
            }
            "spawn_prefab" => {
                let rel = require_str(args, "path")?;
                let pos = args.get("position").and_then(parse_vec3);
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);
                let id = self
                    .world
                    .spawn_prefab(rel, pos, name)
                    .map_err(|e| e.to_string())?;
                let created = self.world.get_entity_data(id);
                Ok((json!({ "id": id, "entity": created }), None))
            }
            "set_view_mode" => {
                let mode = parse_view_mode(Some(require_str(args, "mode")?));
                self.world.view_mode = mode;
                Ok((json!({ "view_mode": format!("{:?}", mode) }), None))
            }
            "set_scene_settings" => {
                if let Some(l2d) = args.get("light2d_ambient") {
                    self.world.light2d_ambient = if l2d.is_null() {
                        None
                    } else {
                        parse_color(l2d)
                    };
                }
                if let Some(pp) = args.get("post_process") {
                    if pp.is_null() {
                        self.world.post_process = flopr_core::PostProcessSettings::default();
                    } else {
                        if let Some(v) = pp.get("bloom_intensity").and_then(|v| v.as_f64()) {
                            self.world.post_process.bloom_intensity = v.max(0.0) as f32;
                        }
                        if let Some(v) = pp.get("bloom_threshold").and_then(|v| v.as_f64()) {
                            self.world.post_process.bloom_threshold = v.max(0.0) as f32;
                        }
                        if let Some(v) = pp.get("vignette").and_then(|v| v.as_f64()) {
                            self.world.post_process.vignette = v.max(0.0) as f32;
                        }
                        if let Some(v) = pp.get("chromatic_aberration").and_then(|v| v.as_f64()) {
                            self.world.post_process.chromatic_aberration = v as f32;
                        }
                        if let Some(tint) = pp.get("tint").and_then(parse_color) {
                            self.world.post_process.tint = tint;
                        }
                    }
                }
                if let Some(amb) = args.get("ambient_color").and_then(parse_vec3) {
                    self.world.ambient_color = amb;
                }
                if let Some(ld) = args.get("light_dir").and_then(parse_vec3) {
                    self.world.light_dir = ld;
                }
                Ok((
                    json!({
                        "light2d_ambient": self.world.light2d_ambient,
                        "post_process": self.world.post_process,
                        "ambient_color": self.world.ambient_color,
                        "light_dir": self.world.light_dir
                    }),
                    None,
                ))
            }
            "set_project_settings" => {
                if self.world.project_config.is_none() {
                    return Err(String::from("No project loaded"));
                }
                if let Some(cfg) = self.world.project_config.as_mut() {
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
                    if let Some(ws) = args.get("window_size").and_then(parse_u32_pair) {
                        cfg.window_size = [ws[0].max(64), ws[1].max(64)];
                    }
                    if let Some(fs) = args.get("fullscreen").and_then(|v| v.as_bool()) {
                        cfg.fullscreen = fs;
                        self.world.fullscreen = fs;
                    }
                    if let Some(vs) = args.get("vsync").and_then(|v| v.as_bool()) {
                        cfg.vsync = vs;
                        self.world.vsync = vs;
                    }
                    if let Some(urs) = args.get("ui_reference_size").and_then(parse_vec2) {
                        cfg.ui_reference_size = [urs[0].max(0.0), urs[1].max(0.0)];
                    }
                    if let Some(g) = args.get("gravity").and_then(parse_vec2) {
                        cfg.gravity = g;
                        self.world.gravity = g;
                    }
                    if let Some(im) = args.get("input_map").and_then(|v| v.as_object()) {
                        for (action, keys_val) in im {
                            if keys_val.is_null() {
                                cfg.input_map.remove(action);
                                self.world.input_map.remove(action);
                            } else if let Some(arr) = keys_val.as_array() {
                                let keys: Vec<String> = arr
                                    .iter()
                                    .filter_map(|k| k.as_str().map(ToString::to_string))
                                    .collect();
                                cfg.input_map.insert(action.clone(), keys.clone());
                                self.world.input_map.insert(action.clone(), keys);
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
                }
                self.world
                    .save_project_config()
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "project_config": self.world.project_config }), None))
            }
            "query_entities" => {
                let name_filter = args.get("name_contains").and_then(|v| v.as_str());
                let tag_filter = args.get("tag").and_then(|v| v.as_str());
                let list: Vec<EntityData> = self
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
                Ok((json!({ "entities": list }), None))
            }
            "spawn_entity" => {
                let mut data = EntityData::new_empty(
                    0,
                    args.get("name").and_then(|v| v.as_str()).unwrap_or("Entity"),
                );
                apply_entity_patch(&self.world, &mut data, args)?;
                let id = self.world.spawn_from_data(data.clone());
                let created = self.world.get_entity_data(id);
                Ok((json!({ "id": id, "entity": created }), None))
            }
            "spawn_entities" => {
                let items = args
                    .get("entities")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| String::from("Missing array argument 'entities'"))?;
                let mut created = Vec::with_capacity(items.len());
                for item in items {
                    let mut data = EntityData::new_empty(
                        0,
                        item.get("name").and_then(|v| v.as_str()).unwrap_or("Entity"),
                    );
                    apply_entity_patch(&self.world, &mut data, item)?;
                    let id = self.world.spawn_from_data(data.clone());
                    let name = self
                        .world
                        .get_entity_data(id)
                        .map(|d| d.name)
                        .unwrap_or(data.name);
                    created.push(json!({ "id": id, "name": name }));
                }
                let count = created.len();
                Ok((json!({ "entities": created, "count": count }), None))
            }
            "update_entity" => {
                let id = resolve_target_id(&self.world, args)?;
                let mut data = self
                    .world
                    .get_entity_data(id)
                    .ok_or_else(|| format!("Entity {id} not found"))?;
                apply_entity_patch(&self.world, &mut data, args)?;
                if let Some(pid) = data.parent
                    && (pid == id || self.world.would_create_cycle(id, pid))
                {
                    return Err(format!("Parenting entity {id} under {pid} creates a cycle"));
                }
                self.world
                    .update_entity_data(data.clone())
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "entity": data }), None))
            }
            "update_entities" => {
                let items = args
                    .get("updates")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| String::from("Missing array argument 'updates'"))?;
                let mut updated = Vec::with_capacity(items.len());
                for item in items {
                    let id = resolve_target_id(&self.world, item)?;
                    let mut data = self
                        .world
                        .get_entity_data(id)
                        .ok_or_else(|| format!("Entity {id} not found"))?;
                    apply_entity_patch(&self.world, &mut data, item)?;
                    if let Some(pid) = data.parent
                        && (pid == id || self.world.would_create_cycle(id, pid))
                    {
                        return Err(format!("Parenting entity {id} under {pid} creates a cycle"));
                    }
                    let name = data.name.clone();
                    self.world
                        .update_entity_data(data)
                        .map_err(|e| e.to_string())?;
                    updated.push(json!({ "id": id, "name": name }));
                }
                let count = updated.len();
                Ok((json!({ "updated": updated, "count": count }), None))
            }
            "set_tiles" => {
                let id = resolve_target_id(&self.world, args)?;
                let mut data = self
                    .world
                    .get_entity_data(id)
                    .ok_or_else(|| format!("Entity {id} not found"))?;
                let tm = data.tilemap.get_or_insert_with(TileMap2D::default);
                if let Some(arr) = args.get("tiles").and_then(|v| v.as_array()) {
                    for entry in arr {
                        if let Some(items) = entry.as_array() {
                            if items.len() >= 3 {
                                if let (Some(c), Some(r), Some(tid)) = (
                                    items[0].as_i64(),
                                    items[1].as_i64(),
                                    items[2].as_u64(),
                                ) {
                                    tm.tiles.insert((c as i32, r as i32), tid as u32);
                                }
                            }
                        }
                    }
                }
                if let Some(arr) = args.get("clear").and_then(|v| v.as_array()) {
                    for entry in arr {
                        if let Some(items) = entry.as_array() {
                            if items.len() >= 2 {
                                if let (Some(c), Some(r)) = (items[0].as_i64(), items[1].as_i64()) {
                                    tm.tiles.remove(&(c as i32, r as i32));
                                }
                            }
                        }
                    }
                }
                if let Some(rect) = args.get("fill_rect").and_then(|v| v.as_object()) {
                    let x0 = rect.get("x0").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let y0 = rect.get("y0").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let x1 = rect.get("x1").and_then(|v| v.as_i64()).unwrap_or(x0 as i64) as i32;
                    let y1 = rect.get("y1").and_then(|v| v.as_i64()).unwrap_or(y0 as i64) as i32;
                    let tile = rect.get("tile").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let (lx, hx) = (x0.min(x1), x0.max(x1));
                    let (ly, hy) = (y0.min(y1), y0.max(y1));
                    for c in lx..=hx {
                        for r in ly..=hy {
                            tm.tiles.insert((c, r), tile);
                        }
                    }
                }
                let count = tm.tiles.len();
                self.world
                    .update_entity_data(data)
                    .map_err(|e| e.to_string())?;
                Ok((json!({ "entity_id": id, "tile_count": count }), None))
            }
            "despawn_entity" => {
                let id = resolve_target_id(&self.world, args)?;
                self.world.despawn(id).map_err(|e| e.to_string())?;
                Ok((json!({ "despawned_id": id }), None))
            }
            "read_script" => {
                let rel = require_str(args, "path")?;
                let full = self.resolve_project_path(rel)?;
                let content = fs::read_to_string(&full).map_err(|e| e.to_string())?;
                Ok((json!({ "path": rel, "source": content }), None))
            }
            "write_script" => {
                let rel = require_str(args, "path")?;
                let source = require_str(args, "source")?;
                self.scripts.validate_source(source)?;
                let full = self.resolve_project_path(rel)?;
                if let Some(parent) = full.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&full, source).map_err(|e| e.to_string())?;
                self.scripts.invalidate_all();
                let reloaded = self.scripts.reload_if_changed(&mut self.world);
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
                    self.step_one_frame(dt);
                }
                Ok((
                    json!({
                        "tick": self.world.tick,
                        "elapsed": self.world.elapsed,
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
                    self.world.input.injected_keys.clear();
                    self.world.input.injected_mouse.clear();
                    self.world.input.clear_touches();
                }
                if let Some(key) = args.get("key").and_then(|v| v.as_str()) {
                    let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
                    self.world.input.inject_key(key, down);
                }
                if let Some(btn) = args.get("mouse_button").and_then(|v| v.as_str()) {
                    let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
                    self.world.input.inject_mouse_button(btn, down);
                }
                if let Some(mp) = args.get("mouse_pos").and_then(parse_vec2) {
                    self.world.input.mouse_pos = mp;
                }
                if let Some(mw) = args.get("mouse_world").and_then(parse_vec2) {
                    self.world.input.mouse_world = mw;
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
                        .unwrap_or(self.world.input.mouse_pos);
                    let tworld = self.world.screen_to_world_2d(
                        tpos,
                        self.world.viewport_size,
                        None,
                    );
                    match phase.as_str() {
                        "move" | "moved" => self.world.input.on_touch_move(tid, tpos, tworld),
                        "end" | "ended" | "cancel" | "cancelled" => {
                            self.world.input.on_touch_end(tid, tpos, tworld)
                        }
                        _ => self.world.input.on_touch_start(tid, tpos, tworld),
                    }
                }
                let active_keys: Vec<String> =
                    self.world.input.injected_keys.iter().cloned().collect();
                let active_mouse: Vec<String> =
                    self.world.input.injected_mouse.iter().cloned().collect();
                Ok((
                    json!({
                        "injected_keys": active_keys,
                        "injected_mouse": active_mouse,
                        "mouse_pos": self.world.input.mouse_pos,
                        "mouse_world": self.world.input.mouse_world,
                        "touch_count": self.world.input.touch_count()
                    }),
                    None,
                ))
            }
            "set_play_state" => {
                let play = args
                    .get("playing")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if play {
                    self.start_play();
                } else {
                    self.stop_play();
                }
                Ok((
                    json!({ "playing": self.world.playing, "tick": self.world.tick }),
                    None,
                ))
            }
            "get_globals" => {
                let map = script_map_to_json(&self.world.globals);
                Ok((json!({ "globals": map }), None))
            }
            "set_global" => {
                let key = require_str(args, "key")?;
                let val = args
                    .get("value")
                    .ok_or_else(|| String::from("Missing 'value'"))?;
                let sv = json_to_script_value(val);
                self.world.globals.insert(key.to_string(), sv);
                Ok((json!({ "globals": script_map_to_json(&self.world.globals) }), None))
            }
            "export_game" => {
                let root = self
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
                        self.world.project_config.as_ref(),
                        &opts,
                    )?;
                    return Ok((val, None));
                }
                if target == "wasm" {
                    let pack_path = out_dir.join("game.fpk");
                    let (files_packed, pack_bytes) =
                        AssetPack::pack_project_dir(root, &pack_path).map_err(|e| e.to_string())?;
                    let game_title = self
                        .world
                        .project_config
                        .as_ref()
                        .map(|c| c.name.as_str())
                        .unwrap_or("FloprGame");
                    let html = format!(
                        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{game_title}</title>\n<style>html,body{{margin:0;height:100%;background:#0e1118;color:#e6edf7;font-family:sans-serif;display:flex;align-items:center;justify-content:center}}canvas{{width:100%;height:100%;max-width:1280px;max-height:720px;background:#000}}</style>\n</head>\n<body>\n<canvas id=\"flopr-canvas\"></canvas>\n<script type=\"module\" src=\"wasm_loader.js\"></script>\n</body>\n</html>\n"
                    );
                    let loader_js = "async function bootFloprWasm() {\n  const resp = await fetch('game.fpk');\n  if (!resp.ok) throw new Error('Failed to load game.fpk');\n  const packBytes = new Uint8Array(await resp.arrayBuffer());\n  window.FLOPR_PACK_BYTES = packBytes;\n  const wasmMod = await import('./flopr_player.js');\n  await wasmMod.default();\n}\nbootFloprWasm().catch((err) => console.error(err));\n";
                    let readme = "Flopr WASM Web Bundle\n1. Install wasm target: rustup target add wasm32-unknown-unknown\n2. Install wasm-bindgen-cli: cargo install wasm-bindgen-cli\n3. Build player: cargo build -p flopr_player --target wasm32-unknown-unknown --release\n4. Bind JS glue into this folder: wasm-bindgen target/wasm32-unknown-unknown/release/flopr_player.wasm --out-dir <export_dir> --target web\n5. Serve this folder over HTTP (e.g. python -m http.server).\n";
                    let html_path = out_dir.join("index.html");
                    let js_path = out_dir.join("wasm_loader.js");
                    let readme_path = out_dir.join("README_WASM.txt");
                    fs::write(&html_path, html).map_err(|e| e.to_string())?;
                    fs::write(&js_path, loader_js).map_err(|e| e.to_string())?;
                    fs::write(&readme_path, readme).map_err(|e| e.to_string())?;
                    return Ok((
                        json!({
                            "target": "wasm",
                            "exported_dir": out_dir.display().to_string(),
                            "files_copied": files_packed,
                            "packed": true,
                            "pack_file": pack_path.display().to_string(),
                            "pack_bytes": pack_bytes,
                            "html_file": html_path.display().to_string(),
                            "loader_file": js_path.display().to_string(),
                            "readme_file": readme_path.display().to_string(),
                            "player_bundled": false
                        }),
                        None,
                    ));
                }
                let exe_name = if cfg!(windows) {
                    "flopr_player.exe"
                } else {
                    "flopr_player"
                };
                let player_bundled = find_player_binary(exe_name).is_some_and(|bin_path| {
                    fs::copy(&bin_path, out_dir.join(exe_name)).is_ok()
                });
                if pack_assets {
                    let pack_path = out_dir.join("game.fpk");
                    let (files_packed, pack_bytes) =
                        AssetPack::pack_project_dir(root, &pack_path).map_err(|e| e.to_string())?;
                    Ok((
                        json!({
                            "exported_dir": out_dir.display().to_string(),
                            "files_copied": files_packed,
                            "packed": true,
                            "pack_file": pack_path.display().to_string(),
                            "pack_bytes": pack_bytes,
                            "player_bundled": player_bundled
                        }),
                        None,
                    ))
                } else {
                    let mut copied = 0usize;
                    let manifest = root.join("project.ron");
                    if manifest.exists() {
                        fs::copy(&manifest, out_dir.join("project.ron"))
                            .map_err(|e| e.to_string())?;
                        copied += 1;
                    }
                    for sub in ["scenes", "scripts", "prefabs", "assets"] {
                        let src = root.join(sub);
                        if src.exists() {
                            copied += copy_dir_recursive(&src, &out_dir.join(sub))
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    Ok((
                        json!({
                            "exported_dir": out_dir.display().to_string(),
                            "files_copied": copied,
                            "packed": false,
                            "player_bundled": player_bundled
                        }),
                        None,
                    ))
                }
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
                self.world.viewport_size = [width.max(1), height.max(1)];
                let png_bytes = renderer
                    .render_to_png(
                        device,
                        queue,
                        &self.world,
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

                let saved_path =
                    if let Some(out) = args.get("output_path").and_then(|v| v.as_str()) {
                        let p = PathBuf::from(out);
                        if let Some(parent) = p.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        fs::write(&p, &png_bytes).map_err(|e| e.to_string())?;
                        Some(p.display().to_string())
                    } else if let Some(root) = &self.world.project_root {
                        let dir = root.join(".flopr_tmp");
                        let _ = fs::create_dir_all(&dir);
                        let p = dir.join(format!("shot_{}.png", self.world.tick));
                        fs::write(&p, &png_bytes).map_err(|e| e.to_string())?;
                        Some(p.display().to_string())
                    } else {
                        None
                    };

                let b64 = encode_base64(&png_bytes);
                Ok((
                    json!({
                        "width": width,
                        "height": height,
                        "tick": self.world.tick,
                        "saved_path": saved_path
                    }),
                    Some(b64),
                ))
            }
            "get_logs" => {
                let clear = args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
                let entries: Vec<_> = self.world.logs.iter().cloned().collect();
                if clear {
                    self.world.clear_logs();
                }
                Ok((json!({ "logs": entries }), None))
            }
            "generate_pixel_sprite" => {
                let rel = require_str(args, "path")?;
                let spec: flopr_pixel::SpriteSpec = serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid sprite spec: {e}"))?;
                let rendered = flopr_pixel::render_spec(&spec).map_err(|e| e.to_string())?;
                let full = self.resolve_project_path(rel)?;
                rendered.canvas.save_png(&full).map_err(|e| e.to_string())?;
                if let Some((_, _, renderer)) = gpu {
                    renderer.invalidate_texture(self.world.project_root.as_deref(), rel);
                }
                let preview_scale = args
                    .get("preview_scale")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                let preview_path = if preview_scale > 1 {
                    let preview_canvas = rendered
                        .canvas
                        .upscale_nearest(preview_scale)
                        .map_err(|e| e.to_string())?;
                    let stem = full
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("sprite");
                    let p_path = if let Some(root) = &self.world.project_root {
                        root.join(".flopr_tmp")
                            .join(format!("{stem}_preview_x{preview_scale}.png"))
                    } else {
                        full.with_file_name(format!("{stem}_preview_x{preview_scale}.png"))
                    };
                    preview_canvas
                        .save_png(&p_path)
                        .map_err(|e| e.to_string())?;
                    Some(p_path.display().to_string())
                } else {
                    None
                };
                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
                        "preview_path": preview_path,
                        "width": rendered.canvas.width(),
                        "height": rendered.canvas.height(),
                        "frame_size": [rendered.frame_width, rendered.frame_height],
                        "sheet_grid": rendered.sheet_grid,
                        "frame_count": rendered.frame_count
                    }),
                    None,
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
                let full = self.resolve_project_path(rel)?;

                if rel.to_ascii_lowercase().ends_with(".sfx.ron") {
                    let rendered = flopr_sfx::render_spec(&spec).map_err(|e| e.to_string())?;
                    let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                    if let Some(parent) = full.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(&full, ron_text).map_err(|e| e.to_string())?;
                    self.audio
                        .invalidate_audio(self.world.project_root.as_deref(), rel);
                    if play_preview {
                        let _ = self.audio.play_sfx_buffer(&rendered.buffer, 0.8);
                    }
                    let full_str = full.display().to_string();
                    Ok((
                        json!({
                            "path": rel,
                            "saved_path": full_str,
                            "saved_paths": [full_str],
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
                            let full_i = self.resolve_project_path(&rel_i)?;
                            r.buffer.save_wav(&full_i).map_err(|e| e.to_string())?;
                            self.audio
                                .invalidate_audio(self.world.project_root.as_deref(), &rel_i);
                            saved_paths.push(full_i.display().to_string());
                        }
                        rendered_list.into_iter().next().unwrap()
                    } else {
                        let rendered = flopr_sfx::render_spec(&spec).map_err(|e| e.to_string())?;
                        rendered.buffer.save_wav(&full).map_err(|e| e.to_string())?;
                        self.audio
                            .invalidate_audio(self.world.project_root.as_deref(), rel);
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
                        let _ = self.audio.play_sfx_buffer(&first.buffer, 0.8);
                    }

                    Ok((
                        json!({
                            "path": rel,
                            "saved_path": saved_paths[0],
                            "saved_paths": saved_paths,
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
                let full = self.resolve_project_path(rel)?;
                let rendered = flopr_music::render_spec(&spec).map_err(|e| e.to_string())?;

                let spec_path = if rel.to_ascii_lowercase().ends_with(".music.ron") {
                    let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
                    if let Some(parent) = full.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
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

                self.audio
                    .invalidate_audio(self.world.project_root.as_deref(), rel);
                if play_preview {
                    let _ = self.audio.play_sfx_buffer(&rendered.buffer, 0.7);
                }

                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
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
            "generate_art" => {
                let rel = require_str(args, "path")?;
                let spec: flopr_art::ArtSpec = serde_json::from_value(args.clone())
                    .map_err(|e| format!("Invalid art spec: {e}"))?;
                let save_spec = args
                    .get("save_spec")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let rendered = flopr_art::render_spec(&spec).map_err(|e| e.to_string())?;
                let full = self.resolve_project_path(rel)?;
                rendered.canvas.save_png(&full).map_err(|e| e.to_string())?;
                if let Some((_, _, renderer)) = gpu {
                    renderer.invalidate_texture(self.world.project_root.as_deref(), rel);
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
                Ok((
                    json!({
                        "path": rel,
                        "saved_path": full.display().to_string(),
                        "spec_path": spec_path,
                        "width": rendered.canvas.width(),
                        "height": rendered.canvas.height(),
                        "frame_size": [rendered.frame_width, rendered.frame_height],
                        "sheet_grid": rendered.sheet_grid,
                        "frame_count": rendered.frame_count,
                        "pixel_art": false
                    }),
                    None,
                ))
            }
            "get_engine_api" => {
                let api = json!({
                    "spawn_entity_fields": {
                        "name": "string",
                        "tag": "string",
                        "active": "bool",
                        "persistent": "bool",
                        "parent": "u64|string|null",
                        "position": "[x, y, z]",
                        "rotation_deg": "[rx, ry, rz]",
                        "scale": "[sx, sy, sz]",
                        "sprite": { "size": "[w, h]", "pivot": "[px, py] ([0.5,0.5]=center, [0.5,0]=bottom-center)", "color": "[r, g, b, a] (sRGB 0..1)", "layer": "i32", "texture": "string|null", "flip_x": "bool", "flip_y": "bool", "pixel_art": "bool", "sheet_grid": "[cols, rows]", "frame": "u32", "blend_mode": "alpha|additive", "parallax_factor": "[px, py]", "uv_scale": "[su, sv]", "uv_offset": "[ou, ov]", "y_sort": "bool", "y_sort_offset": "f32 (local Y foot offset for y_sort)", "nine_slice": "[l, t, r, b]|null", "clip_rect": "[x, y, w, h]|null", "shader": "string|null", "shader_params": "[x, y, z, w]" },
                        "animation": {
                            "fps": "f32",
                            "start_frame": "u32",
                            "end_frame": "u32",
                            "looping": "bool",
                            "playing": "bool",
                            "current_clip": "string|null",
                            "clips": { "clip_name": { "start_frame": "u32", "end_frame": "u32", "fps": "f32", "looping": "bool" } }
                        },
                        "tilemap": { "tile_size": "[w, h]", "tileset": "string|null", "sheet_grid": "[cols, rows]", "pixel_art": "bool", "layer": "i32", "solid": "bool", "solid_tiles": "[u32]", "tiles": "[[col, row, id]]" },
                        "particles": { "emitting": "bool", "one_shot": "bool", "rate": "f32", "max_particles": "u32", "lifetime": "[min, max]", "speed": "[min, max]", "direction_deg": "f32", "spread_deg": "f32", "gravity": "[gx, gy]", "size_start": "f32", "size_end": "f32", "color_start": "[r,g,b,a]", "color_end": "[r,g,b,a]", "layer": "i32", "blend_mode": "alpha|additive", "texture": "string|null", "pixel_art": "bool", "local_space": "bool" },
                        "ui": {
                            "anchor": "top_left|top_center|top_right|center_left|center|center_right|bottom_left|bottom_center|bottom_right",
                            "offset": "[x, y]",
                            "size": "[w, h]",
                            "layer": "i32",
                            "visible": "bool",
                            "show_focus_ring": "bool",
                            "focus_color": "[r, g, b, a]",
                            "kind": "panel|label|progress_bar|button|image|hbox|vbox|margin",
                            "label_fields": { "text": "string", "font_size": "f32", "color": "[r, g, b, a]", "font": "string|null", "align": "left|center|right", "wrap": "bool", "visible_chars": "u32|null", "shadow_color": "[r, g, b, a]|null", "shadow_offset": "[x, y]" },
                            "panel_fields": { "color": "[r, g, b, a]", "border_color": "[r, g, b, a]", "border_width": "f32", "corner_radius": "f32", "texture": "string|null", "pixel_art": "bool", "nine_slice": "[l, t, r, b]|null", "shadow_color": "[r, g, b, a]|null", "shadow_offset": "[x, y]" },
                            "progress_bar_fields": { "value": "f32", "max": "f32", "fill_color": "[r, g, b, a]", "bg_color": "[r, g, b, a]" },
                            "button_fields": { "text": "string", "font_size": "f32", "color": "[r, g, b, a]", "hover_color": "[r, g, b, a]", "pressed_color": "[r, g, b, a]|null", "border_color": "[r, g, b, a]", "border_width": "f32", "corner_radius": "f32", "text_color": "[r, g, b, a]", "event": "string", "font": "string|null", "texture": "string|null", "pixel_art": "bool", "nine_slice": "[l, t, r, b]|null" },
                            "image_fields": { "texture": "string", "color": "[r, g, b, a]", "pixel_art": "bool", "sheet_grid": "[cols, rows]", "frame": "u32", "nine_slice": "[l, t, r, b]|null" },
                            "container_fields": { "spacing": "f32", "padding": "f32|[h, v]|[l, t, r, b]", "bg_color": "[r, g, b, a]" }
                        },
                        "mesh": { "kind": "cube|plane|pyramid", "color": "[r, g, b, a]", "unlit": "bool" },
                        "velocity": { "linear": "[vx, vy, vz]", "angular_deg": "[ax, ay, az]" },
                        "collider2d": { "shape": "box|circle", "radius": "f32", "half_extents": "[hw, hh]", "offset": "[ox, oy]", "is_static": "bool", "is_trigger": "bool", "is_one_way": "bool", "ccd": "bool", "restitution": "f32", "layer": "u32", "mask": "u32" },
                        "rigidbody2d": { "gravity_scale": "f32", "drag": "f32", "max_speed": "f32", "mass": "f32", "friction": "f32" },
                        "camera": { "mode": "ortho2d|perspective3d", "zoom": "f32", "virtual_width": "f32|null", "virtual_height": "f32|null", "aspect_mode": "expand|fit|cover", "fov_deg": "f32", "target": "[x, y, z]", "active": "bool", "clear_color": "[r, g, b, a] (sRGB 0..1)", "follow_target": "string|null", "follow_smooth": "f32", "bounds_min": "[x, y]|null", "bounds_max": "[x, y]|null" },
                        "light2d": { "color": "[r, g, b]", "intensity": "f32", "radius": "f32", "enabled": "bool" },
                        "anim_player": { "current_clip": "string", "playing": "bool", "speed": "f32", "clips": "{ clip: { duration, looping, tracks, events } }" },
                        "script_path": "string|null",
                        "script_params": "{ key: number|bool|string|array|map }"
                    },
                    "batch_tools": ["spawn_entities", "update_entities"],
                    "default_input_map": default_input_map(),
                    "rhai": rhai_api_reference(),
                    "pixel_sprite": {
                        "tool": "generate_pixel_sprite",
                        "palettes": flopr_pixel::Palette::builtin_names(),
                        "ops": ["pixel", "rect", "rounded_rect", "circle", "ellipse", "line", "thick_line", "capsule", "bezier", "polygon", "shaded_sphere", "shaded_ellipse", "shaded_cylinder", "shaded_polygon", "dither_gradient", "noise_texture", "flood_fill", "mirror_horizontal", "mirror_vertical", "auto_outline", "selective_outline", "auto_shadow", "palette_swap", "shift", "layer"],
                        "filters": ["mirror_horizontal", "mirror_vertical", "auto_outline", "selective_outline", "auto_shadow", "shift"],
                        "preview_scale": "optional integer > 1 for nearest-neighbor preview PNG",
                        "output": { "path": "string", "saved_path": "string", "preview_path": "string|null", "width": "u32", "height": "u32", "frame_size": "[fw, fh]", "sheet_grid": "[cols, rows]", "frame_count": "usize" }
                    },
                    "art": {
                        "tool": "generate_art",
                        "note": "Non-pixel stylized HD 2D vector/SDF renderer with SSAA, auto-normals, cel/soft-bevel/metallic shading, textures, tinted outlines, layer hierarchy, and keyframe animation. Use pixel_art: false on Sprite2D/UiNode.",
                        "palettes": flopr_art::ArtPalette::builtin_names(),
                        "shapes": ["circle", "ellipse", "rounded_box", "capsule", "polygon", "bezier", "star", "ring", "arc", "union", "smooth_union", "subtract", "smooth_subtract", "intersect", "smooth_intersect"],
                        "shading_modes": ["flat", "soft_bevel", "cel", "metallic"],
                        "textures": ["none", "grain", "paper", "stone", "wood", "brushed_metal", "halftone"],
                        "blend_modes": ["normal", "multiply", "screen", "overlay", "add"],
                        "layer_hierarchy": { "parent": "optional parent layer name", "pivot": "[px, py] default transform pivot" },
                        "animation": {
                            "frame_count": "1..=64",
                            "loop_cycle": "bool",
                            "easings": ["linear", "ease_in", "ease_out", "ease_in_out", "smooth_step", "bounce", "step"],
                            "keyframes": [{ "t": "0.0..=1.0", "easing": "ease_in_out", "layer_transforms": "{ layer: { translate, rotate_deg, scale, pivot } }", "layer_opacities": "{ layer: 0.0..=1.0 }", "hide_layers": ["layer"], "show_layers": ["layer"] }]
                        },
                        "frame_overrides": ["layer_transforms", "layer_opacities", "hide_layers", "show_layers", "extra_layers"],
                        "output": { "path": "string", "saved_path": "string", "spec_path": "string|null", "width": "u32", "height": "u32", "frame_size": "[fw, fh]", "sheet_grid": "[cols, rows]", "frame_count": "usize", "pixel_art": false }
                    },
                    "sfx": {
                        "tool": "generate_sfx",
                        "presets": flopr_sfx::builtin_presets(),
                        "styles": ["modern", "retro"],
                        "surfaces": ["grass", "stone", "metal", "wood", "dirt", "snow"],
                        "sources": ["osc", "noise", "fm", "modal", "pluck", "arpeggio"],
                        "effects": ["filter", "distortion", "bitcrush", "delay", "reverb", "chorus", "compressor"],
                        "formats": [".wav", ".sfx.ron"],
                        "output": { "path": "string", "saved_path": "string", "saved_paths": "string[]", "spec_path": "string|null", "duration": "f32", "sample_rate": "u32", "channels": 2, "peak": "f32", "rms": "f32", "crest_factor": "f32", "waveform": "string" }
                    },
                    "music": {
                        "tool": "generate_music",
                        "presets": flopr_music::builtin_presets(),
                        "instruments": flopr_music::builtin_instruments(),
                        "scales": ["natural_minor", "major", "harmonic_minor", "dorian", "phrygian", "mixolydian", "pentatonic_major", "pentatonic_minor", "blues"],
                        "formats": [".wav", ".music.ron"],
                        "output": { "path": "string", "saved_path": "string", "spec_path": "string|null", "duration": "f32", "bpm": "f32", "bars": "u32", "seamless_loop": "bool", "sample_rate": "u32", "channels": 2, "peak": "f32", "rms": "f32", "crest_factor": "f32", "waveform": "string" }
                    },
                    "example_script": "fn on_update(dt) {\n  let spd = get_param_or(\"speed\", 220.0);\n  let vx = 0.0;\n  if is_action_down(\"move_right\") { vx += spd; set_flip_x(false); }\n  if is_action_down(\"move_left\") { vx -= spd; set_flip_x(true); }\n  set_vx(vx);\n  if is_action_just_pressed(\"jump\") && is_grounded() { set_vy(460.0); play_sfx(\"assets/audio/jump.wav\", 0.6); }\n}"
                });
                Ok((api, None))
            }
            other => Err(format!("Unknown tool: {other}")),
        }
    }

    fn resolve_project_path(&self, rel: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(rel);
        if p.is_absolute() {
            return Ok(p);
        }
        let root = self
            .world
            .project_root
            .as_ref()
            .ok_or_else(|| String::from("No project loaded"))?;
        Ok(root.join(p))
    }
}

fn find_player_binary(exe_name: &str) -> Option<PathBuf> {
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let sibling = dir.join(exe_name);
            if sibling.exists() {
                return Some(sibling);
            }
            if let Some(target_dir) = dir.parent() {
                for prof in ["release", "debug"] {
                    let cand = target_dir.join(prof).join(exe_name);
                    if cand.exists() {
                        return Some(cand);
                    }
                }
            }
        }
    }
    for rel in [
        format!("target/release/{exe_name}"),
        format!("target/debug/{exe_name}"),
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<usize> {
    fs::create_dir_all(dst)?;
    let mut count = 0usize;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            count += copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
            count += 1;
        }
    }
    Ok(count)
}

fn json_to_script_value(v: &Value) -> ScriptValue {
    if let Some(b) = v.as_bool() {
        ScriptValue::Bool(b)
    } else if let Some(i) = v.as_i64() {
        ScriptValue::Int(i)
    } else if let Some(f) = v.as_f64() {
        ScriptValue::Float(f)
    } else if let Some(s) = v.as_str() {
        ScriptValue::String(s.to_string())
    } else if let Some(arr) = v.as_array() {
        ScriptValue::Array(arr.iter().map(json_to_script_value).collect())
    } else if let Some(obj) = v.as_object() {
        let mut map = BTreeMap::new();
        for (k, val) in obj {
            map.insert(k.clone(), json_to_script_value(val));
        }
        ScriptValue::Map(map)
    } else {
        ScriptValue::String(v.to_string())
    }
}

fn script_value_to_json(v: &ScriptValue) -> Value {
    match v {
        ScriptValue::Float(x) => json!(x),
        ScriptValue::Int(x) => json!(x),
        ScriptValue::Bool(x) => json!(x),
        ScriptValue::String(s) => json!(s),
        ScriptValue::Array(items) => Value::Array(items.iter().map(script_value_to_json).collect()),
        ScriptValue::Map(entries) => {
            let mut obj = serde_json::Map::new();
            for (k, val) in entries {
                obj.insert(k.clone(), script_value_to_json(val));
            }
            Value::Object(obj)
        }
    }
}

fn script_map_to_json(map: &BTreeMap<String, ScriptValue>) -> Value {
    let mut obj = serde_json::Map::new();
    for (k, v) in map {
        obj.insert(k.clone(), script_value_to_json(v));
    }
    Value::Object(obj)
}

fn parse_sfx_spec_from_args(args: &Value) -> Result<flopr_sfx::SfxSpec, String> {
    let mut obj = args
        .as_object()
        .cloned()
        .ok_or_else(|| String::from("Arguments must be a JSON object"))?;
    if let Some(preset_str) = obj.get("preset").and_then(|v| v.as_str()).map(str::to_string) {
        let mut preset_obj = serde_json::Map::new();
        preset_obj.insert(String::from("kind"), Value::String(preset_str));
        for key in [
            "style",
            "duration",
            "pitch_hz",
            "intensity",
            "metallic",
            "surface",
        ] {
            if let Some(val) = obj.get(key)
                && !val.is_null()
            {
                preset_obj.insert(String::from(key), val.clone());
            }
        }
        obj.insert(String::from("preset"), Value::Object(preset_obj));
    }
    serde_json::from_value(Value::Object(obj)).map_err(|e| format!("Invalid sfx spec: {e}"))
}

fn parse_music_spec_from_args(args: &Value) -> Result<flopr_music::MusicSpec, String> {
    let mut obj = args
        .as_object()
        .cloned()
        .ok_or_else(|| String::from("Arguments must be a JSON object"))?;
    if let Some(preset_str) = obj
        .get("preset")
        .and_then(|v| v.as_str())
        .map(str::to_string)
    {
        let mut preset_obj = serde_json::Map::new();
        preset_obj.insert(String::from("kind"), Value::String(preset_str));
        for key in ["bpm", "root", "scale", "bars", "energy"] {
            if let Some(val) = obj.get(key)
                && !val.is_null()
            {
                preset_obj.insert(String::from(key), val.clone());
            }
        }
        obj.insert(String::from("preset"), Value::Object(preset_obj));
    }
    serde_json::from_value(Value::Object(obj)).map_err(|e| format!("Invalid music spec: {e}"))
}

fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing string argument '{key}'"))
}

fn resolve_target_id(world: &EngineWorld, args: &Value) -> Result<u64, String> {
    if let Some(id) = args.get("id").and_then(|v| v.as_u64()) {
        return Ok(id);
    }
    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
        return world
            .find_id_by_name(name)
            .ok_or_else(|| format!("Entity named '{name}' not found"));
    }
    Err(String::from("Provide either 'id' or 'name'"))
}

fn parse_view_mode(raw: Option<&str>) -> ViewMode {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("3d") | Some("mode3d") => ViewMode::Mode3D,
        _ => ViewMode::Mode2D,
    }
}

fn parse_vec3(v: &Value) -> Option<[f32; 3]> {
    let arr = v.as_array()?;
    if arr.len() >= 3 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
        ])
    } else if arr.len() == 2 {
        Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32, 0.0])
    } else {
        None
    }
}

fn parse_vec2(v: &Value) -> Option<[f32; 2]> {
    let arr = v.as_array()?;
    if arr.len() >= 2 {
        Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
    } else {
        None
    }
}

fn parse_u32_pair(v: &Value) -> Option<[u32; 2]> {
    let arr = v.as_array()?;
    if arr.len() >= 2 {
        Some([
            arr[0].as_u64()?.max(1) as u32,
            arr[1].as_u64()?.max(1) as u32,
        ])
    } else {
        None
    }
}

fn parse_color(v: &Value) -> Option<[f32; 4]> {
    let arr = v.as_array()?;
    if arr.len() >= 4 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            arr[3].as_f64()? as f32,
        ])
    } else if arr.len() == 3 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            1.0,
        ])
    } else {
        None
    }
}

fn parse_padding(v: Option<&Value>) -> Option<[f32; 4]> {
    let val = v?;
    if let Some(n) = val.as_f64() {
        return Some([n as f32; 4]);
    }
    let arr = val.as_array()?;
    if arr.len() >= 4 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            arr[3].as_f64()? as f32,
        ])
    } else if arr.len() >= 2 {
        let h = arr[0].as_f64()? as f32;
        let vt = arr[1].as_f64()? as f32;
        Some([h, vt, h, vt])
    } else {
        None
    }
}

fn parse_ui_text_align(s: &str) -> UiTextAlign {
    match s.trim().to_ascii_lowercase().as_str() {
        "center" | "middle" => UiTextAlign::Center,
        "right" | "end" => UiTextAlign::Right,
        _ => UiTextAlign::Left,
    }
}

fn parse_ui_anchor(s: &str) -> UiAnchor {
    match s.to_ascii_lowercase().as_str() {
        "top_center" | "topcenter" => UiAnchor::TopCenter,
        "top_right" | "topright" => UiAnchor::TopRight,
        "center_left" | "centerleft" => UiAnchor::CenterLeft,
        "center" => UiAnchor::Center,
        "center_right" | "centerright" => UiAnchor::CenterRight,
        "bottom_left" | "bottomleft" => UiAnchor::BottomLeft,
        "bottom_center" | "bottomcenter" => UiAnchor::BottomCenter,
        "bottom_right" | "bottomright" => UiAnchor::BottomRight,
        _ => UiAnchor::TopLeft,
    }
}

fn apply_entity_patch(world: &EngineWorld, data: &mut EntityData, args: &Value) -> Result<(), String> {
    if let Some(name) = args
        .get("new_name")
        .or_else(|| args.get("name"))
        .and_then(|v| v.as_str())
    {
        if data.id == 0 || args.get("new_name").is_some() {
            data.name = name.to_string();
        }
    }
    if let Some(tag) = args.get("tag").and_then(|v| v.as_str()) {
        data.tag = tag.to_string();
    }
    if let Some(active) = args.get("active").and_then(|v| v.as_bool()) {
        data.active = active;
    }
    if let Some(persistent) = args.get("persistent").and_then(|v| v.as_bool()) {
        data.persistent = persistent;
    }
    if let Some(parent_val) = args.get("parent") {
        if parent_val.is_null() {
            data.parent = None;
        } else if let Some(pid) = parent_val.as_u64() {
            data.parent = Some(pid);
        } else if let Some(name) = parent_val.as_str() {
            if name.is_empty() {
                data.parent = None;
            } else {
                let pid = world
                    .find_id_by_name(name)
                    .ok_or_else(|| format!("Parent entity '{name}' not found"))?;
                data.parent = Some(pid);
            }
        } else {
            return Err(String::from(
                "Invalid 'parent': expected integer id, entity name string, or null",
            ));
        }
    }
    if let Some(tr_val) = args.get("transform") {
        if let Some(pos) = tr_val.get("position").and_then(parse_vec3) {
            data.transform.position = pos;
        }
        if let Some(rot) = tr_val.get("rotation_deg").and_then(parse_vec3) {
            data.transform.rotation_deg = rot;
        }
        if let Some(scale) = tr_val.get("scale").and_then(parse_vec3) {
            data.transform.scale = scale;
        }
    }
    if let Some(pos) = args.get("position").and_then(parse_vec3) {
        data.transform.position = pos;
    }
    if let Some(rot) = args.get("rotation_deg").and_then(parse_vec3) {
        data.transform.rotation_deg = rot;
    }
    if let Some(scale) = args.get("scale").and_then(parse_vec3) {
        data.transform.scale = scale;
    }
    if let Some(sp_val) = args.get("sprite") {
        if sp_val.is_null() {
            data.sprite = None;
        } else {
            let mut sp = data.sprite.clone().unwrap_or_default();
            if let Some(size) = sp_val.get("size").and_then(parse_vec2) {
                sp.size = size;
            }
            if let Some(pivot) = sp_val.get("pivot").and_then(parse_vec2) {
                sp.pivot = pivot;
            }
            if let Some(color) = sp_val.get("color").and_then(parse_color) {
                sp.color = color;
            }
            if let Some(layer) = sp_val.get("layer").and_then(|v| v.as_i64()) {
                sp.layer = layer as i32;
            }
            if let Some(tex) = sp_val.get("texture") {
                if tex.is_null() {
                    sp.texture = None;
                } else if let Some(s) = tex.as_str() {
                    sp.texture = if s.trim().is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    };
                }
            }
            if let Some(fx) = sp_val.get("flip_x").and_then(|v| v.as_bool()) {
                sp.flip_x = fx;
            }
            if let Some(fy) = sp_val.get("flip_y").and_then(|v| v.as_bool()) {
                sp.flip_y = fy;
            }
            if let Some(pa) = sp_val.get("pixel_art").and_then(|v| v.as_bool()) {
                sp.pixel_art = pa;
            }
            if let Some(grid) = sp_val.get("sheet_grid").and_then(parse_u32_pair) {
                sp.sheet_grid = grid;
            }
            if let Some(frame) = sp_val.get("frame").and_then(|v| v.as_u64()) {
                sp.frame = frame as u32;
            }
            if let Some(bm) = sp_val.get("blend_mode").and_then(|v| v.as_str()) {
                sp.blend_mode = match bm.to_ascii_lowercase().as_str() {
                    "additive" => BlendMode2D::Additive,
                    _ => BlendMode2D::Alpha,
                };
            }
            if let Some(pf) = sp_val.get("parallax_factor").and_then(parse_vec2) {
                sp.parallax_factor = pf;
            }
            if let Some(us) = sp_val.get("uv_scale").and_then(parse_vec2) {
                sp.uv_scale = us;
            }
            if let Some(uo) = sp_val.get("uv_offset").and_then(parse_vec2) {
                sp.uv_offset = uo;
            }
            if let Some(ys) = sp_val.get("y_sort").and_then(|v| v.as_bool()) {
                sp.y_sort = ys;
            }
            if let Some(yso) = sp_val.get("y_sort_offset").and_then(|v| v.as_f64()) {
                sp.y_sort_offset = yso as f32;
            }
            if let Some(ns) = sp_val.get("nine_slice") {
                sp.nine_slice = if ns.is_null() {
                    None
                } else {
                    parse_padding(Some(ns))
                };
            }
            if let Some(cr) = sp_val.get("clip_rect") {
                sp.clip_rect = if cr.is_null() {
                    None
                } else {
                    parse_color(cr)
                };
            }
            if let Some(sh) = sp_val.get("shader") {
                if sh.is_null() {
                    sp.shader = None;
                } else if let Some(s) = sh.as_str() {
                    sp.shader = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(sp_p) = sp_val.get("shader_params").and_then(parse_color) {
                sp.shader_params = sp_p;
            }
            data.sprite = Some(sp);
        }
    }
    if let Some(p_val) = args.get("particles") {
        if p_val.is_null() {
            data.particles = None;
        } else {
            let mut em = data.particles.clone().unwrap_or_default();
            if let Some(v) = p_val.get("emitting").and_then(|v| v.as_bool()) {
                em.emitting = v;
            }
            if let Some(v) = p_val.get("one_shot").and_then(|v| v.as_bool()) {
                em.one_shot = v;
            }
            if let Some(v) = p_val.get("rate").and_then(|v| v.as_f64()) {
                em.rate = v as f32;
            }
            if let Some(v) = p_val.get("max_particles").and_then(|v| v.as_u64()) {
                em.max_particles = v as u32;
            }
            if let Some(v) = p_val.get("lifetime").and_then(parse_vec2) {
                em.lifetime = v;
            }
            if let Some(v) = p_val.get("speed").and_then(parse_vec2) {
                em.speed = v;
            }
            if let Some(v) = p_val.get("direction_deg").and_then(|v| v.as_f64()) {
                em.direction_deg = v as f32;
            }
            if let Some(v) = p_val.get("spread_deg").and_then(|v| v.as_f64()) {
                em.spread_deg = v as f32;
            }
            if let Some(v) = p_val.get("gravity").and_then(parse_vec2) {
                em.gravity = v;
            }
            if let Some(v) = p_val.get("size_start").and_then(|v| v.as_f64()) {
                em.size_start = v as f32;
            }
            if let Some(v) = p_val.get("size_end").and_then(|v| v.as_f64()) {
                em.size_end = v as f32;
            }
            if let Some(v) = p_val.get("color_start").and_then(parse_color) {
                em.color_start = v;
            }
            if let Some(v) = p_val.get("color_end").and_then(parse_color) {
                em.color_end = v;
            }
            if let Some(v) = p_val.get("layer").and_then(|v| v.as_i64()) {
                em.layer = v as i32;
            }
            if let Some(bm) = p_val.get("blend_mode").and_then(|v| v.as_str()) {
                em.blend_mode = match bm.to_ascii_lowercase().as_str() {
                    "additive" => BlendMode2D::Additive,
                    _ => BlendMode2D::Alpha,
                };
            }
            if let Some(tex) = p_val.get("texture") {
                if tex.is_null() {
                    em.texture = None;
                } else if let Some(s) = tex.as_str() {
                    em.texture = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(v) = p_val.get("pixel_art").and_then(|v| v.as_bool()) {
                em.pixel_art = v;
            }
            if let Some(v) = p_val.get("local_space").and_then(|v| v.as_bool()) {
                em.local_space = v;
            }
            data.particles = Some(em);
        }
    }
    if let Some(anim_val) = args.get("animation") {
        if anim_val.is_null() {
            data.animation = None;
        } else {
            let mut anim = data.animation.clone().unwrap_or_default();
            if let Some(fps) = anim_val.get("fps").and_then(|v| v.as_f64()) {
                anim.fps = fps as f32;
            }
            if let Some(s) = anim_val.get("start_frame").and_then(|v| v.as_u64()) {
                anim.start_frame = s as u32;
            }
            if let Some(e) = anim_val.get("end_frame").and_then(|v| v.as_u64()) {
                anim.end_frame = e as u32;
            }
            if let Some(l) = anim_val.get("looping").and_then(|v| v.as_bool()) {
                anim.looping = l;
            }
            if let Some(p) = anim_val.get("playing").and_then(|v| v.as_bool()) {
                anim.playing = p;
            }
            if let Some(clips_obj) = anim_val.get("clips").and_then(|v| v.as_object()) {
                for (cname, cval) in clips_obj {
                    if cval.is_null() {
                        anim.clips.remove(cname);
                    } else {
                        let mut clip = anim.clips.get(cname).copied().unwrap_or_default();
                        if let Some(s) = cval.get("start_frame").and_then(|v| v.as_u64()) {
                            clip.start_frame = s as u32;
                        }
                        if let Some(e) = cval.get("end_frame").and_then(|v| v.as_u64()) {
                            clip.end_frame = e as u32;
                        }
                        if let Some(fps) = cval.get("fps").and_then(|v| v.as_f64()) {
                            clip.fps = fps as f32;
                        }
                        if let Some(l) = cval.get("looping").and_then(|v| v.as_bool()) {
                            clip.looping = l;
                        }
                        anim.clips.insert(cname.clone(), clip);
                    }
                }
            }
            if let Some(cc_val) = anim_val.get("current_clip") {
                if cc_val.is_null() {
                    anim.current_clip = None;
                } else if let Some(cc) = cc_val.as_str() {
                    if cc.trim().is_empty() {
                        anim.current_clip = None;
                    } else {
                        anim.current_clip = Some(cc.to_string());
                        if let Some(clip) = anim.clips.get(cc).copied()
                            && anim_val.get("start_frame").is_none()
                            && anim_val.get("end_frame").is_none()
                        {
                            anim.start_frame = clip.start_frame;
                            anim.end_frame = clip.end_frame;
                            anim.fps = clip.fps;
                            anim.looping = clip.looping;
                        }
                    }
                }
            }
            data.animation = Some(anim);
        }
    }
    if let Some(tm_val) = args.get("tilemap") {
        if tm_val.is_null() {
            data.tilemap = None;
        } else {
            let mut tm = data.tilemap.clone().unwrap_or_default();
            if let Some(ts) = tm_val.get("tile_size").and_then(parse_vec2) {
                tm.tile_size = ts;
            }
            if let Some(tset) = tm_val.get("tileset") {
                if tset.is_null() {
                    tm.tileset = None;
                } else if let Some(s) = tset.as_str() {
                    tm.tileset = if s.trim().is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    };
                }
            }
            if let Some(grid) = tm_val.get("sheet_grid").and_then(parse_u32_pair) {
                tm.sheet_grid = grid;
            }
            if let Some(pa) = tm_val.get("pixel_art").and_then(|v| v.as_bool()) {
                tm.pixel_art = pa;
            }
            if let Some(layer) = tm_val.get("layer").and_then(|v| v.as_i64()) {
                tm.layer = layer as i32;
            }
            if let Some(solid) = tm_val.get("solid").and_then(|v| v.as_bool()) {
                tm.solid = solid;
            }
            if let Some(st_arr) = tm_val.get("solid_tiles").and_then(|v| v.as_array()) {
                tm.solid_tiles = st_arr
                    .iter()
                    .filter_map(|x| x.as_u64().map(|u| u as u32))
                    .collect();
            }
            if let Some(tiles_arr) = tm_val.get("tiles").and_then(|v| v.as_array()) {
                for entry in tiles_arr {
                    if let Some(items) = entry.as_array() {
                        if items.len() >= 3 {
                            if let (Some(c), Some(r), Some(tid)) = (
                                items[0].as_i64(),
                                items[1].as_i64(),
                                items[2].as_u64(),
                            ) {
                                tm.tiles.insert((c as i32, r as i32), tid as u32);
                            }
                        }
                    }
                }
            }
            data.tilemap = Some(tm);
        }
    }
    if let Some(ui_val) = args.get("ui") {
        if ui_val.is_null() {
            data.ui = None;
        } else {
            let mut ui = data.ui.clone().unwrap_or_default();
            if let Some(anc) = ui_val.get("anchor").and_then(|v| v.as_str()) {
                ui.anchor = parse_ui_anchor(anc);
            }
            if let Some(off) = ui_val.get("offset").and_then(parse_vec2) {
                ui.offset = off;
            }
            if let Some(sz) = ui_val.get("size").and_then(parse_vec2) {
                ui.size = sz;
            }
            if let Some(layer) = ui_val.get("layer").and_then(|v| v.as_i64()) {
                ui.layer = layer as i32;
            }
            if let Some(vis) = ui_val.get("visible").and_then(|v| v.as_bool()) {
                ui.visible = vis;
            }
            if let Some(sfr) = ui_val.get("show_focus_ring").and_then(|v| v.as_bool()) {
                ui.show_focus_ring = sfr;
            }
            if let Some(fc) = ui_val.get("focus_color") {
                ui.focus_color = if fc.is_null() { None } else { parse_color(fc) };
            }
            let kind_name = ui_val.get("kind").and_then(|v| v.as_str());
            if let Some(kn) = kind_name {
                ui.kind = match kn.to_ascii_lowercase().as_str() {
                    "panel" => UiKind::Panel {
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.82]),
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.45, 0.50, 0.68, 1.0]),
                        border_width: ui_val
                            .get("border_width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(2.0) as f32,
                        corner_radius: ui_val
                            .get("corner_radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                        shadow_color: ui_val.get("shadow_color").and_then(parse_color),
                        shadow_offset: ui_val
                            .get("shadow_offset")
                            .and_then(parse_vec2)
                            .unwrap_or([0.0, 2.0]),
                    },
                    "progress_bar" | "progressbar" => UiKind::ProgressBar {
                        value: ui_val.get("value").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
                        max: ui_val.get("max").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
                        fill_color: ui_val
                            .get("fill_color")
                            .and_then(parse_color)
                            .unwrap_or([0.28, 0.85, 0.42, 1.0]),
                        bg_color: ui_val
                            .get("bg_color")
                            .and_then(parse_color)
                            .unwrap_or([0.16, 0.18, 0.24, 0.92]),
                    },
                    "button" => UiKind::Button {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Button")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([0.28, 0.24, 0.56, 1.0]),
                        hover_color: ui_val
                            .get("hover_color")
                            .and_then(parse_color)
                            .unwrap_or([0.40, 0.34, 0.78, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("ui_click")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                        corner_radius: ui_val
                            .get("corner_radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.0; 4]),
                        border_width: ui_val
                            .get("border_width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        pressed_color: ui_val.get("pressed_color").and_then(parse_color),
                    },
                    "image" => UiKind::Image {
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        sheet_grid: ui_val
                            .get("sheet_grid")
                            .and_then(parse_u32_pair)
                            .unwrap_or([1, 1]),
                        frame: ui_val
                            .get("frame")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u32,
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                    },
                    "hbox" => UiKind::HBox {
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0) as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                    },
                    "vbox" => UiKind::VBox {
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0) as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                    },
                    "margin" => UiKind::Margin {
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([12.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                    },
                    "scroll" | "scroll_container" | "scrollcontainer" => UiKind::ScrollContainer {
                        scroll_y: ui_val.get("scroll_y").and_then(|v| v.as_f64()).unwrap_or(0.0)
                            as f32,
                        content_height: ui_val
                            .get("content_height")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(360.0) as f32,
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0)
                            as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.65]),
                    },
                    "grid" | "grid_container" | "gridcontainer" => UiKind::GridContainer {
                        columns: ui_val
                            .get("columns")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(2) as u32,
                        spacing: [8.0, 8.0],
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.65]),
                    },
                    "slider" => UiKind::Slider {
                        value: ui_val.get("value").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                        min: ui_val.get("min").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        max: ui_val.get("max").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        track_color: ui_val
                            .get("track_color")
                            .and_then(parse_color)
                            .unwrap_or([0.22, 0.25, 0.30, 0.95]),
                        fill_color: ui_val
                            .get("fill_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.65, 0.95, 1.0]),
                        knob_color: ui_val
                            .get("knob_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("slider_changed")
                            .to_string(),
                    },
                    "toggle" => UiKind::Toggle {
                        checked: ui_val
                            .get("checked")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        label: ui_val
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Option")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        box_color: ui_val
                            .get("box_color")
                            .and_then(parse_color)
                            .unwrap_or([0.22, 0.25, 0.30, 0.95]),
                        check_color: ui_val
                            .get("check_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.85, 0.45, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("toggle_changed")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                    },
                    "text_input" | "textinput" => UiKind::TextInput {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        placeholder: ui_val
                            .get("placeholder")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Type here...")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        bg_color: ui_val
                            .get("bg_color")
                            .and_then(parse_color)
                            .unwrap_or([0.14, 0.16, 0.20, 0.95]),
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.65, 0.95, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("input_submit")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        max_len: ui_val
                            .get("max_len")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(128) as u32,
                    },
                    _ => UiKind::Label {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Label")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        align: ui_val
                            .get("align")
                            .and_then(|v| v.as_str())
                            .map(parse_ui_text_align)
                            .unwrap_or(UiTextAlign::Left),
                        wrap: ui_val
                            .get("wrap")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        visible_chars: ui_val
                            .get("visible_chars")
                            .and_then(|v| v.as_u64())
                            .map(|n| n as u32),
                        shadow_color: ui_val.get("shadow_color").and_then(parse_color),
                        shadow_offset: ui_val
                            .get("shadow_offset")
                            .and_then(parse_vec2)
                            .unwrap_or([0.0, 0.0]),
                    },
                };
            } else {
                match &mut ui.kind {
                    UiKind::Label {
                        text,
                        font_size,
                        color,
                        font,
                        align,
                        wrap,
                        visible_chars,
                        shadow_color,
                        shadow_offset,
                    } => {
                        if let Some(t) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = t.to_string();
                        }
                        if let Some(fsz) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = fsz as f32;
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(fval) = ui_val.get("font") {
                            *font = fval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(a) = ui_val.get("align").and_then(|v| v.as_str()) {
                            *align = parse_ui_text_align(a);
                        }
                        if let Some(w) = ui_val.get("wrap").and_then(|v| v.as_bool()) {
                            *wrap = w;
                        }
                        if let Some(vc) = ui_val.get("visible_chars") {
                            *visible_chars = if vc.is_null() {
                                None
                            } else {
                                vc.as_u64().map(|n| n as u32)
                            };
                        }
                        if let Some(sc) = ui_val.get("shadow_color") {
                            *shadow_color = if sc.is_null() { None } else { parse_color(sc) };
                        }
                        if let Some(so) = ui_val.get("shadow_offset").and_then(parse_vec2) {
                            *shadow_offset = so;
                        }
                    }
                    UiKind::ProgressBar {
                        value,
                        max,
                        fill_color,
                        bg_color,
                    } => {
                        if let Some(v) = ui_val.get("value").and_then(|v| v.as_f64()) {
                            *value = v as f32;
                        }
                        if let Some(m) = ui_val.get("max").and_then(|v| v.as_f64()) {
                            *max = m as f32;
                        }
                        if let Some(c) = ui_val.get("fill_color").and_then(parse_color) {
                            *fill_color = c;
                        }
                        if let Some(c) = ui_val.get("bg_color").and_then(parse_color) {
                            *bg_color = c;
                        }
                    }
                    UiKind::Panel {
                        color,
                        border_color,
                        border_width,
                        corner_radius,
                        texture,
                        pixel_art,
                        nine_slice,
                        shadow_color,
                        shadow_offset,
                    } => {
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(bw) = ui_val.get("border_width").and_then(|v| v.as_f64()) {
                            *border_width = bw as f32;
                        }
                        if let Some(cr) = ui_val.get("corner_radius").and_then(|v| v.as_f64()) {
                            *corner_radius = cr as f32;
                        }
                        if let Some(tval) = ui_val.get("texture") {
                            *texture = tval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                        if let Some(sc) = ui_val.get("shadow_color") {
                            *shadow_color = if sc.is_null() { None } else { parse_color(sc) };
                        }
                        if let Some(so) = ui_val.get("shadow_offset").and_then(parse_vec2) {
                            *shadow_offset = so;
                        }
                    }
                    UiKind::Button {
                        text,
                        font_size,
                        color,
                        hover_color,
                        text_color,
                        event,
                        font,
                        texture,
                        pixel_art,
                        nine_slice,
                        corner_radius,
                        border_color,
                        border_width,
                        pressed_color,
                    } => {
                        if let Some(t) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = t.to_string();
                        }
                        if let Some(fsz) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = fsz as f32;
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(c) = ui_val.get("hover_color").and_then(parse_color) {
                            *hover_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                        if let Some(fval) = ui_val.get("font") {
                            *font = fval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(tval) = ui_val.get("texture") {
                            *texture = tval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                        if let Some(cr) = ui_val.get("corner_radius").and_then(|v| v.as_f64()) {
                            *corner_radius = cr as f32;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(bw) = ui_val.get("border_width").and_then(|v| v.as_f64()) {
                            *border_width = bw as f32;
                        }
                        if let Some(pc) = ui_val.get("pressed_color") {
                            *pressed_color = if pc.is_null() { None } else { parse_color(pc) };
                        }
                    }
                    UiKind::Image {
                        texture,
                        color,
                        pixel_art,
                        sheet_grid,
                        frame,
                        nine_slice,
                    } => {
                        if let Some(t) = ui_val.get("texture").and_then(|v| v.as_str()) {
                            *texture = t.to_string();
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(sg) = ui_val.get("sheet_grid").and_then(parse_u32_pair) {
                            *sheet_grid = sg;
                        }
                        if let Some(fr) = ui_val.get("frame").and_then(|v| v.as_u64()) {
                            *frame = fr as u32;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                    }
                    UiKind::HBox {
                        spacing,
                        padding,
                        bg_color,
                    }
                    | UiKind::VBox {
                        spacing,
                        padding,
                        bg_color,
                    } => {
                        if let Some(s) = ui_val.get("spacing").and_then(|v| v.as_f64()) {
                            *spacing = s as f32;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::Margin { padding, bg_color } => {
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::ScrollContainer {
                        scroll_y,
                        content_height,
                        spacing,
                        padding,
                        bg_color,
                    } => {
                        if let Some(v) = ui_val.get("scroll_y").and_then(|v| v.as_f64()) {
                            *scroll_y = v as f32;
                        }
                        if let Some(v) = ui_val.get("content_height").and_then(|v| v.as_f64()) {
                            *content_height = v as f32;
                        }
                        if let Some(s) = ui_val.get("spacing").and_then(|v| v.as_f64()) {
                            *spacing = s as f32;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::GridContainer {
                        columns,
                        padding,
                        bg_color,
                        ..
                    } => {
                        if let Some(col) = ui_val.get("columns").and_then(|v| v.as_u64()) {
                            *columns = col.max(1) as u32;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::Slider {
                        value,
                        min,
                        max,
                        track_color,
                        fill_color,
                        knob_color,
                        event,
                    } => {
                        if let Some(v) = ui_val.get("value").and_then(|v| v.as_f64()) {
                            *value = v as f32;
                        }
                        if let Some(v) = ui_val.get("min").and_then(|v| v.as_f64()) {
                            *min = v as f32;
                        }
                        if let Some(v) = ui_val.get("max").and_then(|v| v.as_f64()) {
                            *max = v as f32;
                        }
                        if let Some(c) = ui_val.get("track_color").and_then(parse_color) {
                            *track_color = c;
                        }
                        if let Some(c) = ui_val.get("fill_color").and_then(parse_color) {
                            *fill_color = c;
                        }
                        if let Some(c) = ui_val.get("knob_color").and_then(parse_color) {
                            *knob_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                    }
                    UiKind::Toggle {
                        checked,
                        label,
                        font_size,
                        box_color,
                        check_color,
                        text_color,
                        event,
                        ..
                    } => {
                        if let Some(b) = ui_val.get("checked").and_then(|v| v.as_bool()) {
                            *checked = b;
                        }
                        if let Some(s) = ui_val.get("label").and_then(|v| v.as_str()) {
                            *label = s.to_string();
                        }
                        if let Some(v) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = v as f32;
                        }
                        if let Some(c) = ui_val.get("box_color").and_then(parse_color) {
                            *box_color = c;
                        }
                        if let Some(c) = ui_val.get("check_color").and_then(parse_color) {
                            *check_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                    }
                    UiKind::TextInput {
                        text,
                        placeholder,
                        font_size,
                        bg_color,
                        border_color,
                        text_color,
                        event,
                        max_len,
                        ..
                    } => {
                        if let Some(s) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = s.to_string();
                        }
                        if let Some(s) = ui_val.get("placeholder").and_then(|v| v.as_str()) {
                            *placeholder = s.to_string();
                        }
                        if let Some(v) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = v as f32;
                        }
                        if let Some(c) = ui_val.get("bg_color").and_then(parse_color) {
                            *bg_color = c;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                        if let Some(m) = ui_val.get("max_len").and_then(|v| v.as_u64()) {
                            *max_len = m.max(1) as u32;
                        }
                    }
                }
            }
            data.ui = Some(ui);
        }
    }
    if let Some(m_val) = args.get("mesh") {
        if m_val.is_null() {
            data.mesh = None;
        } else {
            let mut m = data.mesh.clone().unwrap_or_default();
            if let Some(kind_str) = m_val.get("kind").and_then(|v| v.as_str()) {
                m.kind = match kind_str.to_ascii_lowercase().as_str() {
                    "plane" => MeshKind::Plane,
                    "pyramid" => MeshKind::Pyramid,
                    _ => MeshKind::Cube,
                };
            }
            if let Some(color) = m_val.get("color").and_then(parse_color) {
                m.color = color;
            }
            if let Some(unlit) = m_val.get("unlit").and_then(|v| v.as_bool()) {
                m.unlit = unlit;
            }
            data.mesh = Some(m);
        }
    }
    if let Some(v_val) = args.get("velocity") {
        if v_val.is_null() {
            data.velocity = None;
        } else {
            let mut vel = data.velocity.unwrap_or_default();
            if let Some(lin) = v_val.get("linear").and_then(parse_vec3) {
                vel.linear = lin;
            }
            if let Some(ang) = v_val.get("angular_deg").and_then(parse_vec3) {
                vel.angular_deg = ang;
            }
            data.velocity = Some(vel);
        }
    }
    if let Some(c_val) = args.get("collider2d") {
        if c_val.is_null() {
            data.collider2d = None;
        } else {
            let mut col = data.collider2d.unwrap_or_default();
            if let Some(sh) = c_val.get("shape").and_then(|v| v.as_str()) {
                if sh.eq_ignore_ascii_case("circle") {
                    let r = c_val
                        .get("radius")
                        .and_then(|v| v.as_f64())
                        .map(|v| v as f32)
                        .unwrap_or_else(|| col.half_extents[0].max(col.half_extents[1]));
                    col.shape = ColliderShape2D::Circle { radius: r.max(0.5) };
                } else {
                    col.shape = ColliderShape2D::Box;
                }
            } else if let Some(r) = c_val.get("radius").and_then(|v| v.as_f64()) {
                col.shape = ColliderShape2D::Circle {
                    radius: (r as f32).max(0.5),
                };
            }
            if let Some(ext) = c_val.get("half_extents").and_then(parse_vec2) {
                col.half_extents = ext;
            }
            if let Some(off) = c_val.get("offset").and_then(parse_vec2) {
                col.offset = off;
            }
            if let Some(is_static) = c_val.get("is_static").and_then(|v| v.as_bool()) {
                col.is_static = is_static;
            }
            if let Some(is_trigger) = c_val.get("is_trigger").and_then(|v| v.as_bool()) {
                col.is_trigger = is_trigger;
            }
            if let Some(is_one_way) = c_val.get("is_one_way").and_then(|v| v.as_bool()) {
                col.is_one_way = is_one_way;
            }
            if let Some(ccd) = c_val.get("ccd").and_then(|v| v.as_bool()) {
                col.ccd = ccd;
            }
            if let Some(rest) = c_val.get("restitution").and_then(|v| v.as_f64()) {
                col.restitution = rest as f32;
            }
            if let Some(layer) = c_val.get("layer").and_then(|v| v.as_u64()) {
                col.layer = layer as u32;
            }
            if let Some(mask) = c_val.get("mask").and_then(|v| v.as_u64()) {
                col.mask = mask as u32;
            }
            data.collider2d = Some(col);
        }
    }
    if let Some(rb_val) = args.get("rigidbody2d") {
        if rb_val.is_null() {
            data.rigidbody2d = None;
        } else {
            let mut rb = data.rigidbody2d.unwrap_or_else(RigidBody2D::default);
            if let Some(gs) = rb_val.get("gravity_scale").and_then(|v| v.as_f64()) {
                rb.gravity_scale = gs as f32;
            }
            if let Some(drag) = rb_val.get("drag").and_then(|v| v.as_f64()) {
                rb.drag = drag as f32;
            }
            if let Some(ms) = rb_val.get("max_speed").and_then(|v| v.as_f64()) {
                rb.max_speed = ms as f32;
            }
            if let Some(mass) = rb_val.get("mass").and_then(|v| v.as_f64()) {
                rb.mass = (mass as f32).max(0.01);
            }
            if let Some(fric) = rb_val.get("friction").and_then(|v| v.as_f64()) {
                rb.friction = (fric as f32).max(0.0);
            }
            data.rigidbody2d = Some(rb);
        }
    }
    if let Some(cam_val) = args.get("camera") {
        if cam_val.is_null() {
            data.camera = None;
        } else {
            let mut cam = data.camera.clone().unwrap_or_default();
            if let Some(active) = cam_val.get("active").and_then(|v| v.as_bool()) {
                cam.active = active;
            }
            if let Some(clear) = cam_val.get("clear_color").and_then(parse_color) {
                cam.clear_color = clear;
            }
            if let Some(ft) = cam_val.get("follow_target") {
                if ft.is_null() {
                    cam.follow_target = None;
                } else if let Some(s) = ft.as_str() {
                    cam.follow_target = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(fs) = cam_val.get("follow_smooth").and_then(|v| v.as_f64()) {
                cam.follow_smooth = (fs as f32).max(0.0);
            }
            if let Some(bmin) = cam_val.get("bounds_min") {
                cam.bounds_min = if bmin.is_null() { None } else { parse_vec2(bmin) };
            }
            if let Some(bmax) = cam_val.get("bounds_max") {
                cam.bounds_max = if bmax.is_null() { None } else { parse_vec2(bmax) };
            }
            if let Some(vw) = cam_val.get("virtual_width") {
                cam.virtual_width = if vw.is_null() {
                    None
                } else {
                    vw.as_f64().map(|v| (v as f32).max(1.0))
                };
            }
            if let Some(vh) = cam_val.get("virtual_height") {
                cam.virtual_height = if vh.is_null() {
                    None
                } else {
                    vh.as_f64().map(|v| (v as f32).max(1.0))
                };
            }
            if let Some(am) = cam_val.get("aspect_mode").and_then(|v| v.as_str()) {
                cam.aspect_mode = match am.to_ascii_lowercase().as_str() {
                    "fit" => flopr_core::CameraAspectMode::Fit,
                    "cover" => flopr_core::CameraAspectMode::Cover,
                    _ => flopr_core::CameraAspectMode::Expand,
                };
            }
            if let Some(mode_str) = cam_val.get("mode").and_then(|v| v.as_str()) {
                if mode_str.eq_ignore_ascii_case("3d")
                    || mode_str.eq_ignore_ascii_case("perspective3d")
                {
                    let fov = cam_val
                        .get("fov_deg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(55.0) as f32;
                    let target = cam_val
                        .get("target")
                        .and_then(parse_vec3)
                        .unwrap_or([0.0, 0.0, 0.0]);
                    cam.mode = flopr_core::CameraMode::Perspective3D {
                        fov_deg: fov,
                        target,
                    };
                } else {
                    let zoom = cam_val
                        .get("zoom")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0) as f32;
                    cam.mode = flopr_core::CameraMode::Ortho2D { zoom };
                }
            }
            data.camera = Some(cam);
        }
    }
    if let Some(l_val) = args.get("light2d") {
        if l_val.is_null() {
            data.light2d = None;
        } else {
            let mut l = data.light2d.clone().unwrap_or_else(PointLight2D::default);
            if let Some(col) = l_val.get("color").and_then(parse_vec3) {
                l.color = col;
            }
            if let Some(int) = l_val.get("intensity").and_then(|v| v.as_f64()) {
                l.intensity = int.max(0.0) as f32;
            }
            if let Some(rad) = l_val.get("radius").and_then(|v| v.as_f64()) {
                l.radius = rad.max(1.0) as f32;
            }
            if let Some(en) = l_val.get("enabled").and_then(|v| v.as_bool()) {
                l.enabled = en;
            }
            data.light2d = Some(l);
        }
    }
    if let Some(ap_val) = args.get("anim_player") {
        if ap_val.is_null() {
            data.anim_player = None;
        } else {
            let mut ap = data
                .anim_player
                .clone()
                .unwrap_or_else(AnimationPlayer::default);
            if let Some(cc) = ap_val.get("current_clip").and_then(|v| v.as_str()) {
                ap.current_clip = cc.to_string();
            }
            if let Some(pl) = ap_val.get("playing").and_then(|v| v.as_bool()) {
                ap.playing = pl;
            }
            if let Some(sp) = ap_val.get("speed").and_then(|v| v.as_f64()) {
                ap.speed = sp as f32;
            }
            if let Some(clips_val) = ap_val.get("clips")
                && let Ok(parsed) = serde_json::from_value::<
                    BTreeMap<String, flopr_core::AnimClip>,
                >(clips_val.clone())
            {
                ap.clips = parsed;
            }
            data.anim_player = Some(ap);
        }
    }
    if let Some(sc_path) = args.get("script_path") {
        if sc_path.is_null() {
            data.script = None;
        } else if let Some(s) = sc_path.as_str() {
            let params = data
                .script
                .as_ref()
                .map(|existing| existing.params.clone())
                .unwrap_or_default();
            data.script = Some(Script {
                path: s.to_string(),
                params,
            });
        }
    }
    if let Some(params_val) = args.get("script_params") {
        if let Some(obj) = params_val.as_object() {
            let mut sc = data.script.take().unwrap_or(Script {
                path: String::from("scripts/player.rhai"),
                params: BTreeMap::new(),
            });
            for (k, v) in obj {
                if v.is_null() {
                    sc.params.remove(k);
                } else {
                    sc.params.insert(k.clone(), json_to_script_value(v));
                }
            }
            data.script = Some(sc);
        }
    }
    Ok(())
}

fn collect_rel_files(dir: &Path, root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(collect_rel_files(&path, root));
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

pub fn mcp_tool_definitions() -> Value {
    Value::Array(vec![
        json!({
            "name": "get_project_info",
            "description": "Get active project metadata, scene info, gravity, tick, elapsed time, and entity count.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "get_engine_api",
            "description": "Get compact reference of all ECS components, input actions, and Rhai script callbacks/functions.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "open_project",
            "description": "Open an existing Flopr project directory containing project.ron.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "create_project",
            "description": "Create and open a new Flopr project directory with project.ron, scenes/main.ron, scripts/, prefabs/, assets/textures/, assets/audio/.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "name": { "type": "string" },
                    "view_mode": { "type": "string", "enum": ["2d", "3d"] }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "list_files",
            "description": "List scene, script, prefab, texture, and audio files in the current project.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "list_assets",
            "description": "List scenes, scripts, prefabs, textures, and audio in the current project.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "load_scene",
            "description": "Load a scene file (relative to project root or absolute path).",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "save_scene",
            "description": "Save current world entities into the active or specified .ron scene file.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } }
            }
        }),
        json!({
            "name": "save_prefab",
            "description": "Save an existing entity as a reusable .ron prefab template.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "spawn_prefab",
            "description": "Spawn a new entity from a .ron prefab file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "position": { "type": "array", "items": { "type": "number" } },
                    "name": { "type": "string" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "set_view_mode",
            "description": "Switch default scene view mode between 2d and 3d.",
            "inputSchema": {
                "type": "object",
                "properties": { "mode": { "type": "string", "enum": ["2d", "3d"] } },
                "required": ["mode"]
            }
        }),
        json!({
            "name": "query_entities",
            "description": "Query ECS entities and all their components.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name_contains": { "type": "string" },
                    "tag": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "spawn_entity",
            "description": "Spawn a new 2D/3D/UI/TileMap entity with optional components, parent, script_path, and script_params.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "tag": { "type": "string" },
                    "parent": { "type": ["integer", "string", "null"] },
                    "position": { "type": "array", "items": { "type": "number" } },
                    "rotation_deg": { "type": "array", "items": { "type": "number" } },
                    "scale": { "type": "array", "items": { "type": "number" } },
                    "sprite": { "type": "object" },
                    "animation": { "type": "object" },
                    "tilemap": { "type": "object" },
                    "particles": { "type": "object" },
                    "ui": { "type": "object" },
                    "mesh": { "type": "object" },
                    "velocity": { "type": "object" },
                    "collider2d": { "type": "object" },
                    "rigidbody2d": { "type": "object" },
                    "camera": { "type": "object" },
                    "script_path": { "type": "string" },
                    "script_params": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "spawn_entities",
            "description": "Batch spawn multiple entities using the same schema as spawn_entity (parent accepts numeric id or entity name string, including groups created earlier in the same batch), returning { entities: [{ id, name }], count }.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "entities": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["entities"]
            }
        }),
        json!({
            "name": "update_entity",
            "description": "Update an existing entity by id or name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" },
                    "new_name": { "type": "string" },
                    "tag": { "type": "string" },
                    "active": { "type": "boolean" },
                    "parent": { "type": ["integer", "string", "null"] },
                    "position": { "type": "array", "items": { "type": "number" } },
                    "rotation_deg": { "type": "array", "items": { "type": "number" } },
                    "scale": { "type": "array", "items": { "type": "number" } },
                    "sprite": { "type": ["object", "null"] },
                    "animation": { "type": ["object", "null"] },
                    "tilemap": { "type": ["object", "null"] },
                    "particles": { "type": ["object", "null"] },
                    "ui": { "type": ["object", "null"] },
                    "mesh": { "type": ["object", "null"] },
                    "velocity": { "type": ["object", "null"] },
                    "collider2d": { "type": ["object", "null"] },
                    "rigidbody2d": { "type": ["object", "null"] },
                    "camera": { "type": ["object", "null"] },
                    "script_path": { "type": ["string", "null"] },
                    "script_params": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "update_entities",
            "description": "Batch update multiple existing entities by id or name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "updates": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["updates"]
            }
        }),
        json!({
            "name": "set_tiles",
            "description": "Batch paint, clear, or fill_rect tiles on a TileMap2D entity.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" },
                    "tiles": { "type": "array" },
                    "clear": { "type": "array" },
                    "fill_rect": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "despawn_entity",
            "description": "Remove an entity (and its children) from the world by id or name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "read_script",
            "description": "Read a Rhai script file from the project.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "write_script",
            "description": "Validate, write, and hot-reload a Rhai script file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "source": { "type": "string" }
                },
                "required": ["path", "source"]
            }
        }),
        json!({
            "name": "step_simulation",
            "description": "Step scripts, physics, audio commands, and callbacks deterministically for N frames.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "frames": { "type": "integer" },
                    "dt": { "type": "number" }
                }
            }
        }),
        json!({
            "name": "simulate_input",
            "description": "Inject or release virtual keyboard/mouse input for testing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "mouse_button": { "type": "string" },
                    "down": { "type": "boolean" },
                    "mouse_pos": { "type": "array", "items": { "type": "number" } },
                    "mouse_world": { "type": "array", "items": { "type": "number" } },
                    "touch_id": { "type": "integer" },
                    "touch_phase": { "type": "string", "enum": ["start", "move", "end", "cancel"] },
                    "touch_pos": { "type": "array", "items": { "type": "number" } },
                    "clear_all": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "set_play_state",
            "description": "Start or stop Play mode (stop restores pre-play scene snapshot).",
            "inputSchema": {
                "type": "object",
                "properties": { "playing": { "type": "boolean" } },
                "required": ["playing"]
            }
        }),
        json!({
            "name": "get_globals",
            "description": "Read all shared runtime global variables.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "set_global",
            "description": "Set a shared runtime global variable.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "value": {}
                },
                "required": ["key", "value"]
            }
        }),
        json!({
            "name": "export_game",
            "description": "Export a standalone native, WASM web bundle, or Android APK Gradle project folder.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "output_dir": { "type": "string" },
                    "pack_assets": { "type": "boolean" },
                    "target": { "type": "string", "enum": ["native", "wasm", "android"] },
                    "package_id": { "type": "string" },
                    "orientation": { "type": "string", "enum": ["landscape", "portrait", "sensor"] },
                    "build_apk": { "type": "boolean" },
                    "rebuild_native": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "screenshot",
            "description": "Render the current 2D/3D scene + HUD to PNG and return image + saved path.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "show_grid": { "type": "boolean" },
                    "show_colliders": { "type": "boolean" },
                    "show_ui": { "type": "boolean" },
                    "output_path": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "get_logs",
            "description": "Fetch engine and script logs.",
            "inputSchema": {
                "type": "object",
                "properties": { "clear": { "type": "boolean" } }
            }
        }),
        json!({
            "name": "generate_pixel_sprite",
            "description": "Procedurally render a pixel-art sprite or spritesheet to PNG using built-in palettes, color ramps, geometric primitives, dithering, textures, selective outlines, symmetry, and filters, returning sheet_grid for Sprite2D.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "palette": { "type": "string", "enum": ["edg32", "pico8", "db16", "sweetie16", "db32", "gameboy"] },
                    "ramps": { "type": "object" },
                    "ops": { "type": "array" },
                    "frames": { "type": "array" },
                    "columns": { "type": "integer" },
                    "mirror_horizontal": { "type": "boolean" },
                    "mirror_vertical": { "type": "boolean" },
                    "auto_outline": { "type": "string" },
                    "selective_outline": { "type": "object" },
                    "auto_shadow": { "type": "object" },
                    "shift": { "type": "array", "items": { "type": "integer" } },
                    "preview_scale": { "type": "integer" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "generate_art",
            "description": "Procedurally render stylized non-pixel HD 2D art or spritesheets to PNG using 2D SDFs, smooth-union CSG, auto-normals, cel/soft-bevel/metallic shading, surface textures, tinted outlines, and SSAA.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "ssaa": { "type": "integer" },
                    "background": { "type": "string" },
                    "light_dir": { "type": "array", "items": { "type": "number" } },
                    "palette": { "type": "string", "enum": ["fantasy", "pastel", "hollow", "cyberpunk", "cozy", "cel_anime"] },
                    "layers": { "type": "array" },
                    "frames": { "type": "array" },
                    "animation": { "type": "object" },
                    "columns": { "type": "integer" },
                    "post_grain": { "type": "number" },
                    "save_spec": { "type": "boolean" }
                },
                "required": ["path", "layers"]
            }
        }),
        json!({
            "name": "generate_sfx",
            "description": "Procedurally synthesize stereo game sound effects (presets or multi-layer DSP/Modal/FM/Karplus-Strong recipes) to .wav or .sfx.ron, invalidate audio cache, and return audio metrics and ASCII waveform.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "preset": { "description": "Preset name string (e.g. 'laser', 'explosion', 'coin', 'hit', 'footstep', 'sword', 'magic') or preset object" },
                    "style": { "type": "string", "enum": ["modern", "retro"] },
                    "surface": { "type": "string", "enum": ["grass", "stone", "metal", "wood", "dirt", "snow"] },
                    "duration": { "type": "number" },
                    "pitch_hz": { "type": "number" },
                    "intensity": { "type": "number" },
                    "metallic": { "type": "boolean" },
                    "sample_rate": { "type": "integer" },
                    "seed": { "type": "integer" },
                    "variation": { "type": "number" },
                    "variations": { "type": "integer" },
                    "layers": { "type": "array" },
                    "master_fx": { "type": "array" },
                    "normalize_target": { "type": "number" },
                    "soft_limit": { "type": "boolean" },
                    "save_spec": { "type": "boolean" },
                    "play_preview": { "type": "boolean" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "generate_music",
            "description": "Procedurally compose and synthesize seamless looping stereo game music tracks (genre presets or multi-track step-sequencer patterns and drum grids) to .wav or .music.ron, invalidate audio cache, and return metrics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "preset": { "description": "Genre preset string ('chiptune_action', 'chiptune_adventure', 'dungeon_ambient', 'boss_synth', 'cozy_town', 'sci_fi_exploration', 'lo_fi_menu', 'dark_horror') or preset object" },
                    "bpm": { "type": "number" },
                    "root": { "type": "string" },
                    "scale": { "type": "string" },
                    "bars": { "type": "integer" },
                    "energy": { "type": "number" },
                    "steps_per_beat": { "type": "integer" },
                    "beats_per_bar": { "type": "integer" },
                    "swing": { "type": "number" },
                    "sample_rate": { "type": "integer" },
                    "seed": { "type": "integer" },
                    "seamless_loop": { "type": "boolean" },
                    "tracks": { "type": "array" },
                    "sections": { "type": "array" },
                    "arrangement": { "type": "array" },
                    "reverb": { "type": "object" },
                    "delay": { "type": "object" },
                    "master_fx": { "type": "array" },
                    "normalize_target": { "type": "number" },
                    "save_spec": { "type": "boolean" },
                    "play_preview": { "type": "boolean" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "set_scene_settings",
            "description": "Configure scene-wide 2D ambient lighting, post-processing effects (bloom, vignette, chromatic aberration, tint), and 3D ambient/directional light.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "light2d_ambient": { "description": "[r, g, b, a] or null to disable 2D lightmap" },
                    "post_process": {
                        "type": "object",
                        "properties": {
                            "bloom_intensity": { "type": "number" },
                            "bloom_threshold": { "type": "number" },
                            "vignette": { "type": "number" },
                            "chromatic_aberration": { "type": "number" },
                            "tint": { "type": "array", "items": { "type": "number" } }
                        }
                    },
                    "ambient_color": { "type": "array", "items": { "type": "number" } },
                    "light_dir": { "type": "array", "items": { "type": "number" } }
                }
            }
        }),
        json!({
            "name": "set_project_settings",
            "description": "Update project-wide settings in project.ron (default_font, window_size, fullscreen, vsync, ui_reference_size, gravity, input_map, startup, start_scene, name) and persist to disk.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "start_scene": { "type": "string" },
                    "default_font": { "description": "Relative TTF/OTF path, \"system\", or null to clear" },
                    "window_size": { "type": "array", "items": { "type": "integer" } },
                    "fullscreen": { "type": "boolean" },
                    "vsync": { "type": "boolean" },
                    "ui_reference_size": { "type": "array", "items": { "type": "number" } },
                    "gravity": { "type": "array", "items": { "type": "number" } },
                    "input_map": { "type": "object" },
                    "startup": {
                        "type": "object",
                        "properties": {
                            "enabled": { "type": "boolean" },
                            "logo_mode": { "type": "string", "enum": ["engine_logo", "custom_image", "none"] },
                            "custom_logo_path": { "description": "Relative image path or null" },
                            "background_color": { "type": "array", "items": { "type": "number" } },
                            "accent_color": { "type": "array", "items": { "type": "number" } },
                            "show_progress_bar": { "type": "boolean" },
                            "show_title": { "type": "boolean" },
                            "subtitle": { "description": "Optional subtitle or null" },
                            "skippable": { "type": "boolean" },
                            "min_duration": { "type": "number" },
                            "fade_out_secs": { "type": "number" },
                            "scene_transition_overlay": { "type": "boolean" }
                        }
                    }
                }
            }
        }),
    ])
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_spawns_steps_and_queries() {
        let mut rt = EngineRuntime::new_headless();
        let spawn = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Hero",
                "position": [10.0, 20.0, 0.0],
                "velocity": { "linear": [60.0, 0.0, 0.0] },
                "sprite": { "size": [32.0, 32.0], "pixel_art": true, "sheet_grid": [2, 1] }
            }),
            None,
        );
        assert!(spawn.ok);

        let step = rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 60, "dt": 1.0 / 60.0 }),
            None,
        );
        assert!(step.ok);

        let query = rt.execute_tool("query_entities", &json!({ "name_contains": "Hero" }), None);
        assert!(query.ok);
        let x = query.result["entities"][0]["transform"]["position"][0]
            .as_f64()
            .unwrap();
        assert!((x - 70.0).abs() < 0.01);
    }

    #[test]
    fn mcp_api_prefabs_globals_tiles_ui_and_export() {
        let dir = std::env::temp_dir().join("flopr_mcp_test");
        let export_dir = std::env::temp_dir().join("flopr_mcp_export_test");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "TestProj", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let api = rt.execute_tool("get_engine_api", &json!({}), None);
        assert!(api.ok);
        assert!(api.result["rhai"]["ui_functions"].is_array());
        assert!(api.result["rhai"]["audio_functions"].is_array());

        let tm = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Tiles",
                "tilemap": { "tile_size": [32.0, 32.0], "solid": true }
            }),
            None,
        );
        assert!(tm.ok);
        let painted = rt.execute_tool(
            "set_tiles",
            &json!({
                "name": "Tiles",
                "fill_rect": { "x0": 0, "y0": 0, "x1": 2, "y1": 0, "tile": 1 }
            }),
            None,
        );
        assert_eq!(painted.result["tile_count"], 3);

        let hud = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Score",
                "ui": { "anchor": "top_left", "offset": [12.0, 12.0], "kind": "label", "text": "HP: 100" }
            }),
            None,
        );
        assert!(hud.ok);

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Gem",
                "tag": "pickup",
                "position": [12.0, 24.0, 0.0],
                "sprite": { "size": [24.0, 24.0] },
                "collider2d": { "half_extents": [12.0, 12.0], "is_static": true, "is_trigger": true }
            }),
            None,
        );
        assert!(sp.ok);

        let saved = rt.execute_tool(
            "save_prefab",
            &json!({ "name": "Gem", "path": "prefabs/gem.ron" }),
            None,
        );
        assert!(saved.ok);

        let spawned_pf = rt.execute_tool(
            "spawn_prefab",
            &json!({ "path": "prefabs/gem.ron", "position": [100.0, 50.0, 0.0], "name": "Gem2" }),
            None,
        );
        assert!(spawned_pf.ok);

        let assets = rt.execute_tool("list_assets", &json!({}), None);
        assert!(assets.ok);
        assert_eq!(assets.result["prefabs"][0], "prefabs/gem.ron");

        let g_set = rt.execute_tool("set_global", &json!({ "key": "score", "value": 5 }), None);
        assert!(g_set.ok);
        let g_get = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(g_get.result["globals"]["score"], 5);

        let sim = rt.execute_tool(
            "simulate_input",
            &json!({ "mouse_button": "left", "down": true, "mouse_world": [42.0, 84.0] }),
            None,
        );
        assert!(sim.ok);
        assert_eq!(sim.result["injected_mouse"][0], "left");

        let exported = rt.execute_tool(
            "export_game",
            &json!({ "output_dir": export_dir.display().to_string() }),
            None,
        );
        assert!(exported.ok);
        assert!(export_dir.join("project.ron").exists());
        assert!(export_dir.join("scenes/main.ron").exists());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn demo_sandbox_playtest_grounded_jump_and_gem_pickup() {
        let project_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../projects/demo_sandbox");
        let mut rt = EngineRuntime::new_headless();
        rt.open_project(&project_dir).unwrap();
        rt.start_play();

        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 45, "dt": 1.0 / 60.0 }),
            None,
        );
        let pid = rt.world.find_id_by_name("Player").unwrap();
        assert!(rt.world.is_entity_grounded(pid));

        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": true }), None);
        rt.execute_tool(
            "simulate_input",
            &json!({ "key": "space", "down": true }),
            None,
        );
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 2, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool(
            "simulate_input",
            &json!({ "key": "space", "down": false }),
            None,
        );
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 75, "dt": 1.0 / 60.0 }),
            None,
        );

        let globals = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(globals.result["globals"]["score"], 1);
        assert!(rt.world.find_id_by_name("BeaconGem").is_none());

        let lbl_id = rt.world.find_id_by_name("ScoreLabel").unwrap();
        let lbl = rt.world.get_entity_data(lbl_id).unwrap();
        assert!(matches!(
            lbl.ui.unwrap().kind,
            UiKind::Label { text, .. } if text == "SCORE: 1"
        ));

        rt.stop_play();
        assert!(rt.world.find_id_by_name("BeaconGem").is_some());
        let lbl_restored = rt.world.get_entity_data(lbl_id).unwrap();
        assert!(matches!(
            lbl_restored.ui.unwrap().kind,
            UiKind::Label { text, .. } if text == "SCORE: 0"
        ));
    }

    #[test]
    fn export_game_packs_fpk_bundle() {
        let project_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../projects/demo_sandbox");
        let export_dir = std::env::temp_dir().join("flopr_mcp_fpk_export");
        let _ = fs::remove_dir_all(&export_dir);

        let mut rt = EngineRuntime::new_headless();
        rt.open_project(&project_dir).unwrap();
        let res = rt.execute_tool(
            "export_game",
            &json!({
                "output_dir": export_dir.display().to_string(),
                "pack_assets": true
            }),
            None,
        );
        assert!(res.ok);
        assert_eq!(res.result["packed"], true);
        let fpk_path = export_dir.join("game.fpk");
        assert!(fpk_path.is_file());

        let mut packed_world = EngineWorld::new();
        packed_world.open_pack(&fpk_path).unwrap();
        assert!(packed_world.find_id_by_name("Player").is_some());

        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn generate_pixel_sprite_creates_png_and_spritesheet() {
        let dir = std::env::temp_dir().join("flopr_mcp_pixel_sprite_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "PixelTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let res = rt.execute_tool(
            "generate_pixel_sprite",
            &json!({
                "path": "assets/textures/hero.png",
                "width": 16,
                "height": 16,
                "palette": "edg32",
                "ramps": {
                    "skin": { "base": "#38b764", "steps": 4, "hue_shift_deg": 12.0 }
                },
                "ops": [
                    { "op": "shaded_sphere", "cx": 8, "cy": 8, "radius": 5, "ramp": "skin" }
                ],
                "frames": [
                    { "ops": [{ "op": "pixel", "x": 6, "y": 7, "color": "cloud" }] },
                    { "ops": [{ "op": "pixel", "x": 6, "y": 8, "color": "cloud" }] }
                ],
                "auto_outline": "obsidian"
            }),
            None,
        );
        assert!(res.ok);
        assert_eq!(res.result["path"], "assets/textures/hero.png");
        assert_eq!(res.result["sheet_grid"], json!([2, 1]));
        assert_eq!(res.result["width"], 32);
        assert_eq!(res.result["height"], 16);
        assert!(dir.join("assets/textures/hero.png").is_file());

        let scaled = rt.execute_tool(
            "generate_pixel_sprite",
            &json!({
                "path": "assets/textures/gem.png",
                "width": 8,
                "height": 8,
                "palette": "pico8",
                "ops": [{ "op": "circle", "cx": 4, "cy": 4, "radius": 3, "color": "blue" }],
                "preview_scale": 4
            }),
            None,
        );
        assert!(scaled.ok);
        let ppath = scaled.result["preview_path"].as_str().unwrap();
        assert!(PathBuf::from(ppath).is_file());
        let pimg = flopr_pixel::Canvas::from_png(ppath).unwrap();
        assert_eq!(pimg.width(), 32);
        assert_eq!(pimg.height(), 32);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generate_sfx_creates_wav_ron_and_variations() {
        let dir = std::env::temp_dir().join("flopr_mcp_sfx_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "SfxTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let laser = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/laser.wav",
                "preset": "laser",
                "style": "modern",
                "save_spec": true
            }),
            None,
        );
        assert!(laser.ok, "{:?}", laser.error);
        assert!(dir.join("assets/audio/laser.wav").is_file());
        assert!(dir.join("assets/audio/laser.sfx.ron").is_file());
        assert!(laser.result["duration"].as_f64().unwrap() > 0.05);

        let ron_res = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/step.sfx.ron",
                "preset": "footstep",
                "surface": "metal",
                "variation": 0.25
            }),
            None,
        );
        assert!(ron_res.ok, "{:?}", ron_res.error);
        assert!(dir.join("assets/audio/step.sfx.ron").is_file());

        let errs = rt.audio.process_commands(
            rt.world.project_root.as_deref(),
            vec![flopr_core::AudioCommand::PlaySfx {
                path: String::from("assets/audio/step.sfx.ron"),
                volume: 0.8,
                pitch: 1.0,
            }],
        );
        assert!(errs.is_empty(), "{errs:?}");

        let vars = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/hit.wav",
                "preset": "hit",
                "variations": 3,
                "variation": 0.25
            }),
            None,
        );
        assert!(vars.ok, "{:?}", vars.error);
        assert_eq!(vars.result["saved_paths"].as_array().unwrap().len(), 3);
        assert!(dir.join("assets/audio/hit_1.wav").is_file());
        assert!(dir.join("assets/audio/hit_2.wav").is_file());
        assert!(dir.join("assets/audio/hit_3.wav").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generate_music_and_generate_art_create_assets() {
        let dir = std::env::temp_dir().join("flopr_mcp_music_art_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "AssetTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let wav_music = rt.execute_tool(
            "generate_music",
            &json!({
                "path": "assets/audio/town.wav",
                "preset": "cozy_town",
                "bars": 1,
                "sample_rate": 22050,
                "save_spec": true
            }),
            None,
        );
        assert!(wav_music.ok, "{:?}", wav_music.error);
        assert!(dir.join("assets/audio/town.wav").is_file());
        assert!(dir.join("assets/audio/town.music.ron").is_file());
        assert!(wav_music.result["duration"].as_f64().unwrap() > 1.0);

        let ron_music = rt.execute_tool(
            "generate_music",
            &json!({
                "path": "assets/audio/boss.music.ron",
                "preset": "boss_synth",
                "bars": 1,
                "sample_rate": 22050
            }),
            None,
        );
        assert!(ron_music.ok, "{:?}", ron_music.error);
        assert!(dir.join("assets/audio/boss.music.ron").is_file());
        let music_errs = rt.audio.process_commands(
            rt.world.project_root.as_deref(),
            vec![flopr_core::AudioCommand::PlayMusic {
                path: String::from("assets/audio/boss.music.ron"),
                volume: 0.7,
                looping: true,
            }],
        );
        assert!(music_errs.is_empty(), "{music_errs:?}");

        let art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/orb.png",
                "width": 128,
                "height": 128,
                "ssaa": 2,
                "palette": "fantasy",
                "layers": [
                    {
                        "name": "orb",
                        "shape": { "shape": "circle", "cx": 64.0, "cy": 64.0, "r": 40.0 },
                        "fill": { "type": "solid", "color": "emerald" },
                        "shading": { "mode": "cel", "steps": 3, "bevel_px": 40.0 },
                        "outline": { "width": 3.0 }
                    }
                ],
                "frames": [
                    {},
                    { "layer_transforms": { "orb": { "translate": [0.0, -4.0] } } }
                ],
                "save_spec": true
            }),
            None,
        );
        assert!(art.ok, "{:?}", art.error);
        assert!(dir.join("assets/textures/orb.png").is_file());
        assert!(dir.join("assets/textures/orb.art.ron").is_file());
        assert_eq!(art.result["sheet_grid"], json!([2, 1]));
        assert_eq!(art.result["pixel_art"], json!(false));

        let anim_art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/arm_anim.png",
                "width": 128,
                "height": 128,
                "ssaa": 1,
                "palette": "fantasy",
                "layers": [
                    {
                        "name": "arm",
                        "pivot": [64.0, 64.0],
                        "shape": { "shape": "capsule", "ax": 64.0, "ay": 64.0, "bx": 92.0, "by": 64.0, "ra": 8.0 },
                        "fill": { "type": "solid", "color": "cobalt" }
                    },
                    {
                        "name": "sword",
                        "parent": "arm",
                        "shape": { "shape": "circle", "cx": 96.0, "cy": 64.0, "r": 10.0 },
                        "fill": { "type": "solid", "color": "gold" }
                    }
                ],
                "animation": {
                    "frame_count": 4,
                    "loop_cycle": true,
                    "keyframes": [
                        { "t": 0.0, "easing": "ease_in_out", "layer_transforms": { "arm": { "rotate_deg": 0.0 } } },
                        { "t": 0.5, "easing": "ease_in_out", "layer_transforms": { "arm": { "rotate_deg": -60.0 } } }
                    ]
                }
            }),
            None,
        );
        assert!(anim_art.ok, "{:?}", anim_art.error);
        assert_eq!(anim_art.result["sheet_grid"], json!([4, 1]));
        assert_eq!(anim_art.result["frame_count"], json!(4));
        assert!(dir.join("assets/textures/arm_anim.png").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_spawn_update_ui_ref_and_map_globals() {
        let dir = std::env::temp_dir().join("flopr_mcp_batch_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "BatchTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);
        assert_eq!(
            rt.world.project_config.as_ref().unwrap().ui_reference_size,
            [1280.0, 720.0]
        );

        let batch_spawn = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Hero",
                        "position": [0.0, 0.0, 0.0],
                        "sprite": { "size": [32.0, 32.0], "sheet_grid": [4, 1] },
                        "animation": {
                            "current_clip": "idle",
                            "clips": {
                                "idle": { "start_frame": 0, "end_frame": 1, "fps": 4.0, "looping": true },
                                "run": { "start_frame": 2, "end_frame": 3, "fps": 10.0, "looping": true }
                            }
                        }
                    },
                    {
                        "name": "Dialog",
                        "ui": {
                            "kind": "label",
                            "text": "Hello world",
                            "align": "center",
                            "wrap": true,
                            "visible_chars": 5
                        }
                    }
                ]
            }),
            None,
        );
        assert!(batch_spawn.ok);
        assert_eq!(batch_spawn.result["count"], 2);
        assert_eq!(batch_spawn.result["entities"][0]["name"], "Hero");
        assert_eq!(batch_spawn.result["entities"][1]["name"], "Dialog");

        let batch_update = rt.execute_tool(
            "update_entities",
            &json!({
                "updates": [
                    { "name": "Hero", "position": [40.0, 12.0, 0.0] },
                    { "name": "Dialog", "ui": { "align": "right", "visible_chars": null } }
                ]
            }),
            None,
        );
        assert!(batch_update.ok);
        assert_eq!(batch_update.result["count"], 2);

        let hid = rt.world.find_id_by_name("Hero").unwrap();
        let hdata = rt.world.get_entity_data(hid).unwrap();
        assert!((hdata.transform.position[0] - 40.0).abs() < 0.01);
        assert_eq!(hdata.animation.as_ref().unwrap().clips.len(), 2);

        let did = rt.world.find_id_by_name("Dialog").unwrap();
        let ddata = rt.world.get_entity_data(did).unwrap();
        assert!(matches!(
            ddata.ui.unwrap().kind,
            UiKind::Label {
                align: UiTextAlign::Right,
                wrap: true,
                visible_chars: None,
                ..
            }
        ));

        let g = rt.execute_tool(
            "set_global",
            &json!({ "key": "party", "value": { "gold": 50, "members": ["A", "B"] } }),
            None,
        );
        assert!(g.ok);
        let got = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(got.result["globals"]["party"]["gold"], 50);
        assert_eq!(got.result["globals"]["party"]["members"][1], "B");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_game_wasm_target_generates_web_bundle() {
        let dir = std::env::temp_dir().join("flopr_mcp_wasm_export_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "WebGame", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);

        let wasm_dir = dir.join("web_out");
        let exported = rt.execute_tool(
            "export_game",
            &json!({ "output_dir": wasm_dir.display().to_string(), "target": "wasm" }),
            None,
        );
        assert!(exported.ok);
        assert_eq!(exported.result["target"], "wasm");
        assert!(wasm_dir.join("game.fpk").exists());
        assert!(wasm_dir.join("index.html").exists());
        assert!(wasm_dir.join("wasm_loader.js").exists());
        assert!(wasm_dir.join("README_WASM.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block3_mcp_scene_settings_and_extended_entity_patch() {
        let mut rt = EngineRuntime::new_headless();
        let sc_res = rt.execute_tool(
            "set_scene_settings",
            &json!({
                "light2d_ambient": [0.2, 0.25, 0.4, 1.0],
                "post_process": {
                    "bloom_intensity": 0.45,
                    "vignette": 0.3
                }
            }),
            None,
        );
        assert!(sc_res.ok);
        assert!((rt.world.light2d_ambient.unwrap()[2] - 0.4).abs() < 1e-5);
        assert!((rt.world.post_process.bloom_intensity - 0.45).abs() < 1e-5);
        assert!((rt.world.post_process.vignette - 0.3).abs() < 1e-5);

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "HeroFx",
                "persistent": true,
                "sprite": {
                    "size": [48.0, 48.0],
                    "y_sort": true,
                    "shader": "shaders/glow.wgsl",
                    "shader_params": [1.0, 0.5, 0.25, 1.0]
                },
                "camera": {
                    "mode": "ortho2d",
                    "active": true,
                    "zoom": 1.5,
                    "virtual_height": 360.0
                },
                "light2d": {
                    "color": [1.0, 0.9, 0.5],
                    "intensity": 1.8,
                    "radius": 220.0
                },
                "anim_player": {
                    "current_clip": "idle",
                    "playing": true,
                    "speed": 1.25
                }
            }),
            None,
        );
        assert!(sp.ok);
        let id = sp.result["id"].as_u64().unwrap();
        let ent = rt.world.get_entity_data(id).unwrap();
        assert!(ent.persistent);
        let sprite = ent.sprite.unwrap();
        assert!(sprite.y_sort);
        assert_eq!(sprite.shader.as_deref(), Some("shaders/glow.wgsl"));
        assert_eq!(sprite.shader_params, [1.0, 0.5, 0.25, 1.0]);
        let cam = ent.camera.unwrap();
        assert_eq!(cam.virtual_height, Some(360.0));
        let light = ent.light2d.unwrap();
        assert!((light.radius - 220.0).abs() < 1e-4);
        let ap = ent.anim_player.unwrap();
        assert_eq!(ap.current_clip, "idle");
        assert!(ap.playing);
    }

    #[test]
    fn block4_android_export_project_and_touch_simulation() {
        let dir = std::env::temp_dir().join("flopr_mcp_android_export_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "DroidDash", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);

        let touch_start = rt.execute_tool(
            "simulate_input",
            &json!({ "touch_id": 7, "touch_phase": "start", "touch_pos": [150.0, 220.0] }),
            None,
        );
        assert!(touch_start.ok);
        assert_eq!(touch_start.result["touch_count"], 1);
        assert!(rt.world.input.touch_by_id(7).is_some());

        let touch_end = rt.execute_tool(
            "simulate_input",
            &json!({ "touch_id": 7, "touch_phase": "end", "touch_pos": [160.0, 225.0] }),
            None,
        );
        assert!(touch_end.ok);
        assert_eq!(touch_end.result["touch_count"], 0);

        let android_dir = dir.join("android_out");
        let exported = rt.execute_tool(
            "export_game",
            &json!({
                "output_dir": android_dir.display().to_string(),
                "target": "android",
                "package_id": "com.example.droiddash",
                "orientation": "portrait",
                "build_apk": false
            }),
            None,
        );
        assert!(exported.ok);
        assert_eq!(exported.result["target"], "android");
        assert_eq!(exported.result["package_id"], "com.example.droiddash");
        assert_eq!(exported.result["orientation"], "sensorPortrait");
        assert!(android_dir.join("app/src/main/assets/game.fpk").is_file());
        assert!(android_dir.join("app/src/main/AndroidManifest.xml").is_file());
        assert!(android_dir.join("app/build.gradle").is_file());
        assert!(android_dir.join("settings.gradle").is_file());
        assert!(android_dir.join("app/src/main/res/values/strings.xml").is_file());
        assert!(android_dir.join("app/src/main/res/mipmap-xxxhdpi/ic_launcher.png").is_file());
        assert!(android_dir.join("build_android.ps1").is_file());
        assert!(android_dir.join("README_ANDROID.txt").is_file());

        let manifest = fs::read_to_string(android_dir.join("app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("sensorPortrait"));
        assert!(manifest.contains("flopr_player"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parent_by_name_in_spawn_and_update() {
        let mut rt = EngineRuntime::new_headless();

        let batch = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    { "name": "Rooms", "tag": "group" },
                    { "name": "Room0", "parent": "Rooms", "sprite": { "size": [32.0, 32.0] } }
                ]
            }),
            None,
        );
        assert!(batch.ok, "batch failed: {:?}", batch.error);
        let rooms_id = batch.result["entities"][0]["id"].as_u64().unwrap();
        let room0_id = batch.result["entities"][1]["id"].as_u64().unwrap();
        let room0 = rt.world.get_entity_data(room0_id).unwrap();
        assert_eq!(room0.parent, Some(rooms_id));

        let extra_group = rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Characters", "tag": "group" }),
            None,
        );
        assert!(extra_group.ok);
        let chars_id = extra_group.result["id"].as_u64().unwrap();

        let reparent = rt.execute_tool(
            "update_entity",
            &json!({ "name": "Room0", "parent": "Characters" }),
            None,
        );
        assert!(reparent.ok, "reparent failed: {:?}", reparent.error);
        assert_eq!(
            rt.world.get_entity_data(room0_id).unwrap().parent,
            Some(chars_id)
        );

        let unparent = rt.execute_tool(
            "update_entity",
            &json!({ "name": "Room0", "parent": null }),
            None,
        );
        assert!(unparent.ok);
        assert_eq!(rt.world.get_entity_data(room0_id).unwrap().parent, None);

        let missing = rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Orphan", "parent": "DoesNotExist" }),
            None,
        );
        assert!(!missing.ok);
    }

    #[test]
    fn set_project_settings_and_new_fields_roundtrip() {
        let dir = std::env::temp_dir().join("flopr_mcp_project_settings_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "SettingsTest", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);

        let updated = rt.execute_tool(
            "set_project_settings",
            &json!({
                "default_font": "assets/fonts/ui.ttf",
                "window_size": [1600, 900],
                "fullscreen": true,
                "vsync": false,
                "ui_reference_size": [1920.0, 1080.0],
                "gravity": [0.0, 0.0],
                "startup": {
                    "enabled": true,
                    "logo_mode": "custom_image",
                    "custom_logo_path": "assets/textures/splash.png",
                    "min_duration": 0.4,
                    "scene_transition_overlay": false
                }
            }),
            None,
        );
        assert!(updated.ok, "set_project_settings failed: {:?}", updated.error);

        let mut rt2 = EngineRuntime::new_headless();
        rt2.open_project(&dir).unwrap();
        let cfg = rt2.world.project_config.as_ref().unwrap();
        assert_eq!(cfg.default_font.as_deref(), Some("assets/fonts/ui.ttf"));
        assert_eq!(cfg.window_size, [1600, 900]);
        assert!(cfg.fullscreen);
        assert!(!cfg.vsync);
        assert_eq!(cfg.ui_reference_size, [1920.0, 1080.0]);
        assert_eq!(cfg.gravity, [0.0, 0.0]);
        assert_eq!(
            cfg.startup.logo_mode,
            flopr_core::StartupLogoMode::CustomImage
        );
        assert_eq!(
            cfg.startup.custom_logo_path.as_deref(),
            Some("assets/textures/splash.png")
        );
        assert_eq!(cfg.startup.min_duration, 0.4);
        assert!(!cfg.startup.scene_transition_overlay);

        let sp = rt2.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Prop",
                        "sprite": { "size": [32.0, 64.0], "pivot": [0.5, 0.0], "y_sort": true, "y_sort_offset": -4.0 }
                    },
                    {
                        "name": "Cam",
                        "camera": { "mode": "ortho2d", "virtual_width": 640.0, "virtual_height": 360.0, "aspect_mode": "fit" }
                    },
                    {
                        "name": "Card",
                        "ui": { "kind": "panel", "show_focus_ring": false, "focus_color": [1.0, 0.0, 0.0, 1.0], "corner_radius": 10.0, "shadow_color": [0.0, 0.0, 0.0, 0.5], "shadow_offset": [3.0, 4.0] }
                    },
                    {
                        "name": "Btn",
                        "ui": { "kind": "button", "pressed_color": [0.1, 0.2, 0.3, 1.0], "border_width": 2.0, "corner_radius": 6.0 }
                    },
                    {
                        "name": "Lbl",
                        "ui": { "kind": "label", "shadow_color": [0.0, 0.0, 0.0, 0.8], "shadow_offset": [1.0, 2.0] }
                    }
                ]
            }),
            None,
        );
        assert!(sp.ok, "spawn failed: {:?}", sp.error);

        let prop = rt2.world.get_entity_data(sp.result["entities"][0]["id"].as_u64().unwrap()).unwrap();
        let ps = prop.sprite.unwrap();
        assert_eq!(ps.pivot, [0.5, 0.0]);
        assert_eq!(ps.y_sort_offset, -4.0);

        let cam = rt2.world.get_entity_data(sp.result["entities"][1]["id"].as_u64().unwrap()).unwrap();
        let cc = cam.camera.unwrap();
        assert_eq!(cc.virtual_width, Some(640.0));
        assert_eq!(cc.aspect_mode, flopr_core::CameraAspectMode::Fit);

        let card = rt2.world.get_entity_data(sp.result["entities"][2]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(!card.show_focus_ring);
        assert_eq!(card.focus_color, Some([1.0, 0.0, 0.0, 1.0]));
        assert!(matches!(card.kind, UiKind::Panel { corner_radius, shadow_color, shadow_offset, .. } if (corner_radius - 10.0).abs() < 1e-4 && shadow_color.is_some() && shadow_offset == [3.0, 4.0]));

        let btn = rt2.world.get_entity_data(sp.result["entities"][3]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(matches!(btn.kind, UiKind::Button { corner_radius, border_width, pressed_color, .. } if (corner_radius - 6.0).abs() < 1e-4 && (border_width - 2.0).abs() < 1e-4 && pressed_color.is_some()));

        let lbl = rt2.world.get_entity_data(sp.result["entities"][4]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(matches!(lbl.kind, UiKind::Label { shadow_color, shadow_offset, .. } if shadow_color.is_some() && shadow_offset == [1.0, 2.0]));

        let _ = fs::remove_dir_all(&dir);
    }
}
