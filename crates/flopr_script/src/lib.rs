//! Rhai scripting host with per-tick immutable `SceneSnapshot` reads and deferred `SharedScriptFrame` mutations.

mod api;
mod api3d;
mod api3d_proc;
mod api_cinematics;
mod api_gameplay;
mod convert;
mod module_resolver;
mod snapshot;
mod state;

pub use api::rhai_api_reference;

use api::register_api;
use convert::script_value_to_dynamic;
use flopr_core::{
    AnimationPlayer, Billboard3D, Camera, CameraMode, EngineWorld, EntityMeta, ExtraScripts,
    LogLevel, Mesh3D, Script, ScriptValue, Sprite2D, SpriteAnimation, Transform, Velocity,
};
use module_resolver::{ModuleSourceContext, ProjectModuleResolver};
use rhai::{AST, Dynamic, Engine, Map, Scope};
use snapshot::{SceneSnapshot, TileMapSnapshotCache, collect_snapshots};
use state::{EntityMutation, PendingScriptEvent, SharedScriptFrame, UiMutation};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use std::time::{Duration, SystemTime};

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
struct Instant;

#[cfg(target_arch = "wasm32")]
impl Instant {
    fn now() -> Self {
        Self
    }

    fn duration_since(&self, _earlier: Self) -> Duration {
        Duration::ZERO
    }
}

struct CachedScript {
    ast: AST,
    modified: Option<SystemTime>,
    last_checked: Instant,
    last_error: Option<String>,
}

type ScriptSlotKey = (u64, usize);

pub struct ScriptHost {
    engine: Engine,
    cache: HashMap<PathBuf, CachedScript>,
    scopes: HashMap<ScriptSlotKey, Scope<'static>>,
    started: BTreeSet<ScriptSlotKey>,
    entity_states: Arc<Mutex<HashMap<ScriptSlotKey, Map>>>,
    pending_script_events: Vec<PendingScriptEvent>,
    shared: Arc<Mutex<SharedScriptFrame>>,
    module_ctx: Arc<Mutex<ModuleSourceContext>>,
    tilemap_cache: TileMapSnapshotCache,
}

impl Default for ScriptHost {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptHost {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(SharedScriptFrame::default()));
        let entity_states = Arc::new(Mutex::new(HashMap::new()));
        let module_ctx = Arc::new(Mutex::new(ModuleSourceContext::default()));
        let mut engine = Engine::new();
        engine.set_max_operations(500_000);
        engine.set_max_expr_depths(128, 64);
        engine.set_module_resolver(ProjectModuleResolver::new(Arc::clone(&module_ctx)));

        register_api(&mut engine, Arc::clone(&shared), Arc::clone(&entity_states));
        api3d::register_api_3d(&mut engine, Arc::clone(&shared));
        api3d_proc::register_api_3d_proc(&mut engine, Arc::clone(&shared));
        api_cinematics::register_api_cinematics(&mut engine, Arc::clone(&shared));
        api_gameplay::register_api_gameplay(&mut engine, Arc::clone(&shared));

        Self {
            engine,
            cache: HashMap::new(),
            scopes: HashMap::new(),
            started: BTreeSet::new(),
            entity_states,
            pending_script_events: Vec::new(),
            shared,
            module_ctx,
            tilemap_cache: HashMap::new(),
        }
    }

    pub fn reset_runtime(&mut self) {
        self.scopes.clear();
        self.started.clear();
        self.entity_states.lock().unwrap().clear();
        self.pending_script_events.clear();
        self.tilemap_cache.clear();
    }

    pub fn retain_existing_entities(&mut self, world: &EngineWorld) {
        self.scopes.retain(|&(id, _), _| world.id_to_entity.contains_key(&id));
        self.started.retain(|&(id, _)| world.id_to_entity.contains_key(&id));
        self.entity_states
            .lock()
            .unwrap()
            .retain(|&(id, _), _| world.id_to_entity.contains_key(&id));
        self.pending_script_events.retain(|ev| match ev.target_id {
            Some(id) => world.id_to_entity.contains_key(&id),
            None => true,
        });
    }

    pub fn retain_preserved_entities(&mut self, world: &EngineWorld) {
        let keep = &world.last_preserved_entity_ids;
        self.scopes.retain(|&(id, _), _| keep.contains(&id));
        self.started.retain(|&(id, _)| keep.contains(&id));
        self.entity_states
            .lock()
            .unwrap()
            .retain(|&(id, _), _| keep.contains(&id));
        self.pending_script_events.retain(|ev| match ev.target_id {
            Some(id) => keep.contains(&id),
            None => true,
        });
    }

    /// Advances scripts and world simulation by `dt` seconds.
    ///
    /// INVARIANT: Executes strictly in order `run_update -> step_physics -> dispatch_physics_callbacks`;
    /// scene loads/unloads/transitions execute last so script/physics state stays coherent per tick.
    pub fn step_world(&mut self, world: &mut EngineWorld, dt: f32) {
        self.run_update(world, dt);
        world.step_physics(dt);
        self.dispatch_physics_callbacks(world);

        if let Some(next_scene) = world.pending_scene_load.take() {
            match world.load_scene(&next_scene) {
                Ok(()) => {
                    world.queue_audio(flopr_core::AudioCommand::ResetSpatial3D);
                    self.retain_preserved_entities(world);
                    self.reload_if_changed(world);
                }
                Err(err) => {
                    world.log(
                        LogLevel::Error,
                        "runtime",
                        format!("Failed to load scene {next_scene}: {err}"),
                    );
                }
            }
        }

        let additive = std::mem::take(&mut world.pending_additive_scenes);
        for rel in additive {
            match world.load_scene_additive(&rel) {
                Ok(_) => {
                    self.reload_if_changed(world);
                }
                Err(err) => {
                    world.log(
                        LogLevel::Error,
                        "runtime",
                        format!("Failed to load additive scene {rel}: {err}"),
                    );
                }
            }
        }

        let unloads = std::mem::take(&mut world.pending_scene_unloads);
        for rel in unloads {
            let count = world.unload_scene(&rel);
            if count > 0 {
                self.retain_existing_entities(world);
            }
        }

        if let Some((target, duration, color)) = world.pending_scene_transition.take() {
            world.start_scene_transition(target, duration, color);
        }

        if let Some(next_scene) = world.step_scene_transition(dt) {
            match world.load_scene(&next_scene) {
                Ok(()) => {
                    world.queue_audio(flopr_core::AudioCommand::ResetSpatial3D);
                    self.retain_preserved_entities(world);
                    self.reload_if_changed(world);
                }
                Err(err) => {
                    world.log(
                        LogLevel::Error,
                        "runtime",
                        format!("Failed to load transition scene {next_scene}: {err}"),
                    );
                }
            }
        }

        world.input.begin_frame();
    }

    pub fn invalidate_all(&mut self) {
        self.cache.clear();
        self.scopes.clear();
        self.started.clear();
        self.entity_states.lock().unwrap().clear();
        self.pending_script_events.clear();
        self.module_ctx.lock().unwrap().clear_cache();
        self.tilemap_cache.clear();
    }

    fn sync_module_context(&self, world: &EngineWorld) {
        let mut ctx = self.module_ctx.lock().unwrap();
        ctx.set_sources(&world.project_root, &world.asset_pack);
    }

    fn resolve_script_key(world: &EngineWorld, rel: &str) -> PathBuf {
        if world.asset_pack.is_some() {
            PathBuf::from(flopr_core::normalize_rel_path(rel))
        } else if let Some(root) = &world.project_root {
            root.join(rel)
        } else {
            PathBuf::from(rel)
        }
    }

    pub fn reload_if_changed(&mut self, world: &mut EngineWorld) -> usize {
        self.reload_if_changed_inner(world, None)
    }

    fn reload_if_changed_throttled(&mut self, world: &mut EngineWorld) -> usize {
        self.reload_if_changed_inner(world, Some(Duration::from_millis(500)))
    }

    fn reload_if_changed_inner(
        &mut self,
        world: &mut EngineWorld,
        throttle: Option<Duration>,
    ) -> usize {
        self.sync_module_context(world);
        if world.project_root.is_none() && world.asset_pack.is_none() {
            return 0;
        }
        let mut entries: Vec<(String, PathBuf)> = Vec::new();
        for (sc, extra) in world
            .ecs
            .query::<(Option<&Script>, Option<&ExtraScripts>)>()
            .iter()
        {
            if let Some(s) = sc {
                entries.push((s.path.clone(), Self::resolve_script_key(world, &s.path)));
            }
            if let Some(ex) = extra {
                for s in &ex.0 {
                    entries.push((s.path.clone(), Self::resolve_script_key(world, &s.path)));
                }
            }
        }

        let now = Instant::now();
        let mut reloaded = 0usize;
        for (rel_path, key_path) in entries {
            if let Some(pack) = &world.asset_pack
                && let Some(source) = pack.read_string(&rel_path)
            {
                if self.cache.contains_key(&key_path) {
                    continue;
                }
                match self.engine.compile(&source) {
                    Ok(ast) => {
                        self.cache.insert(
                            key_path.clone(),
                            CachedScript {
                                ast,
                                modified: None,
                                last_checked: now,
                                last_error: None,
                            },
                        );
                        reloaded += 1;
                    }
                    Err(err) => {
                        let msg = format!("Compile error in {rel_path}: {err}");
                        self.cache.insert(
                            key_path,
                            CachedScript {
                                ast: AST::empty(),
                                modified: None,
                                last_checked: now,
                                last_error: Some(msg.clone()),
                            },
                        );
                        world.log(LogLevel::Error, "script", msg);
                    }
                }
                continue;
            }
            if world.project_root.is_none() {
                continue;
            }
            if let Some(min_interval) = throttle
                && let Some(entry) = self.cache.get(&key_path)
                && now.duration_since(entry.last_checked) < min_interval
            {
                continue;
            }
            let modified = fs::metadata(&key_path).and_then(|m| m.modified()).ok();
            let needs_compile = match self.cache.get_mut(&key_path) {
                None => true,
                Some(entry) => {
                    entry.last_checked = now;
                    entry.modified != modified
                }
            };
            if needs_compile {
                match fs::read_to_string(&key_path) {
                    Ok(source) => match self.engine.compile(&source) {
                        Ok(ast) => {
                            self.cache.insert(
                                key_path.clone(),
                                CachedScript {
                                    ast,
                                    modified,
                                    last_checked: now,
                                    last_error: None,
                                },
                            );
                            reloaded += 1;
                            world.log(
                                LogLevel::Info,
                                "script",
                                format!("Compiled script {}", key_path.display()),
                            );
                        }
                        Err(err) => {
                            let msg = format!("Compile error in {}: {}", key_path.display(), err);
                            self.cache.insert(
                                key_path,
                                CachedScript {
                                    ast: AST::empty(),
                                    modified,
                                    last_checked: now,
                                    last_error: Some(msg.clone()),
                                },
                            );
                            world.log(LogLevel::Error, "script", msg);
                        }
                    },
                    Err(err) => {
                        world.log(
                            LogLevel::Error,
                            "script",
                            format!("Cannot read {}: {}", key_path.display(), err),
                        );
                    }
                }
            }
        }
        reloaded
    }

    pub fn run_update(&mut self, world: &mut EngineWorld, dt: f32) {
        if world.project_root.is_none() && world.asset_pack.is_none() {
            return;
        }
        self.reload_if_changed_throttled(world);

        let mut events_this_tick: Vec<PendingScriptEvent> = std::mem::take(&mut world.pending_events)
            .into_iter()
            .map(|(name, data)| PendingScriptEvent {
                target_id: None,
                name,
                data: ScriptValue::String(data),
            })
            .collect();
        events_this_tick.extend(std::mem::take(&mut self.pending_script_events));

        let script_slots = collect_active_script_slots(world);
        let mut snapshot = collect_snapshots(world, &mut self.tilemap_cache);

        for (id, slot, script_path, params) in script_slots {
            let Some(meta_info) = read_entity_frame_info(world, id) else {
                continue;
            };
            let ast = match self.cache.get(&script_path) {
                Some(cached) if cached.last_error.is_none() => cached.ast.clone(),
                _ => continue,
            };

            let slot_key = (id, slot);
            let existing_state = self
                .entity_states
                .lock()
                .unwrap()
                .get(&slot_key)
                .cloned()
                .unwrap_or_default();
            self.populate_frame(
                world,
                &meta_info,
                slot,
                params,
                existing_state,
                dt,
                Arc::clone(&snapshot),
            );

            let scope = self.scopes.entry(slot_key).or_default();

            if !self.started.contains(&slot_key) {
                self.started.insert(slot_key);
                if let Err(err) = self.engine.run_ast_with_scope(scope, &ast) {
                    world.log(
                        LogLevel::Error,
                        "script",
                        format!("Init error ({}#{}): {}", meta_info.name, slot, err),
                    );
                    continue;
                }
                if ast_has_fn(&ast, "on_start", 0) {
                    if let Err(err) = self.engine.call_fn::<()>(scope, &ast, "on_start", ()) {
                        world.log(
                            LogLevel::Error,
                            "script",
                            format!("on_start error ({}#{}): {}", meta_info.name, slot, err),
                        );
                    }
                }
            }

            if ast_has_fn(&ast, "on_event", 2) {
                for ev in &events_this_tick {
                    if ev.target_id.is_some() && ev.target_id != Some(id) {
                        continue;
                    }
                    let dyn_data = script_value_to_dynamic(&ev.data);
                    if let Err(err) = self.engine.call_fn::<()>(
                        scope,
                        &ast,
                        "on_event",
                        (ev.name.clone(), dyn_data),
                    ) {
                        world.log(
                            LogLevel::Error,
                            "script",
                            format!("on_event error ({}#{}): {}", meta_info.name, slot, err),
                        );
                    }
                }
            }

            if ast_has_fn(&ast, "on_update", 1) {
                if let Err(err) = self
                    .engine
                    .call_fn::<()>(scope, &ast, "on_update", (dt as f64,))
                {
                    world.log(
                        LogLevel::Error,
                        "script",
                        format!("on_update error ({}#{}): {}", meta_info.name, slot, err),
                    );
                }
            }

            if self.apply_frame_results(world, id, slot, &snapshot, true) {
                snapshot = collect_snapshots(world, &mut self.tilemap_cache);
            }
        }
    }

    pub fn dispatch_physics_callbacks(&mut self, world: &mut EngineWorld) {
        if world.project_root.is_none() && world.asset_pack.is_none() {
            return;
        }
        self.sync_module_context(world);
        let collisions = world.collision_events.clone();
        let collision_enters = world.collision_enter_events.clone();
        let collision_exits = world.collision_exit_events.clone();
        let triggers = world.trigger_events.clone();
        let trigger_enters = world.trigger_enter_events.clone();
        let trigger_exits = world.trigger_exit_events.clone();

        let mut cache: Option<Arc<SceneSnapshot>> = None;

        for ev in collision_enters {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_enter",
                ev.entity_a,
                ev.entity_b,
                Some((ev.normal, ev.depth)),
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_enter",
                ev.entity_b,
                ev.entity_a,
                Some(([-ev.normal[0], -ev.normal[1]], ev.depth)),
                false,
            );
        }

        for ev in collisions {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision",
                ev.entity_a,
                ev.entity_b,
                Some((ev.normal, ev.depth)),
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision",
                ev.entity_b,
                ev.entity_a,
                Some(([-ev.normal[0], -ev.normal[1]], ev.depth)),
                false,
            );
        }

        for (a, b) in collision_exits {
            self.invoke_physics_cb(world, &mut cache, "on_collision_exit", a, b, None, true);
            self.invoke_physics_cb(world, &mut cache, "on_collision_exit", b, a, None, true);
        }

        for ev in trigger_enters {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_trigger_enter",
                ev.entity_a,
                ev.entity_b,
                None,
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_trigger_enter",
                ev.entity_b,
                ev.entity_a,
                None,
                false,
            );
        }

        for ev in triggers {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_trigger",
                ev.entity_a,
                ev.entity_b,
                None,
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_trigger",
                ev.entity_b,
                ev.entity_a,
                None,
                false,
            );
        }

        for (a, b) in trigger_exits {
            self.invoke_physics_cb(world, &mut cache, "on_trigger_exit", a, b, None, true);
            self.invoke_physics_cb(world, &mut cache, "on_trigger_exit", b, a, None, true);
        }

        let cols_3d = world.collision_events_3d.clone();
        let col_enters_3d = world.collision_enter_events_3d.clone();
        let col_exits_3d = world.collision_exit_events_3d.clone();
        let trigs_3d = world.trigger_events_3d.clone();
        let trig_enters_3d = world.trigger_enter_events_3d.clone();
        let trig_exits_3d = world.trigger_exit_events_3d.clone();

        for ev in col_enters_3d {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_enter_3d",
                ev.entity_a,
                ev.entity_b,
                Some(([ev.normal[0], ev.normal[1]], ev.depth)),
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_enter_3d",
                ev.entity_b,
                ev.entity_a,
                Some(([-ev.normal[0], -ev.normal[1]], ev.depth)),
                false,
            );
        }
        for ev in cols_3d {
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_3d",
                ev.entity_a,
                ev.entity_b,
                Some(([ev.normal[0], ev.normal[1]], ev.depth)),
                false,
            );
            self.invoke_physics_cb(
                world,
                &mut cache,
                "on_collision_3d",
                ev.entity_b,
                ev.entity_a,
                Some(([-ev.normal[0], -ev.normal[1]], ev.depth)),
                false,
            );
        }
        for (a, b) in col_exits_3d {
            self.invoke_physics_cb(world, &mut cache, "on_collision_exit_3d", a, b, None, true);
            self.invoke_physics_cb(world, &mut cache, "on_collision_exit_3d", b, a, None, true);
        }
        for ev in trig_enters_3d {
            self.invoke_physics_cb(world, &mut cache, "on_trigger_enter_3d", ev.entity_a, ev.entity_b, None, false);
            self.invoke_physics_cb(world, &mut cache, "on_trigger_enter_3d", ev.entity_b, ev.entity_a, None, false);
        }
        for ev in trigs_3d {
            self.invoke_physics_cb(world, &mut cache, "on_trigger_3d", ev.entity_a, ev.entity_b, None, false);
            self.invoke_physics_cb(world, &mut cache, "on_trigger_3d", ev.entity_b, ev.entity_a, None, false);
        }
        for (a, b) in trig_exits_3d {
            self.invoke_physics_cb(world, &mut cache, "on_trigger_exit_3d", a, b, None, true);
            self.invoke_physics_cb(world, &mut cache, "on_trigger_exit_3d", b, a, None, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn invoke_physics_cb(
        &mut self,
        world: &mut EngineWorld,
        cache: &mut Option<Arc<SceneSnapshot>>,
        fn_name: &str,
        self_id: u64,
        other_id: u64,
        hit_info: Option<([f32; 2], f32)>,
        allow_missing_other: bool,
    ) {
        let Some(meta_info) = read_entity_frame_info(world, self_id) else {
            return;
        };
        let other_meta = read_entity_name_tag(world, other_id);
        if other_meta.is_none() && !allow_missing_other {
            return;
        }
        let scripts = entity_scripts_for_id(world, self_id);
        if scripts.is_empty() {
            return;
        }
        let (other_name, other_tag) = other_meta.unwrap_or_default();

        for (slot, sc) in scripts {
            let script_path = Self::resolve_script_key(world, &sc.path);
            let ast = match self.cache.get(&script_path) {
                Some(cached) if cached.last_error.is_none() => cached.ast.clone(),
                _ => continue,
            };
            if !ast_has_fn(&ast, fn_name, 1) {
                continue;
            }

            let snap = Arc::clone(
                cache.get_or_insert_with(|| collect_snapshots(world, &mut self.tilemap_cache)),
            );
            let slot_key = (self_id, slot);
            let existing_state = self
                .entity_states
                .lock()
                .unwrap()
                .get(&slot_key)
                .cloned()
                .unwrap_or_default();
            self.populate_frame(
                world,
                &meta_info,
                slot,
                sc.params,
                existing_state,
                0.0,
                Arc::clone(&snap),
            );

            let scope = self.scopes.entry(slot_key).or_default();
            if !self.started.contains(&slot_key) {
                self.started.insert(slot_key);
                let _ = self.engine.run_ast_with_scope(scope, &ast);
            }

            let mut map = Map::new();
            map.insert("id".into(), Dynamic::from(other_id as i64));
            map.insert("name".into(), Dynamic::from(other_name.clone()));
            map.insert("tag".into(), Dynamic::from(other_tag.clone()));
            if let Some((normal, depth)) = hit_info {
                map.insert("nx".into(), Dynamic::from(normal[0] as f64));
                map.insert("ny".into(), Dynamic::from(normal[1] as f64));
                map.insert("depth".into(), Dynamic::from(depth as f64));
            }

            if let Err(err) = self.engine.call_fn::<()>(scope, &ast, fn_name, (map,)) {
                world.log(
                    LogLevel::Error,
                    "script",
                    format!("{fn_name} error ({}#{}): {err}", meta_info.name, slot),
                );
            }
            if self.apply_frame_results(world, self_id, slot, &snap, true) {
                *cache = None;
            }
        }
    }

    fn invoke_destroy_callbacks(
        &mut self,
        world: &mut EngineWorld,
        target_id: u64,
        snapshot: &Arc<SceneSnapshot>,
    ) {
        let Some(meta_info) = read_entity_frame_info(world, target_id) else {
            return;
        };
        let scripts = entity_scripts_for_id(world, target_id);
        for (slot, sc) in scripts {
            let script_path = Self::resolve_script_key(world, &sc.path);
            let ast = match self.cache.get(&script_path) {
                Some(cached) if cached.last_error.is_none() => cached.ast.clone(),
                _ => continue,
            };
            if !ast_has_fn(&ast, "on_destroy", 0) {
                continue;
            }
            let slot_key = (target_id, slot);
            let existing_state = self
                .entity_states
                .lock()
                .unwrap()
                .get(&slot_key)
                .cloned()
                .unwrap_or_default();
            self.populate_frame(
                world,
                &meta_info,
                slot,
                sc.params,
                existing_state,
                0.0,
                Arc::clone(snapshot),
            );
            let scope = self.scopes.entry(slot_key).or_default();
            if !self.started.contains(&slot_key) {
                self.started.insert(slot_key);
                let _ = self.engine.run_ast_with_scope(scope, &ast);
            }
            if let Err(err) = self.engine.call_fn::<()>(scope, &ast, "on_destroy", ()) {
                world.log(
                    LogLevel::Error,
                    "script",
                    format!("on_destroy error ({}#{}): {err}", meta_info.name, slot),
                );
            }
            self.apply_frame_results(world, target_id, slot, snapshot, false);
        }
    }

    fn remove_entity_runtime_state(&mut self, entity_id: u64) {
        self.scopes.retain(|&(id, _), _| id != entity_id);
        self.started.retain(|&(id, _)| id != entity_id);
        self.entity_states
            .lock()
            .unwrap()
            .retain(|&(id, _), _| id != entity_id);
    }

    #[allow(clippy::too_many_arguments)]
    fn populate_frame(
        &self,
        world: &EngineWorld,
        info: &EntityFrameInfo,
        slot: usize,
        params: BTreeMap<String, ScriptValue>,
        entity_state: Map,
        dt: f32,
        snapshot: Arc<SceneSnapshot>,
    ) {
        let cam_pos = world
            .active_camera()
            .map(|(tr, _)| [tr.position[0], tr.position[1]])
            .unwrap_or([0.0, 0.0]);
        let cam_zoom = world
            .active_camera()
            .and_then(|(_, c)| match c.mode {
                CameraMode::Ortho2D { zoom } => Some(zoom),
                CameraMode::Perspective3D { .. } | CameraMode::Ortho3D { .. } => None,
            })
            .unwrap_or(1.0);

        let mut frame = self.shared.lock().unwrap();
        frame.self_id = info.id;
        frame.self_slot = slot;
        frame.self_name = info.name.clone();
        frame.self_tag = info.tag.clone();
        frame.pos = info.pos;
        frame.world_pos = info.world_pos;
        frame.rot = info.rot;
        frame.scale = info.scale;
        frame.vel = info.vel;
        frame.color = info.color;
        frame.flip_x = info.flip_x;
        frame.flip_y = info.flip_y;
        frame.frame = info.frame;
        frame.uv_offset = info.uv_offset;
        frame.uv_scale = info.uv_scale;
        frame.anim_start = info.anim_start;
        frame.anim_end = info.anim_end;
        frame.anim_fps = info.anim_fps;
        frame.anim_looping = info.anim_looping;
        frame.anim_playing = info.anim_playing;
        frame.anim_clips = info.anim_clips.clone();
        frame.anim_clip = info.anim_clip.clone();
        frame.anim_clip_request = None;
        frame.anim_stop_request = false;
        frame.anim_player_play_request = None;
        frame.anim_player_blend_request = None;
        frame.anim_player_stop_request = false;
        frame.anim_player_speed_request = None;
        frame.is_grounded = info.is_grounded;
        frame.is_grounded_3d = info.is_grounded_3d;
        frame.pos_dirty = false;
        frame.rot_dirty = false;
        frame.scale_dirty = false;
        frame.vel_dirty = false;
        frame.color_dirty = false;
        frame.flip_x_dirty = false;
        frame.flip_y_dirty = false;
        frame.frame_dirty = false;
        frame.uv_dirty = false;
        frame.anim_dirty = false;
        frame.despawn_self = false;
        frame.dt = dt;
        frame.elapsed = world.elapsed;
        frame.time_scale = world.time_scale;
        frame.time_scale_dirty = false;
        frame.quit_requested = false;
        frame.rng_state = world.rng_state;
        frame.next_spawn_id = world.next_id;
        frame.project_root = world.project_root.clone();
        frame.project_name = world
            .project_config
            .as_ref()
            .map(|c| c.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| world.scene_name.clone());
        frame.asset_pack = world.asset_pack.clone();
        frame.camera_pos = cam_pos;
        frame.camera_pos_dirty = false;
        frame.camera_zoom = cam_zoom;
        frame.camera_zoom_dirty = false;
        frame.camera_shake = None;
        frame.input = world.input.clone();
        frame.input_map = world.input_map.clone();
        frame.params = params;
        frame.globals = world.globals.clone();
        frame.globals_dirty = false;
        frame.entity_state = entity_state;
        frame.entity_state_dirty = false;
        frame.active_timers = world
            .timers
            .iter()
            .filter(|t| t.owner_id == info.id)
            .map(|t| t.name.clone())
            .collect();
        frame.snapshot = snapshot;
        frame.clicked_ui_buttons = world.clicked_ui_buttons.clone();
        frame.hovered_ui_elements = world.hovered_ui_elements.clone();
        frame.hovered_ui_ids = world.hovered_ui_ids.clone();
        frame.entity_mutations.clear();
        frame.particle_mutations.clear();
        frame.timer_mutations.clear();
        frame.tween_mutations.clear();
        frame.parent_mutations.clear();
        frame.tile_mutations.clear();
        frame.tile_id_mutations.clear();
        frame.ui_mutations.clear();
        frame.audio_queue.clear();
        frame.window_queue.clear();
        frame.action_binding_mutations.clear();
        frame.viewport_size = world.viewport_size;
        frame.fullscreen = world.fullscreen;
        frame.vsync = world.vsync;
        frame.cursor_locked = world.cursor_locked;
        frame.cursor_visible = world.cursor_visible;
        frame.user_data_dir = world.user_data_dir.clone();
        frame.spawn_queue.clear();
        frame.proc_mesh_queue.clear();
        frame.spawn_prefabs.clear();
        frame.despawn_ids.clear();
        frame.despawn_names.clear();
        frame.emitted_events.clear();
        frame.pending_scene_load = None;
        frame.pending_additive_scenes.clear();
        frame.pending_scene_unloads.clear();
        frame.skip_scene_transition = false;
        frame.pending_scene_transition = None;
        frame.is_transitioning = world.scene_transition.is_some();
        frame.is_cutscene_active = world.cutscene.is_active();
        frame.cinematic_mutations.clear();
        frame.gameplay_mutations.clear();
        frame.logs.clear();
    }

    fn apply_frame_results(
        &mut self,
        world: &mut EngineWorld,
        entity_id: u64,
        slot: usize,
        snapshot: &Arc<SceneSnapshot>,
        allow_despawn: bool,
    ) -> bool {
        let out = self.shared.lock().unwrap().take_output();

        for (lvl, msg) in out.logs {
            world.log(lvl, format!("script#{entity_id}"), msg);
        }

        world.rng_state = out.rng_state;
        if out.next_spawn_id > world.next_id {
            world.next_id = out.next_spawn_id;
        }
        if out.time_scale_dirty {
            world.time_scale = out.time_scale.max(0.0);
        }
        if out.quit_requested {
            world.quit_requested = true;
        }
        if let Some((intensity, duration)) = out.camera_shake {
            world.trigger_camera_shake(intensity, duration);
        }
        if (out.camera_pos_dirty || out.camera_zoom_dirty)
            && let Some(cid) = world.active_camera_id()
            && let Some(&ent) = world.id_to_entity.get(&cid)
        {
            if out.camera_pos_dirty {
                let z = world.world_transform(cid).position[2];
                world.set_camera_world_position(cid, [out.camera_pos[0], out.camera_pos[1], z]);
            }
            if out.camera_zoom_dirty
                && let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
                && let CameraMode::Ortho2D { ref mut zoom } = cam.mode
            {
                *zoom = out.camera_zoom.max(0.05);
            }
        }

        if out.globals_dirty {
            world.globals = out.globals;
        }
        if out.entity_state_dirty {
            self.entity_states
                .lock()
                .unwrap()
                .insert((entity_id, slot), out.entity_state);
        }
        self.pending_script_events.extend(out.emitted_events);
        for cmd in out.audio_queue {
            world.queue_audio(cmd);
        }
        for cmd in out.window_queue {
            world.queue_window(cmd);
        }
        for (action, keys) in out.action_binding_mutations {
            world.set_action_bindings(action, keys);
        }
        if let Some(scene_path) = out.pending_scene_load {
            world.pending_scene_load = Some(scene_path);
        }
        world
            .pending_additive_scenes
            .extend(out.pending_additive_scenes);
        world
            .pending_scene_unloads
            .extend(out.pending_scene_unloads);
        if out.skip_scene_transition {
            if let Some(path) = world.skip_scene_transition() {
                world.pending_scene_load = Some(path);
            }
        } else if let Some(tr) = out.pending_scene_transition {
            world.pending_scene_transition = Some(tr);
        }
        for cm in out.cinematic_mutations {
            api_cinematics::apply_cinematic_mutation(world, cm);
        }
        let has_gameplay_mutations = !out.gameplay_mutations.is_empty();
        for gm in out.gameplay_mutations {
            api_gameplay::apply_gameplay_mutation(world, gm);
        }

        let structural = (allow_despawn && out.despawn_self)
            || has_gameplay_mutations
            || !out.entity_mutations.is_empty()
            || !out.parent_mutations.is_empty()
            || !out.tile_mutations.is_empty()
            || !out.tile_id_mutations.is_empty()
            || !out.spawn_queue.is_empty()
            || !out.proc_mesh_queue.is_empty()
            || !out.spawn_prefabs.is_empty()
            || (allow_despawn && (!out.despawn_ids.is_empty() || !out.despawn_names.is_empty()));

        if allow_despawn && out.despawn_self {
            self.invoke_destroy_callbacks(world, entity_id, snapshot);
            let _ = world.despawn(entity_id);
            self.remove_entity_runtime_state(entity_id);
        } else if let Some(&ent) = world.id_to_entity.get(&entity_id) {
            if out.pos_dirty || out.rot_dirty || out.scale_dirty {
                if let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent) {
                    if out.pos_dirty {
                        tr.position = out.pos;
                    }
                    if out.rot_dirty {
                        tr.rotation_deg = out.rot;
                    }
                    if out.scale_dirty {
                        tr.scale = out.scale;
                    }
                }
            }
            if out.vel_dirty {
                let updated = if let Ok(mut v) = world.ecs.get::<&mut Velocity>(ent) {
                    v.linear = out.vel;
                    true
                } else {
                    false
                };
                if !updated {
                    let _ = world.ecs.insert_one(
                        ent,
                        Velocity {
                            linear: out.vel,
                            angular_deg: [0.0, 0.0, 0.0],
                        },
                    );
                }
            }
            if out.color_dirty
                || out.flip_x_dirty
                || out.flip_y_dirty
                || out.frame_dirty
                || out.uv_dirty
            {
                if let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent) {
                    if out.color_dirty {
                        sp.color = out.color;
                    }
                    if out.flip_x_dirty {
                        sp.flip_x = out.flip_x;
                    }
                    if out.flip_y_dirty {
                        sp.flip_y = out.flip_y;
                    }
                    if out.frame_dirty {
                        sp.frame = out.sprite_frame;
                    }
                    if out.uv_dirty {
                        sp.uv_offset = out.uv_offset;
                        sp.uv_scale = out.uv_scale;
                    }
                }
                if let Ok(mut bb) = world.ecs.get::<&mut Billboard3D>(ent) {
                    if out.color_dirty {
                        bb.color = out.color;
                    }
                    if out.flip_x_dirty {
                        bb.flip_x = out.flip_x;
                    }
                    if out.flip_y_dirty {
                        bb.flip_y = out.flip_y;
                    }
                    if out.frame_dirty {
                        bb.frame = out.sprite_frame;
                    }
                }
            }
            if out.color_dirty {
                if let Ok(mut m) = world.ecs.get::<&mut Mesh3D>(ent) {
                    m.color = out.color;
                }
            }
            if out.anim_stop_request {
                if let Ok(mut anim) = world.ecs.get::<&mut SpriteAnimation>(ent) {
                    anim.playing = false;
                }
            } else if let Some(clip_name) = out.anim_clip_request {
                let switched_start = if let Ok(mut anim) = world.ecs.get::<&mut SpriteAnimation>(ent)
                {
                    let switched =
                        anim.current_clip.as_deref() != Some(clip_name.as_str()) || !anim.playing;
                    if anim.play_clip(&clip_name) && switched {
                        Some(anim.start_frame)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(sf) = switched_start {
                    if let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent) {
                        sp.frame = sf;
                    }
                    if let Ok(mut bb) = world.ecs.get::<&mut Billboard3D>(ent) {
                        bb.frame = sf;
                    }
                }
            } else if out.anim_dirty {
                let mut reset_frame = None;
                let has_anim = if let Ok(mut anim) = world.ecs.get::<&mut SpriteAnimation>(ent) {
                    let range_changed = anim.start_frame != out.anim_start
                        || anim.end_frame != out.anim_end
                        || anim.current_clip.is_some();
                    anim.current_clip = None;
                    anim.start_frame = out.anim_start;
                    anim.end_frame = out.anim_end;
                    anim.fps = out.anim_fps;
                    anim.looping = out.anim_looping;
                    anim.playing = out.anim_playing;
                    if range_changed {
                        anim.timer = 0.0;
                        reset_frame = Some(out.anim_start);
                    }
                    true
                } else {
                    false
                };
                if !has_anim {
                    let anim = SpriteAnimation {
                        fps: out.anim_fps,
                        start_frame: out.anim_start,
                        end_frame: out.anim_end,
                        looping: out.anim_looping,
                        playing: out.anim_playing,
                        ..Default::default()
                    };
                    reset_frame = Some(out.anim_start);
                    let _ = world.ecs.insert_one(ent, anim);
                }
                if let Some(sf) = reset_frame {
                    if let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent) {
                        sp.frame = sf;
                    }
                    if let Ok(mut bb) = world.ecs.get::<&mut Billboard3D>(ent) {
                        bb.frame = sf;
                    }
                }
            }
            if out.anim_player_stop_request {
                if let Ok(mut ap) = world.ecs.get::<&mut AnimationPlayer>(ent) {
                    ap.stop();
                }
            } else if let Some((clip, dur)) = out.anim_player_blend_request {
                if let Ok(mut ap) = world.ecs.get::<&mut AnimationPlayer>(ent) {
                    ap.crossfade(&clip, dur);
                }
            } else if let Some(clip) = out.anim_player_play_request {
                if let Ok(mut ap) = world.ecs.get::<&mut AnimationPlayer>(ent) {
                    ap.play(&clip);
                }
            }
            if let Some(spd) = out.anim_player_speed_request
                && let Ok(mut ap) = world.ecs.get::<&mut AnimationPlayer>(ent)
            {
                ap.speed = spd;
            }
        }

        for (mesh_key, mesh_data) in out.proc_mesh_queue {
            world.register_proc_mesh_3d(mesh_key, mesh_data);
        }

        for spawn_data in out.spawn_queue {
            world.spawn_from_data(spawn_data);
        }

        for req in out.spawn_prefabs {
            if let Err(err) = world.spawn_prefab_with_params(
                Some(req.id),
                &req.path,
                Some(req.pos),
                req.name_override,
                req.params,
            ) {
                world.log(
                    LogLevel::Error,
                    format!("script#{entity_id}"),
                    format!("Failed to spawn prefab {}: {err}", req.path),
                );
            }
        }

        for mutation in out.entity_mutations {
            match mutation {
                EntityMutation::SetPos(target_id, p) => {
                    world.set_entity_position_2d(target_id, p);
                }
                EntityMutation::SetVel(target_id, v) => {
                    world.set_entity_velocity_2d(target_id, v);
                }
                EntityMutation::SetActive(target_id, active) => {
                    world.set_entity_active(target_id, active);
                }
                EntityMutation::SetColor(target_id, color) => {
                    world.set_entity_color(target_id, color);
                }
                EntityMutation::SetScale(target_id, scale) => {
                    world.set_entity_scale(target_id, [scale[0], scale[1], 1.0]);
                }
                EntityMutation::SetRotZ(target_id, deg) => {
                    world.set_entity_rotation_z(target_id, deg);
                }
                EntityMutation::SetFrame(target_id, frame) => {
                    world.set_entity_frame(target_id, frame);
                }
                EntityMutation::SetFlipX(target_id, flip) => {
                    world.set_entity_flip_x(target_id, flip);
                }
                EntityMutation::SetFlipY(target_id, flip) => {
                    world.set_entity_flip_y(target_id, flip);
                }
                EntityMutation::SetTexture(target_id, tex) => {
                    world.set_entity_texture(target_id, tex);
                }
                EntityMutation::SetLayer(target_id, layer) => {
                    world.set_entity_layer(target_id, layer);
                }
                EntityMutation::SetUv(target_id, uv_off, uv_scale) => {
                    world.set_entity_uv(target_id, uv_off, uv_scale);
                }
                EntityMutation::PlayAnimClip(target_id, clip) => {
                    world.play_entity_anim_clip(target_id, &clip);
                }
                EntityMutation::PlayAnimRange(target_id, start, end, fps, looping) => {
                    world.play_entity_anim_range(target_id, start, end, fps, looping);
                }
                EntityMutation::StopAnim(target_id) => {
                    world.stop_entity_anim(target_id);
                }
                EntityMutation::PlayAnimPlayer(target_id, clip) => {
                    world.play_entity_anim_player(target_id, &clip);
                }
                EntityMutation::CrossfadeAnimPlayer(target_id, clip, dur) => {
                    world.crossfade_entity_anim_player(target_id, &clip, dur);
                }
                EntityMutation::StopAnimPlayer(target_id) => {
                    world.stop_entity_anim_player(target_id);
                }
                EntityMutation::SetAnimPlayerSpeed(target_id, speed) => {
                    world.set_entity_anim_player_speed(target_id, speed);
                }
                EntityMutation::SetParam(target_id, key, val) => {
                    world.set_entity_param(target_id, key, val);
                }
                EntityMutation::SetPersistent(target_id, persistent) => {
                    world.set_entity_persistent(target_id, persistent);
                }
                EntityMutation::SetShaderParams(target_id, params) => {
                    world.set_entity_shader_params(target_id, params);
                }
                EntityMutation::SetLight(target_id, color, intensity, radius) => {
                    world.set_entity_light(target_id, color, intensity, radius);
                }
                EntityMutation::SetLightEnabled(target_id, enabled) => {
                    world.set_entity_light_enabled(target_id, enabled);
                }
                EntityMutation::SetLightCone(target_id, dir, angle, soft) => {
                    world.set_entity_light_cone(target_id, dir, angle, soft);
                }
                EntityMutation::SetColliderLayer(target_id, layer, mask) => {
                    world.set_entity_collider_layer(target_id, layer, mask);
                }
                EntityMutation::SetColliderTrigger(target_id, is_trigger) => {
                    world.set_entity_collider_trigger(target_id, is_trigger);
                }
                other => {
                    api3d::apply_entity_mutation_3d(world, other);
                }
            }
        }

        for pm in out.particle_mutations {
            match pm {
                state::ParticleMutation::Emit(target_id, count) => {
                    world.emit_particle_burst(target_id, count);
                }
                state::ParticleMutation::SetEmitting(target_id, on) => {
                    if let Some(&ent) = world.id_to_entity.get(&target_id) {
                        if let Ok(mut em) = world.ecs.get::<&mut flopr_core::ParticleEmitter2D>(ent) {
                            em.emitting = on;
                        }
                    }
                }
            }
        }

        for tm in out.timer_mutations {
            match tm {
                state::TimerMutation::Start {
                    owner_id,
                    name,
                    duration,
                    repeating,
                    event_name,
                    event_data,
                } => {
                    world.start_timer(owner_id, name, duration, repeating, event_name, event_data);
                }
                state::TimerMutation::Cancel { owner_id, name } => {
                    world.cancel_timer(owner_id, &name);
                }
            }
        }

        for tw in out.tween_mutations {
            match tw {
                state::TweenMutation::Start {
                    entity_id: tid,
                    property,
                    to,
                    duration,
                    easing,
                } => {
                    world.start_tween(tid, property, to, duration, easing);
                }
                state::TweenMutation::Cancel(tid) => {
                    world.cancel_tweens_for(tid);
                }
            }
        }

        for (child_id, parent_id) in out.parent_mutations {
            if let Err(err) = world.set_parent(child_id, parent_id) {
                world.log(LogLevel::Warn, format!("script#{entity_id}"), err.to_string());
            }
        }

        for (name, col, row, tile_opt) in out.tile_mutations {
            world.set_tile_by_name(&name, col, row, tile_opt);
        }

        for (id, col, row, tile_opt) in out.tile_id_mutations {
            world.set_tile_by_id(id, col, row, tile_opt);
        }

        for ui_mut in out.ui_mutations {
            match ui_mut {
                UiMutation::SetText(name, txt) => {
                    world.set_ui_text_by_name(&name, txt);
                }
                UiMutation::SetProgress(name, val, max_v) => {
                    world.set_ui_progress_by_name(&name, val, max_v);
                }
                UiMutation::SetProgressTrail(name, val, max_v, trail_v) => {
                    world.set_ui_progress_trail_by_name(&name, val, max_v, trail_v);
                }
                UiMutation::PunchScale(name, scale, duration) => {
                    world.ui_punch_scale_by_name(&name, scale, duration);
                }
                UiMutation::Shake(name, amp_px, duration) => {
                    world.ui_shake_by_name(&name, amp_px, duration);
                }
                UiMutation::Flash(name, color, duration) => {
                    world.ui_flash_by_name(&name, color, duration);
                }
                UiMutation::SetVisible(name, vis) => {
                    world.set_ui_visible_by_name(&name, vis);
                }
                UiMutation::SetGroupVisible(name, vis) => {
                    world.set_ui_group_visible_by_name(&name, vis);
                }
                UiMutation::SetVisibleChars(name, count) => {
                    world.set_ui_visible_chars_by_name(&name, count);
                }
                UiMutation::SetAlpha(name, alpha) => {
                    world.set_ui_alpha_by_name(&name, alpha);
                }
                UiMutation::SetValue(name, val) => {
                    world.set_ui_value(&name, val);
                }
                UiMutation::SetFocused(name_opt) => {
                    world.set_focused_ui_by_name(name_opt.as_deref());
                }
                UiMutation::SetTextById(id, txt) => {
                    world.set_ui_text_by_id(id, txt);
                }
                UiMutation::SetProgressById(id, val, max_v) => {
                    world.set_ui_progress_by_id(id, val, max_v);
                }
                UiMutation::SetProgressTrailById(id, val, max_v, trail_v) => {
                    world.set_ui_progress_trail_by_id(id, val, max_v, trail_v);
                }
                UiMutation::PunchScaleById(id, scale, duration) => {
                    world.ui_punch_scale_by_id(id, scale, duration);
                }
                UiMutation::ShakeById(id, amp_px, duration) => {
                    world.ui_shake_by_id(id, amp_px, duration);
                }
                UiMutation::FlashById(id, color, duration) => {
                    world.ui_flash_by_id(id, color, duration);
                }
                UiMutation::SetVisibleById(id, vis) => {
                    world.set_ui_visible_by_id(id, vis);
                }
                UiMutation::SetGroupVisibleById(id, vis) => {
                    world.set_ui_group_visible_by_id(id, vis);
                }
                UiMutation::SetVisibleCharsById(id, count) => {
                    world.set_ui_visible_chars_by_id(id, count);
                }
                UiMutation::SetAlphaById(id, alpha) => {
                    world.set_ui_alpha_by_id(id, alpha);
                }
                UiMutation::SetColor(name, color) => {
                    world.set_ui_color_by_name(&name, color);
                }
                UiMutation::SetColorById(id, color) => {
                    world.set_ui_color_by_id(id, color);
                }
                UiMutation::SetOffset(name, offset) => {
                    world.set_ui_offset_by_name(&name, offset);
                }
                UiMutation::SetOffsetById(id, offset) => {
                    world.set_ui_offset_by_id(id, offset);
                }
                UiMutation::SetSize(name, size) => {
                    world.set_ui_size_by_name(&name, size);
                }
                UiMutation::SetSizeById(id, size) => {
                    world.set_ui_size_by_id(id, size);
                }
                UiMutation::SetValueById(id, val) => {
                    world.set_ui_value_by_id(id, val);
                }
                UiMutation::SetFocusedById(id_opt) => {
                    world.set_focused_ui_by_id(id_opt);
                }
            }
        }

        if allow_despawn {
            for target_id in out.despawn_ids {
                if world.id_to_entity.contains_key(&target_id) {
                    self.invoke_destroy_callbacks(world, target_id, snapshot);
                    let _ = world.despawn(target_id);
                    self.remove_entity_runtime_state(target_id);
                }
            }

            for name in out.despawn_names {
                if let Some(target_id) = world.find_id_by_name(&name) {
                    self.invoke_destroy_callbacks(world, target_id, snapshot);
                    let _ = world.despawn(target_id);
                    self.remove_entity_runtime_state(target_id);
                }
            }
        }

        structural
    }

    pub fn validate_source(&self, source: &str) -> Result<(), String> {
        self.engine
            .compile(source)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

struct EntityFrameInfo {
    id: u64,
    name: String,
    tag: String,
    pos: [f32; 3],
    world_pos: [f32; 3],
    rot: [f32; 3],
    scale: [f32; 3],
    vel: [f32; 3],
    color: [f32; 4],
    flip_x: bool,
    flip_y: bool,
    frame: u32,
    uv_offset: [f32; 2],
    uv_scale: [f32; 2],
    anim_start: u32,
    anim_end: u32,
    anim_fps: f32,
    anim_looping: bool,
    anim_playing: bool,
    anim_clips: BTreeMap<String, flopr_core::SpriteAnimClip>,
    anim_clip: Option<String>,
    is_grounded: bool,
    is_grounded_3d: bool,
}

fn read_entity_name_tag(world: &EngineWorld, id: u64) -> Option<(String, String)> {
    let &ent = world.id_to_entity.get(&id)?;
    let meta = world.ecs.get::<&EntityMeta>(ent).ok()?;
    Some((meta.name.clone(), meta.tag.clone()))
}

fn entity_scripts_for_id(world: &EngineWorld, id: u64) -> Vec<(usize, Script)> {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Ok(sc) = world.ecs.get::<&Script>(ent) {
        out.push((0, (*sc).clone()));
    }
    if let Ok(ex) = world.ecs.get::<&ExtraScripts>(ent) {
        for (idx, sc) in ex.0.iter().enumerate() {
            out.push((idx + 1, sc.clone()));
        }
    }
    out
}

fn collect_active_script_slots(
    world: &EngineWorld,
) -> Vec<(u64, usize, PathBuf, BTreeMap<String, ScriptValue>)> {
    let mut out = Vec::new();
    for (meta, sc, extra) in world
        .ecs
        .query::<(&EntityMeta, Option<&Script>, Option<&ExtraScripts>)>()
        .iter()
    {
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        if let Some(s) = sc {
            out.push((
                meta.id,
                0,
                ScriptHost::resolve_script_key(world, &s.path),
                s.params.clone(),
            ));
        }
        if let Some(ex) = extra {
            for (idx, s) in ex.0.iter().enumerate() {
                out.push((
                    meta.id,
                    idx + 1,
                    ScriptHost::resolve_script_key(world, &s.path),
                    s.params.clone(),
                ));
            }
        }
    }
    out.sort_by_key(|(id, slot, _, _)| (*id, *slot));
    out
}

fn read_entity_frame_info(world: &EngineWorld, id: u64) -> Option<EntityFrameInfo> {
    let &ent = world.id_to_entity.get(&id)?;
    let meta = world.ecs.get::<&EntityMeta>(ent).ok()?;
    let tr = world.ecs.get::<&Transform>(ent).ok()?;
    let vel = world
        .ecs
        .get::<&Velocity>(ent)
        .ok()
        .map(|v| v.linear)
        .unwrap_or([0.0, 0.0, 0.0]);
    let sp_ref = world.ecs.get::<&Sprite2D>(ent).ok();
    let mesh_ref = world.ecs.get::<&Mesh3D>(ent).ok();
    let color = sp_ref
        .as_ref()
        .map(|s| s.color)
        .or_else(|| mesh_ref.as_ref().map(|m| m.color))
        .unwrap_or([1.0, 1.0, 1.0, 1.0]);
    let (flip_x, flip_y, frame, uv_offset, uv_scale) = sp_ref
        .as_ref()
        .map(|s| (s.flip_x, s.flip_y, s.frame, s.uv_offset, s.uv_scale))
        .unwrap_or((false, false, 0, [0.0, 0.0], [1.0, 1.0]));
    let (anim_start, anim_end, anim_fps, anim_looping, anim_playing, anim_clips, anim_clip) =
        world
            .ecs
            .get::<&SpriteAnimation>(ent)
            .ok()
            .map(|a| {
                let (st, en, fps, lp) = a.active_params();
                (
                    st,
                    en,
                    fps,
                    lp,
                    a.playing,
                    a.clips.clone(),
                    a.current_clip.clone(),
                )
            })
            .unwrap_or((0, 0, 8.0, true, false, BTreeMap::new(), None));
    let is_grounded = world.is_entity_grounded(id);
    let is_grounded_3d = world.is_entity_grounded_3d(id);
    let world_tr = world.world_transform(id);
    Some(EntityFrameInfo {
        id: meta.id,
        name: meta.name.clone(),
        tag: meta.tag.clone(),
        pos: tr.position,
        world_pos: world_tr.position,
        rot: tr.rotation_deg,
        scale: tr.scale,
        vel,
        color,
        flip_x,
        flip_y,
        frame,
        uv_offset,
        uv_scale,
        anim_start,
        anim_end,
        anim_fps,
        anim_looping,
        anim_playing,
        anim_clips,
        anim_clip,
        is_grounded,
        is_grounded_3d,
    })
}

fn ast_has_fn(ast: &AST, name: &str, params: usize) -> bool {
    ast.iter_functions()
        .any(|f| f.name == name && f.params.len() == params)
}

pub fn load_text_file(path: &Path) -> Result<String, std::io::Error> {
    fs::read_to_string(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::{
        AudioCommand, Collider2D, EntityData, RigidBody2D, SceneData, SpriteAnimClip, TileMap2D,
        UiAnchor, UiElement, UiKind,
    };

    #[test]
    fn callbacks_params_globals_events_and_raycast_work() {
        let dir = std::env::temp_dir().join("flopr_script_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scenes")).unwrap();
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("prefabs")).unwrap();

        let prefab = EntityData {
            sprite: Some(Sprite2D::default()),
            ..EntityData::new_empty(0, "SpawnedCoin")
        };
        fs::write(
            dir.join("prefabs/coin.ron"),
            ron::to_string(&prefab).unwrap(),
        )
        .unwrap();

        let next_scene = flopr_core::SceneData {
            name: String::from("Level2"),
            ..Default::default()
        };
        fs::write(
            dir.join("scenes/level2.ron"),
            ron::to_string(&next_scene).unwrap(),
        )
        .unwrap();

        let player_src = r#"
fn on_start() {
    let spd = get_param_or("speed", 100.0);
    set_global("init_speed", spd);
    emit("ready", "ok");
    set_tile("Tiles", 2, 3, 5);
}

fn on_event(name, data) {
    if name == "ready" {
        set_global("event_seen", data);
    }
}

fn on_update(dt) {
    if is_action_down("move_right") {
        set_vx(get_param_or("speed", 100.0));
        set_flip_x(false);
    }
    let hit = raycast(get_x(), get_y(), 0.0, -1.0, 200.0);
    if hit != () {
        set_global("ray_hit", hit.name);
    }
    set_global("tile_val", get_tile("Tiles", 2, 3));
    set_ui_text("ScoreLbl", "SCORE: 1");
    set_ui_progress("HpBar", 40.0, 100.0);
    play_sfx("sfx/hit.wav", 0.5);
}

fn on_trigger(other) {
    if other.tag == "pickup" {
        let s = get_global_or("score", 0);
        set_global("score", s + 1);
        despawn_by_id(other.id);
        spawn_prefab("prefabs/coin.ron", 50.0, 50.0);
    }
}
"#;
        fs::write(dir.join("scripts/player.rhai"), player_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut tiles_ent = EntityData::new_empty(0, "Tiles");
        tiles_ent.tilemap = Some(TileMap2D::default());
        world.spawn_from_data(tiles_ent);

        let mut lbl = EntityData::new_empty(0, "ScoreLbl");
        lbl.ui = Some(UiElement::default());
        world.spawn_from_data(lbl);

        let mut bar = EntityData::new_empty(0, "HpBar");
        bar.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 40.0],
            size: [100.0, 16.0],
            kind: UiKind::ProgressBar {
                value: 100.0,
                max: 100.0,
                fill_color: [0.2, 0.9, 0.3, 1.0],
                bg_color: [0.1, 0.1, 0.1, 1.0],
                trail_value: None,
                trail_color: [0.95, 0.90, 0.78, 0.85],
                segments: 0,
                slant_deg: 0.0,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(bar);

        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, -50.0, 0.0];
        floor.collider2d = Some(Collider2D {
            half_extents: [100.0, 20.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut pickup = EntityData::new_empty(0, "Gem");
        pickup.tag = String::from("pickup");
        pickup.transform.position = [5.0, 0.0, 0.0];
        pickup.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            is_static: true,
            is_trigger: true,
            ..Default::default()
        });
        world.spawn_from_data(pickup);

        let mut params = BTreeMap::new();
        params.insert(String::from("speed"), ScriptValue::Float(180.0));
        let mut player = EntityData::new_empty(0, "Player");
        player.transform.position = [0.0, 0.0, 0.0];
        player.sprite = Some(Sprite2D::default());
        player.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            ..Default::default()
        });
        player.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        player.script = Some(Script {
            path: String::from("scripts/player.rhai"),
            params,
        });
        world.spawn_from_data(player);

        let mut host = ScriptHost::new();
        world.input.inject_key("d", true);

        host.run_update(&mut world, 1.0 / 60.0);
        world.step_physics(1.0 / 60.0);
        host.dispatch_physics_callbacks(&mut world);
        world.input.begin_frame();

        host.run_update(&mut world, 1.0 / 60.0);
        world.step_physics(1.0 / 60.0);
        host.dispatch_physics_callbacks(&mut world);

        assert_eq!(world.globals.get("init_speed"), Some(&ScriptValue::Float(180.0)));
        assert_eq!(
            world.globals.get("event_seen"),
            Some(&ScriptValue::String(String::from("ok")))
        );
        assert_eq!(
            world.globals.get("ray_hit"),
            Some(&ScriptValue::String(String::from("Floor")))
        );
        assert_eq!(world.globals.get("score"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("tile_val"), Some(&ScriptValue::Int(5)));
        assert!(world.find_id_by_name("Gem").is_none());
        assert!(world.find_id_by_name("SpawnedCoin").is_some());
        assert!(!world.take_audio_commands().is_empty());

        let lbl_id = world.find_id_by_name("ScoreLbl").unwrap();
        let lbl_data = world.get_entity_data(lbl_id).unwrap();
        assert!(matches!(
            lbl_data.ui.unwrap().kind,
            UiKind::Label { text, .. } if text == "SCORE: 1"
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tilemap_raycast_spawn_id_rng_save_and_enter_exit() {
        let dir = std::env::temp_dir().join("flopr_script_m3_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("prefabs")).unwrap();

        let mut bullet = EntityData::new_empty(0, "Bullet");
        bullet.velocity = Some(Velocity::default());
        fs::write(
            dir.join("prefabs/bullet.ron"),
            ron::to_string(&bullet).unwrap(),
        )
        .unwrap();

        let src = r#"
fn on_start() {
    seed_rng(42);
    let r = rand_int(1, 6);
    set_global("roll", r);

    let hit = raycast(0.0, 16.0, 1.0, 0.0, 300.0);
    if hit != () {
        set_global("tile_hit", hit.name);
    }

    let bid = spawn_prefab("prefabs/bullet.ron", 10.0, 10.0);
    set_global("bullet_id", bid);
    set_entity_vel(bid, 120.0, 0.0);

    let ok = save_data("slot1", #{ hp: 75, hero: "Герой" });
    set_global("saved", ok);
    let loaded = load_data("slot1");
    if loaded != () {
        set_global("loaded_hp", loaded.hp);
        set_global("loaded_hero", loaded.hero);
    }
}

fn on_trigger_enter(other) {
    set_global("entered", get_global_or("entered", 0) + 1);
}

fn on_trigger_exit(other) {
    set_global("exited", get_global_or("exited", 0) + 1);
}
"#;
        fs::write(dir.join("scripts/test.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut walls = EntityData::new_empty(0, "WallTiles");
        let mut tm = TileMap2D::default();
        tm.tile_size = [32.0, 32.0];
        tm.tiles.insert((3, 0), 1);
        walls.tilemap = Some(tm);
        world.spawn_from_data(walls);

        let mut zone = EntityData::new_empty(0, "Zone");
        zone.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            is_static: true,
            is_trigger: true,
            ..Default::default()
        });
        world.spawn_from_data(zone);

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        hero.script = Some(Script {
            path: String::from("scripts/test.rhai"),
            params: BTreeMap::new(),
        });
        let hid = world.spawn_from_data(hero);

        let mut host = ScriptHost::new();
        host.run_update(&mut world, 1.0 / 60.0);
        world.step_physics(1.0 / 60.0);
        host.dispatch_physics_callbacks(&mut world);

        assert_eq!(
            world.globals.get("tile_hit"),
            Some(&ScriptValue::String(String::from("WallTiles")))
        );
        assert_eq!(world.globals.get("saved"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("loaded_hp"), Some(&ScriptValue::Int(75)));
        assert_eq!(
            world.globals.get("loaded_hero"),
            Some(&ScriptValue::String(String::from("Герой")))
        );
        assert_eq!(world.globals.get("entered"), Some(&ScriptValue::Int(1)));

        let Some(ScriptValue::Int(bid)) = world.globals.get("bullet_id").cloned() else {
            panic!("missing bullet_id");
        };
        let b_data = world.get_entity_data(bid as u64).unwrap();
        assert!(b_data.transform.position[0] > 11.0);

        let mut hdata = world.get_entity_data(hid).unwrap();
        hdata.transform.position[0] = 200.0;
        world.update_entity_data(hdata).unwrap();
        world.step_physics(1.0 / 60.0);
        host.dispatch_physics_callbacks(&mut world);
        assert_eq!(world.globals.get("exited"), Some(&ScriptValue::Int(1)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn timers_tweens_particles_and_circle_raycast_work() {
        let dir = std::env::temp_dir().join("flopr_script_m4_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let src = r#"
fn on_start() {
    start_timer("pulse", 0.08, "timer_done");
    tween("x", 80.0, 0.1, "ease_out");
    emit_particles(5);
    let hit = raycast(0.0, 0.0, 1.0, 0.0, 200.0);
    if hit != () {
        set_global("circle_hit", hit.name);
    }
    set_global("eased", ease("linear", 0.5));
}

fn on_event(name, data) {
    if name == "timer_done" {
        set_global("timer_fired", true);
    }
}
"#;
        fs::write(dir.join("scripts/m4.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut orb = EntityData::new_empty(0, "CircleOrb");
        orb.transform.position = [60.0, 0.0, 0.0];
        orb.collider2d = Some(Collider2D {
            shape: flopr_core::ColliderShape2D::Circle { radius: 10.0 },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(orb);

        let mut actor = EntityData::new_empty(0, "Actor");
        actor.particles = Some(flopr_core::ParticleEmitter2D {
            emitting: false,
            rate: 0.0,
            ..Default::default()
        });
        actor.script = Some(Script {
            path: String::from("scripts/m4.rhai"),
            params: BTreeMap::new(),
        });
        let aid = world.spawn_from_data(actor);

        let mut host = ScriptHost::new();
        for _ in 0..8 {
            host.run_update(&mut world, 0.02);
            world.step_physics(0.02);
        }

        assert_eq!(
            world.globals.get("circle_hit"),
            Some(&ScriptValue::String(String::from("CircleOrb")))
        );
        assert_eq!(
            world.globals.get("timer_fired"),
            Some(&ScriptValue::Bool(true))
        );
        let actor_data = world.get_entity_data(aid).unwrap();
        assert!((actor_data.transform.position[0] - 80.0).abs() < 0.5);
        assert_eq!(actor_data.particles.unwrap().particles.len(), 5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn map_array_globals_round_trip_and_find_id() {
        let dir = std::env::temp_dir().join("flopr_script_globals_map_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let src = r#"
fn on_start() {
    let inv = [
        #{ id: "sword", dmg: 12, equipped: true },
        #{ id: "potion", qty: 3 }
    ];
    set_global("inventory", inv);
    set_global("stats", #{ hp: 100, tags: ["hero", "knight"] });
    set_global("found_target", find_id("TargetBox"));
    set_global("missing_target", find_id("DoesNotExist"));
}

fn on_update(dt) {
    let inv = get_global("inventory");
    set_global("first_dmg", inv[0].dmg);
    set_global("inv_len", inv.len());
    let stats = get_global("stats");
    set_global("second_tag", stats.tags[1]);
}
"#;
        fs::write(dir.join("scripts/gmap.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let target_id = world.spawn_from_data(EntityData::new_empty(0, "TargetBox"));

        let mut runner = EntityData::new_empty(0, "Runner");
        runner.script = Some(Script {
            path: String::from("scripts/gmap.rhai"),
            params: BTreeMap::new(),
        });
        world.spawn_from_data(runner);

        let mut host = ScriptHost::new();
        host.run_update(&mut world, 1.0 / 60.0);

        assert_eq!(world.globals.get("first_dmg"), Some(&ScriptValue::Int(12)));
        assert_eq!(world.globals.get("inv_len"), Some(&ScriptValue::Int(2)));
        assert_eq!(
            world.globals.get("second_tag"),
            Some(&ScriptValue::String(String::from("knight")))
        );
        assert_eq!(
            world.globals.get("found_target"),
            Some(&ScriptValue::Int(target_id as i64))
        );
        assert_eq!(
            world.globals.get("missing_target"),
            Some(&ScriptValue::Int(-1))
        );
        assert!(matches!(
            world.globals.get("inventory"),
            Some(ScriptValue::Array(_))
        ));
        assert!(matches!(
            world.globals.get("stats"),
            Some(ScriptValue::Map(_))
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn named_clips_ui_chars_alpha_and_audio_volumes_work() {
        let dir = std::env::temp_dir().join("flopr_script_clips_ui_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let src = r#"
fn on_start() {
    play_anim("run");
    set_global("clip_name", get_anim());
    set_ui_visible_chars("Dialog", 4);
    set_ui_alpha("Dialog", 0.5);
    set_sfx_volume(0.65);
    set_music_volume(0.35);
}

fn on_update(dt) {
    if get_global_or("stop_now", false) {
        stop_anim();
        set_ui_visible_chars("Dialog", -1);
    }
}
"#;
        fs::write(dir.join("scripts/clips.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut dlg = EntityData::new_empty(0, "Dialog");
        dlg.ui = Some(UiElement::default());
        let did = world.spawn_from_data(dlg);

        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("idle"),
            SpriteAnimClip {
                start_frame: 0,
                end_frame: 1,
                fps: 4.0,
                looping: true,
            },
        );
        clips.insert(
            String::from("run"),
            SpriteAnimClip {
                start_frame: 2,
                end_frame: 5,
                fps: 10.0,
                looping: true,
            },
        );

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.sprite = Some(Sprite2D {
            sheet_grid: [6, 1],
            frame: 0,
            ..Default::default()
        });
        hero.animation = Some(flopr_core::SpriteAnimation {
            clips,
            current_clip: Some(String::from("idle")),
            ..Default::default()
        });
        hero.script = Some(Script {
            path: String::from("scripts/clips.rhai"),
            params: BTreeMap::new(),
        });
        let hid = world.spawn_from_data(hero);

        let mut host = ScriptHost::new();
        host.run_update(&mut world, 0.11);
        world.step_physics(0.11);

        assert_eq!(
            world.globals.get("clip_name"),
            Some(&ScriptValue::String(String::from("run")))
        );
        let h1 = world.get_entity_data(hid).unwrap();
        assert_eq!(h1.sprite.unwrap().frame, 3);
        assert!(h1.animation.unwrap().playing);

        let d1 = world.get_entity_data(did).unwrap().ui.unwrap();
        assert!((d1.alpha() - 0.5).abs() < 0.01);
        assert!(matches!(
            d1.kind,
            UiKind::Label {
                visible_chars: Some(4),
                ..
            }
        ));
        let cmds = world.take_audio_commands();
        assert!(
            cmds.iter()
                .any(|c| matches!(c, AudioCommand::SetSfxVolume(v) if (*v - 0.65).abs() < 0.01))
        );
        assert!(
            cmds.iter()
                .any(|c| matches!(c, AudioCommand::SetMusicVolume(v) if (*v - 0.35).abs() < 0.01))
        );

        world
            .globals
            .insert(String::from("stop_now"), ScriptValue::Bool(true));
        host.run_update(&mut world, 0.02);
        let h2 = world.get_entity_data(hid).unwrap();
        assert!(!h2.animation.unwrap().playing);
        let d2 = world.get_entity_data(did).unwrap().ui.unwrap();
        assert!(matches!(
            d2.kind,
            UiKind::Label {
                visible_chars: None,
                ..
            }
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage2_modules_state_multi_script_data_events_and_destroy() {
        let dir = std::env::temp_dir().join("flopr_script_stage2_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts/lib")).unwrap();
        fs::create_dir_all(dir.join("assets/data")).unwrap();
        fs::create_dir_all(dir.join("prefabs")).unwrap();

        fs::write(
            dir.join("scripts/lib/math_util.rhai"),
            "fn double_val(v) { v * 2 }\n",
        )
        .unwrap();

        fs::write(
            dir.join("assets/data/items.json"),
            r#"{"potion": {"heal": 25}, "tags": ["a", "b"]}"#,
        )
        .unwrap();

        fs::write(
            dir.join("assets/data/config.ron"),
            r#"(title: "Stage2", bonus: 7)"#,
        )
        .unwrap();

        let mut enemy_prefab = EntityData::new_empty(0, "SpawnedEnemy");
        enemy_prefab.sprite = Some(Sprite2D::default());
        enemy_prefab.script = Some(Script {
            path: String::from("scripts/enemy.rhai"),
            params: BTreeMap::new(),
        });
        fs::write(
            dir.join("prefabs/enemy.ron"),
            ron::to_string(&enemy_prefab).unwrap(),
        )
        .unwrap();

        let enemy_src = r#"
fn on_start() {
    set_state("hp", get_param_or("hp", 10));
}

fn on_event(name, data) {
    if name == "hit" {
        let hp = get_state_or("hp", 0) - data.dmg;
        set_state("hp", hp);
        set_global("enemy_hp_after_hit", hp);
    }
}

fn on_destroy() {
    set_global("enemy_destroyed", true);
}
"#;
        fs::write(dir.join("scripts/enemy.rhai"), enemy_src).unwrap();

        let main_src = r#"
import "lib/math_util" as m;

fn on_start() {
    set_state("counter", m::double_val(3));
    let j = load_json("assets/data/items.json");
    let r = load_ron("assets/data/config.ron");
    set_global("json_heal", j.potion.heal);
    set_global("ron_title", r.title);
    set_global("ron_bonus", r.bonus);

    let eid = spawn_prefab("prefabs/enemy.ron", 40.0, 20.0, #{ hp: 50 });
    set_state("enemy_id", eid);
    set_entity_color(eid, 0.2, 0.4, 0.6, 0.8);
    set_entity_scale(eid, 2.0, 3.0);
    set_entity_rot_z(eid, 45.0);
    set_entity_frame(eid, 2);
    set_entity_flip_x(eid, true);
    set_entity_param(eid, "rank", 5);
}

fn on_update(dt) {
    let c = get_state("counter") + 1;
    set_state("counter", c);
    set_global("main_counter", c);
    let eid = get_state_or("enemy_id", -1);
    if c == 7 && eid > 0 {
        emit_to(eid, "hit", #{ dmg: 12 });
    }
    if c == 9 && eid > 0 {
        despawn_by_id(eid);
    }
}
"#;
        fs::write(dir.join("scripts/main.rhai"), main_src).unwrap();

        let extra_src = r#"
fn on_start() {
    set_state("tag", "extra");
}

fn on_update(dt) {
    set_global("extra_ok", has_state("tag") && !has_state("counter"));
}

fn on_event(name, data) {
    if name == "hit" {
        set_global("main_got_targeted_hit", true);
    }
}
"#;
        fs::write(dir.join("scripts/extra.rhai"), extra_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut mgr = EntityData::new_empty(0, "Manager");
        mgr.script = Some(Script {
            path: String::from("scripts/main.rhai"),
            params: BTreeMap::new(),
        });
        mgr.extra_scripts = vec![Script {
            path: String::from("scripts/extra.rhai"),
            params: BTreeMap::new(),
        }];
        world.spawn_from_data(mgr);

        let mut host = ScriptHost::new();
        for _ in 0..4 {
            host.run_update(&mut world, 1.0 / 60.0);
        }

        assert_eq!(world.globals.get("json_heal"), Some(&ScriptValue::Int(25)));
        assert_eq!(
            world.globals.get("ron_title"),
            Some(&ScriptValue::String(String::from("Stage2")))
        );
        assert_eq!(world.globals.get("ron_bonus"), Some(&ScriptValue::Int(7)));
        assert_eq!(world.globals.get("main_counter"), Some(&ScriptValue::Int(10)));
        assert_eq!(world.globals.get("extra_ok"), Some(&ScriptValue::Bool(true)));
        assert_eq!(
            world.globals.get("enemy_hp_after_hit"),
            Some(&ScriptValue::Int(38))
        );
        assert_eq!(
            world.globals.get("enemy_destroyed"),
            Some(&ScriptValue::Bool(true))
        );
        assert!(world.globals.get("main_got_targeted_hit").is_none());
        assert!(world.find_id_by_name("SpawnedEnemy").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage3_script_overlaps_persistent_and_additive_scene() {
        let dir = std::env::temp_dir().join("flopr_script_stage3_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("scenes")).unwrap();

        let mut target = EntityData::new_empty(1, "Crate");
        target.tag = String::from("box");
        target.transform.position = [30.0, 0.0, 0.0];
        target.collider2d = Some(Collider2D {
            half_extents: [15.0, 15.0],
            is_static: true,
            ..Default::default()
        });
        let level2 = flopr_core::SceneData {
            name: String::from("Next"),
            entities: vec![target],
            ..Default::default()
        };
        fs::write(
            dir.join("scenes/next.ron"),
            ron::to_string(&level2).unwrap(),
        )
        .unwrap();

        let overlay = flopr_core::SceneData {
            name: String::from("Overlay"),
            entities: vec![EntityData::new_empty(1, "OverlayBanner")],
            ..Default::default()
        };
        fs::write(
            dir.join("scenes/overlay.ron"),
            ron::to_string(&overlay).unwrap(),
        )
        .unwrap();

        let mgr_src = r#"
fn on_start() {
    set_persistent(true);
    set_state("runs", 0);
    let hits_c = overlap_circle(25.0, 0.0, 20.0);
    let hits_b = overlap_box(25.0, 0.0, 10.0, 10.0);
    let hits_p = point_query(30.0, 0.0);
    set_global("c_count", hits_c.len());
    set_global("b_count", hits_b.len());
    set_global("p_count", hits_p.len());
    load_scene("scenes/next.ron");
}

fn on_update(dt) {
    let r = get_state("runs") + 1;
    set_state("runs", r);
    set_global("runs", r);
    if r == 2 {
        load_scene_additive("scenes/overlay.ron");
    }
}
"#;
        fs::write(dir.join("scripts/mgr.rhai"), mgr_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut box1 = EntityData::new_empty(0, "TargetA");
        box1.transform.position = [30.0, 0.0, 0.0];
        box1.collider2d = Some(Collider2D {
            half_extents: [12.0, 12.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(box1);

        let mut mgr = EntityData::new_empty(0, "Mgr");
        mgr.script = Some(Script {
            path: String::from("scripts/mgr.rhai"),
            params: BTreeMap::new(),
        });
        world.spawn_from_data(mgr);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(world.globals.get("c_count"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("b_count"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("p_count"), Some(&ScriptValue::Int(1)));
        assert!(world.find_id_by_name("Crate").is_some());
        assert!(world.find_id_by_name("Mgr").is_some());
        assert!(matches!(world.take_audio_commands().as_slice(), [flopr_core::AudioCommand::ResetSpatial3D]));

        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(world.globals.get("runs"), Some(&ScriptValue::Int(2)));
        assert!(world.find_id_by_name("OverlayBanner").is_some());
        assert!(world.take_audio_commands().is_empty());
        assert!(world.find_id_by_name("Crate").is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage5_audio_v2_ui_values_gamepad_anim_player_and_astar() {
        let dir = std::env::temp_dir().join("flopr_script_stage5_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let src = r#"
fn on_start() {
    crossfade_music("assets/theme.ogg", 0.7, true, 1.2);
    play_ambient("rain", "assets/rain.wav", 0.5, true);
    set_audio_listener(16.0, 16.0);
    play_sfx_at("assets/step.wav", 32.0, 16.0, 0.9, 120.0);
    stop_ambient("rain");

    set_ui_value("VolSlider", 0.75);
    set_focused_ui("VolSlider");
    set_anim_player_speed(2.0);
    play_anim_player("run");

    let path = find_path("NavGrid", 16.0, 16.0, 80.0, 16.0, false);
    set_global("path_len", path.len());
    set_global("axis_x", gamepad_axis("left_x"));
}
fn on_update(dt) {
    set_global("slider_val", get_ui_value("VolSlider"));
    set_global("focused", get_focused_ui());
}
"#;
        fs::write(dir.join("scripts/bot.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        world.input.set_gamepad_axis("left_x", 0.8);

        let mut slider = EntityData::new_empty(0, "VolSlider");
        slider.ui = Some(flopr_core::UiElement {
            kind: flopr_core::UiKind::Slider {
                value: 0.25,
                min: 0.0,
                max: 1.0,
                track_color: [0.2; 4],
                fill_color: [0.5; 4],
                knob_color: [1.0; 4],
                event: String::new(),
            },
            ..Default::default()
        });
        world.spawn_from_data(slider);

        let mut tm_ent = EntityData::new_empty(0, "NavGrid");
        let mut tm = flopr_core::TileMap2D::default();
        tm.solid_tiles.insert(1);
        tm.tiles.insert((1, 0), 1);
        tm_ent.tilemap = Some(tm);
        world.spawn_from_data(tm_ent);

        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("run"),
            flopr_core::AnimClip {
                duration: 1.0,
                looping: true,
                tracks: Vec::new(),
                events: Vec::new(),
            },
        );
        let mut bot = EntityData::new_empty(0, "Bot");
        bot.anim_player = Some(AnimationPlayer {
            clips,
            current_clip: String::new(),
            playing: false,
            speed: 1.0,
            time: 0.0,
            ..Default::default()
        });
        bot.script = Some(Script {
            path: String::from("scripts/bot.rhai"),
            params: BTreeMap::new(),
        });
        let bot_id = world.spawn_from_data(bot);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(world.pending_audio.len(), 5);
        assert!(
            world
                .globals
                .get("path_len")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                >= 5.0
        );
        let ax = world.globals.get("axis_x").and_then(|v| v.as_f64()).unwrap();
        assert!((ax - 0.8).abs() < 0.01);
        let ap = world.get_entity_data(bot_id).unwrap().anim_player.unwrap();
        assert!(ap.playing);
        assert_eq!(ap.current_clip, "run");
        assert!((ap.speed - 2.0).abs() < 0.01);

        host.step_world(&mut world, 1.0 / 60.0);
        let sv = world
            .globals
            .get("slider_val")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((sv - 0.75).abs() < 0.01);
        assert_eq!(
            world.globals.get("focused"),
            Some(&ScriptValue::String(String::from("VolSlider")))
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block1_cross_entity_state_params_light_shader_and_ui_by_id() {
        let dir = std::env::temp_dir().join("flopr_script_block1_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let target_src = r#"
fn on_start() {
    set_state("hp", 50);
}
"#;
        let controller_src = r#"
fn on_update(dt) {
    let tid = find_id("Target");
    let lbl_id = find_id("HudLbl");
    let slider_id = find_id("HudSlider");
    if get_global_or("step", 0) == 0 {
        set_global("seen_param", get_entity_param(tid, "armor"));
        set_global("seen_state", get_entity_state(tid, "hp"));
        set_entity_state(tid, "hp", 25);
        set_shader_params(0.8, 0.1, 0.2, 1.0);
        set_entity_shader_params(tid, 0.2, 0.3, 0.4, 0.5);
        set_light(1.0, 0.5, 0.2, 2.0, 250.0);
        set_entity_light(tid, 0.3, 0.6, 0.9, 1.5, 180.0);
        set_entity_light_enabled(tid, false);
        set_collider_layer(tid, 2, 6);
        set_collider_trigger(tid, true);
        set_ui_text_by_id(lbl_id, "HP: 25");
        set_ui_alpha_by_id(lbl_id, 0.5);
        set_ui_visible_chars_by_id(lbl_id, 4);
        set_ui_value_by_id(slider_id, 0.8);
        set_focused_ui_by_id(slider_id);
        set_global("step", 1);
    } else {
        set_global("seen_state_after", get_entity_state(tid, "hp"));
        set_global("slider_after", get_ui_value_by_id(slider_id));
        set_ui_visible_by_id(lbl_id, false);
    }
}
"#;
        fs::write(dir.join("scripts/target.rhai"), target_src).unwrap();
        fs::write(dir.join("scripts/controller.rhai"), controller_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut target = EntityData::new_empty(0, "Target");
        target.sprite = Some(Sprite2D::default());
        target.light2d = Some(flopr_core::PointLight2D::default());
        target.collider2d = Some(Collider2D::default());
        let mut params = BTreeMap::new();
        params.insert(String::from("armor"), ScriptValue::Int(12));
        target.script = Some(Script {
            path: String::from("scripts/target.rhai"),
            params,
        });
        let tid = world.spawn_from_data(target);

        let mut lbl = EntityData::new_empty(0, "HudLbl");
        lbl.ui = Some(UiElement::default());
        let lbl_id = world.spawn_from_data(lbl);

        let mut slider = EntityData::new_empty(0, "HudSlider");
        slider.ui = Some(UiElement {
            kind: UiKind::Slider {
                value: 0.1,
                min: 0.0,
                max: 1.0,
                track_color: [0.2; 4],
                fill_color: [0.5; 4],
                knob_color: [1.0; 4],
                event: String::new(),
            },
            ..Default::default()
        });
        let slider_id = world.spawn_from_data(slider);

        let mut ctrl = EntityData::new_empty(0, "Controller");
        ctrl.sprite = Some(Sprite2D::default());
        ctrl.light2d = Some(flopr_core::PointLight2D::default());
        ctrl.script = Some(Script {
            path: String::from("scripts/controller.rhai"),
            params: BTreeMap::new(),
        });
        let ctrl_id = world.spawn_from_data(ctrl);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);
        host.step_world(&mut world, 1.0 / 60.0);

        assert_eq!(world.globals.get("seen_param"), Some(&ScriptValue::Int(12)));
        assert_eq!(world.globals.get("seen_state"), Some(&ScriptValue::Int(50)));
        assert_eq!(
            world.globals.get("seen_state_after"),
            Some(&ScriptValue::Int(25))
        );
        let sa = world
            .globals
            .get("slider_after")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((sa - 0.8).abs() < 0.01);

        let ctrl_data = world.get_entity_data(ctrl_id).unwrap();
        assert_eq!(
            ctrl_data.sprite.unwrap().shader_params,
            [0.8, 0.1, 0.2, 1.0]
        );
        assert!((ctrl_data.light2d.unwrap().radius - 250.0).abs() < 0.01);

        let t_data = world.get_entity_data(tid).unwrap();
        assert_eq!(t_data.sprite.unwrap().shader_params, [0.2, 0.3, 0.4, 0.5]);
        assert!(!t_data.light2d.unwrap().enabled);
        let tc = t_data.collider2d.unwrap();
        assert_eq!(tc.layer, 2);
        assert_eq!(tc.mask, 6);
        assert!(tc.is_trigger);

        let l_ui = world.get_entity_data(lbl_id).unwrap().ui.unwrap();
        assert!(!l_ui.visible);
        assert!((l_ui.alpha() - 0.5).abs() < 0.01);
        assert_eq!(world.focused_ui_id, Some(slider_id));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block2_blend_anim_prefab_name_and_tile_by_id() {
        let dir = std::env::temp_dir().join("flopr_script_block2_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("prefabs")).unwrap();

        let enemy_prefab = EntityData::new_empty(0, "GenericEnemy");
        fs::write(
            dir.join("prefabs/enemy.ron"),
            ron::to_string(&enemy_prefab).unwrap(),
        )
        .unwrap();

        let src = r#"
fn on_start() {
    let tid = find_id("Grid");
    set_tile_by_id(tid, 0, 0, 3);
    spawn_prefab("prefabs/enemy.ron", 40.0, 20.0, "BossAlpha");
    crossfade_anim_player("end", 0.5);
}
fn on_update(dt) {
    let tid = find_id("Grid");
    set_global("tile_val", get_tile_by_id(tid, 0, 0));
    let p = find_path_by_id(tid, 16.0, 16.0, 80.0, 16.0, false);
    set_global("path_cnt", p.len());
}
"#;
        fs::write(dir.join("scripts/ctrl.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut tm_ent = EntityData::new_empty(0, "Grid");
        let mut tm = TileMap2D::default();
        tm.solid_tiles.insert(9);
        tm_ent.tilemap = Some(tm);
        world.spawn_from_data(tm_ent);

        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("start"),
            flopr_core::AnimClip {
                duration: 1.0,
                looping: true,
                tracks: vec![flopr_core::AnimTrack {
                    target: flopr_core::AnimTrackTarget::Position,
                    keyframes: vec![flopr_core::AnimKeyframe {
                        time: 0.0,
                        value: flopr_core::KeyframeValue::Vec3([0.0, 0.0, 0.0]),
                        easing: flopr_core::EasingKind::Linear,
                    }],
                }],
                events: Vec::new(),
            },
        );
        clips.insert(
            String::from("end"),
            flopr_core::AnimClip {
                duration: 1.0,
                looping: true,
                tracks: vec![flopr_core::AnimTrack {
                    target: flopr_core::AnimTrackTarget::Position,
                    keyframes: vec![flopr_core::AnimKeyframe {
                        time: 0.0,
                        value: flopr_core::KeyframeValue::Vec3([100.0, 0.0, 0.0]),
                        easing: flopr_core::EasingKind::Linear,
                    }],
                }],
                events: Vec::new(),
            },
        );

        let mut ctrl = EntityData::new_empty(0, "Ctrl");
        ctrl.anim_player = Some(AnimationPlayer {
            clips,
            current_clip: String::from("start"),
            playing: true,
            ..Default::default()
        });
        ctrl.script = Some(Script {
            path: String::from("scripts/ctrl.rhai"),
            params: BTreeMap::new(),
        });
        let ctrl_id = world.spawn_from_data(ctrl);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.25);
        assert!(world.find_id_by_name("BossAlpha").is_some());
        let x_mid = world.get_entity_data(ctrl_id).unwrap().transform.position[0];
        assert!(x_mid > 40.0 && x_mid < 60.0);

        host.step_world(&mut world, 0.01);
        assert_eq!(world.globals.get("tile_val"), Some(&ScriptValue::Int(3)));
        assert!(
            world
                .globals
                .get("path_cnt")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                >= 3.0
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block3_shared_slot_state_cached_modules_window_and_input_api() {
        let dir = std::env::temp_dir().join("flopr_script_block3_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/math_helper.rhai"),
            "fn mul2(x) { return x * 2; }\n",
        )
        .unwrap();
        fs::write(
            dir.join("scripts/primary.rhai"),
            r#"
import "scripts/math_helper" as mh;
fn on_update(dt) {
    set_state("hp", mh::mul2(21));
}
"#,
        )
        .unwrap();
        fs::write(
            dir.join("scripts/secondary.rhai"),
            r#"
fn on_update(dt) {
    let hp = get_entity_state(self_id(), "hp");
    set_global("seen_hp", hp);
    set_entity_state_slot(self_id(), 0, "hp", hp + 8);
    set_global("after_hp", get_entity_state_slot(self_id(), 0, "hp"));
    set_fullscreen(true);
    set_vsync(false);
    set_window_size(1280, 720);
    set_cursor_visible(false);
    set_cursor_locked(true);
    set_global("cam_x", get_camera_x());
    set_global("cam_zoom", get_camera_zoom());
    set_action_bindings("jump", ["k"]);
    set_global("jump_keys", get_action_bindings("jump"));
    set_global("pad1_btn", is_gamepad_down(0, "south"));
    set_global("pad1_axis", gamepad_axis_id(1, "left_x"));
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let mut cam = EntityData::new_empty(0, "Cam");
        cam.transform.position = [12.5, 4.0, 0.0];
        cam.camera = Some(flopr_core::Camera {
            active: true,
            mode: flopr_core::CameraMode::Ortho2D { zoom: 2.0 },
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.script = Some(flopr_core::Script {
            path: String::from("scripts/primary.rhai"),
            params: BTreeMap::new(),
        });
        hero.extra_scripts = vec![flopr_core::Script {
            path: String::from("scripts/secondary.rhai"),
            params: BTreeMap::new(),
        }];
        world.spawn_from_data(hero);

        world.input.begin_frame();
        world.input.set_gamepad_button_for(0, "south", true);
        world.input.set_gamepad_axis_for(1, "left_x", 0.5);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);
        assert_eq!(world.take_window_commands().len(), 5);
        host.step_world(&mut world, 0.016);
        assert_eq!(world.take_window_commands().len(), 5);

        assert_eq!(world.globals.get("seen_hp"), Some(&ScriptValue::Int(42)));
        assert_eq!(world.globals.get("after_hp"), Some(&ScriptValue::Int(50)));
        assert!(world.fullscreen);
        assert!(!world.vsync);
        assert_eq!(world.globals.get("cam_x"), Some(&ScriptValue::Float(12.5)));
        assert_eq!(world.globals.get("cam_zoom"), Some(&ScriptValue::Float(2.0)));
        assert_eq!(
            world.get_action_bindings("jump"),
            vec![String::from("k")]
        );
        assert_eq!(world.globals.get("pad1_btn"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("pad1_axis"), Some(&ScriptValue::Float(0.5)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block4_android_touch_api_platform_and_user_data_dir() {
        let dir = std::env::temp_dir().join("flopr_script_block4_test");
        let save_dir = dir.join("user_data");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/touch.rhai"),
            r#"
fn on_update(dt) {
    set_global("t_count", touch_count());
    set_global("t_started", touches_just_started().len());
    set_global("t_ended", touches_just_ended().len());
    set_global("has_t1", is_touch_down(1));
    let t1 = get_touch(1);
    if t1 != () {
        set_global("t1_x", t1["x"]);
    }
    set_global("plat", platform());
    set_global("mobile", is_mobile());
    save_user_data("profile", #{ score: 77 });
    let loaded = load_user_data("profile");
    if loaded != () {
        set_global("saved_score", loaded["score"]);
    }
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        world.user_data_dir = Some(save_dir.clone());
        if let Some(cfg) = &mut world.project_config {
            cfg.name = String::from("AndroidTest");
        }
        let mut ent = EntityData::new_empty(0, "TouchCtrl");
        ent.script = Some(flopr_core::Script {
            path: String::from("scripts/touch.rhai"),
            params: BTreeMap::new(),
        });
        world.spawn_from_data(ent);

        world.input.on_touch_start(1, [64.0, 96.0], [6.4, 9.6]);
        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);

        assert_eq!(world.globals.get("t_count"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("t_started"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("has_t1"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("t1_x"), Some(&ScriptValue::Float(64.0)));
        assert_eq!(world.globals.get("saved_score"), Some(&ScriptValue::Int(77)));
        assert!(world.globals.contains_key("plat"));
        assert_eq!(world.globals.get("mobile"), Some(&ScriptValue::Bool(false)));
        assert!(save_dir.join("saves").exists());

        world.input.on_touch_end(1, [70.0, 100.0], [7.0, 10.0]);
        host.step_world(&mut world, 0.016);
        assert_eq!(world.globals.get("t_count"), Some(&ScriptValue::Int(0)));
        assert_eq!(world.globals.get("t_ended"), Some(&ScriptValue::Int(1)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_hover_and_dynamic_style_mutations_work() {
        let dir = std::env::temp_dir().join("flopr_script_ui_style_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/ui_ctrl.rhai"),
            r#"
fn on_update(dt) {
    let bid = find_id("HoverBtn");
    let pid = find_id("IdPanel");
    set_global("hov_name", is_ui_hovered("HoverBtn"));
    set_global("hov_id", is_ui_hovered_by_id(bid));
    set_ui_color("HoverBtn", 0.2, 0.8, 0.4, 0.9);
    set_ui_offset("HoverBtn", 24.0, 36.0);
    set_ui_size("HoverBtn", 180.0, 44.0);
    set_ui_color_by_id(pid, 0.9, 0.5, 0.1, 1.0);
    set_ui_offset_by_id(pid, 50.0, 60.0);
    set_ui_size_by_id(pid, 210.0, 90.0);
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        world.viewport_size = [800, 600];

        let mut btn = EntityData::new_empty(0, "HoverBtn");
        btn.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 10.0],
            size: [120.0, 40.0],
            kind: UiKind::Button {
                text: String::from("Ok"),
                font_size: 16.0,
                color: [0.1; 4],
                hover_color: [0.2; 4],
                text_color: [1.0; 4],
                event: String::new(),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            ..Default::default()
        });
        let btn_id = world.spawn_from_data(btn);

        let mut panel = EntityData::new_empty(0, "IdPanel");
        panel.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [100.0, 50.0],
            kind: UiKind::Panel {
                color: [0.1; 4],
                border_color: [0.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let panel_id = world.spawn_from_data(panel);

        let mut ctrl = EntityData::new_empty(0, "Ctrl");
        ctrl.script = Some(flopr_core::Script {
            path: String::from("scripts/ui_ctrl.rhai"),
            params: BTreeMap::new(),
        });
        world.spawn_from_data(ctrl);

        world.input.mouse_pos = [40.0, 40.0];
        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);
        host.step_world(&mut world, 0.016);

        assert_eq!(world.globals.get("hov_name"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("hov_id"), Some(&ScriptValue::Bool(true)));
        let b_ui = world.get_entity_data(btn_id).unwrap().ui.unwrap();
        assert_eq!(b_ui.offset, [24.0, 36.0]);
        assert_eq!(b_ui.size, [180.0, 44.0]);
        assert!(matches!(b_ui.kind, UiKind::Button { color, .. } if (color[1] - 0.8).abs() < 1e-4));
        let p_ui = world.get_entity_data(panel_id).unwrap().ui.unwrap();
        assert_eq!(p_ui.offset, [50.0, 60.0]);
        assert_eq!(p_ui.size, [210.0, 90.0]);
        assert!(matches!(p_ui.kind, UiKind::Panel { color, .. } if (color[0] - 0.9).abs() < 1e-4));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_entity_move_and_slide_ui_group_and_particle_burst_work() {
        let dir = std::env::temp_dir().join("flopr_script_m1_dx_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/driver.rhai"),
            r#"
fn on_start() {
    let puppet = find_id("Puppet");
    set_entity_flip_y(puppet, true);
    set_entity_texture(puppet, "assets/textures/alt.png");
    set_entity_layer(puppet, 7);
    set_entity_uv(puppet, 0.25, 0.5, 0.5, 0.5);
    play_anim_on(puppet, "walk");

    set_ui_group_visible("PanelRoot", false);
    tween_ui("PanelRoot", "offset_x", 120.0, 0.2, "linear");

    let burst = spawn_particle_burst(10.0, 20.0, 6, #{
        color: [1.0, 0.2, 0.1, 1.0],
        life_min: 0.08,
        life_max: 0.08,
        additive: false
    });
    set_global("burst_id", burst);

    let res_wall = move_and_slide(40.0, 20.0);
    set_global("wall_hit", res_wall["collided"]);
    set_global("wall_hit_x", res_wall["hit_x"]);
    set_global("wall_hit_name", res_wall["hit_name"]);
    set_global("after_x", get_x());
    set_global("after_y", get_y());
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut mover = EntityData::new_empty(0, "Driver");
        mover.transform.position = [0.0, 0.0, 0.0];
        mover.collider2d = Some(flopr_core::Collider2D {
            shape: flopr_core::ColliderShape2D::Box,
            half_extents: [10.0, 10.0],
            is_static: false,
            ..Default::default()
        });
        mover.script = Some(Script {
            path: String::from("scripts/driver.rhai"),
            params: BTreeMap::new(),
        });
        world.spawn_from_data(mover);

        let mut wall = EntityData::new_empty(0, "BrickWall");
        wall.transform.position = [30.0, 0.0, 0.0];
        wall.collider2d = Some(flopr_core::Collider2D {
            shape: flopr_core::ColliderShape2D::Box,
            half_extents: [10.0, 40.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(wall);

        let mut tm_ent = EntityData::new_empty(0, "WallMap");
        let mut tm = flopr_core::TileMap2D {
            tile_size: [16.0, 16.0],
            solid: true,
            ..Default::default()
        };
        tm.tiles.insert((0, 2), 1);
        tm_ent.tilemap = Some(tm);
        world.spawn_from_data(tm_ent);

        let mut puppet = EntityData::new_empty(0, "Puppet");
        puppet.sprite = Some(Sprite2D::default());
        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("walk"),
            flopr_core::SpriteAnimClip {
                start_frame: 2,
                end_frame: 5,
                fps: 10.0,
                looping: true,
            },
        );
        puppet.animation = Some(flopr_core::SpriteAnimation {
            clips,
            playing: false,
            ..Default::default()
        });
        let puppet_id = world.spawn_from_data(puppet);

        let mut ui_root = EntityData::new_empty(0, "PanelRoot");
        ui_root.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [120.0, 60.0],
            visible: true,
            ..Default::default()
        });
        let ui_root_id = world.spawn_from_data(ui_root);

        let mut ui_child = EntityData::new_empty(0, "PanelChild");
        ui_child.parent = Some(ui_root_id);
        ui_child.ui = Some(UiElement::default());
        let ui_child_id = world.spawn_from_data(ui_child);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.05);

        assert_eq!(world.globals.get("wall_hit"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("wall_hit_x"), Some(&ScriptValue::Bool(true)));
        assert_eq!(
            world.globals.get("wall_hit_name"),
            Some(&ScriptValue::String(String::from("BrickWall")))
        );
        let after_x = match world.globals.get("after_x") {
            Some(ScriptValue::Float(v)) => *v,
            _ => panic!("missing after_x"),
        };
        let after_y = match world.globals.get("after_y") {
            Some(ScriptValue::Float(v)) => *v,
            _ => panic!("missing after_y"),
        };
        assert!(after_x <= 10.05);
        assert!(after_y > 15.0);

        let p_data = world.get_entity_data(puppet_id).unwrap();
        let p_sp = p_data.sprite.unwrap();
        assert!(p_sp.flip_y);
        assert_eq!(p_sp.texture.as_deref(), Some("assets/textures/alt.png"));
        assert_eq!(p_sp.layer, 7);
        assert_eq!(p_sp.uv_offset, [0.25, 0.5]);
        assert_eq!(p_sp.uv_scale, [0.5, 0.5]);
        let p_anim = p_data.animation.unwrap();
        assert!(p_anim.playing);
        assert_eq!(p_anim.current_clip.as_deref(), Some("walk"));

        assert!(!world.get_entity_data(ui_root_id).unwrap().ui.unwrap().visible);
        assert!(!world.get_entity_data(ui_child_id).unwrap().ui.unwrap().visible);

        let burst_id = match world.globals.get("burst_id") {
            Some(ScriptValue::Int(v)) => *v as u64,
            _ => panic!("missing burst_id"),
        };
        assert!(world.get_entity_data(burst_id).is_some());

        host.step_world(&mut world, 0.2);
        assert!(
            (world.get_entity_data(ui_root_id).unwrap().ui.unwrap().offset[0] - 120.0).abs() < 1e-2
        );
        assert!(world.get_entity_data(burst_id).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage_a_c_unload_transition_and_light_cone_rhai() {
        let dir = std::env::temp_dir().join("flopr_script_stage_ac_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scenes")).unwrap();
        fs::create_dir_all(dir.join("scripts")).unwrap();

        let overlay_scene = flopr_core::SceneData {
            name: String::from("overlay"),
            entities: vec![EntityData::new_empty(100, "OverlayPanel")],
            ..Default::default()
        };
        let next_scene = flopr_core::SceneData {
            name: String::from("next"),
            entities: vec![EntityData::new_empty(200, "NextMarker")],
            ..Default::default()
        };
        fs::write(
            dir.join("scenes/overlay.ron"),
            ron::ser::to_string_pretty(&overlay_scene, Default::default()).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("scenes/next.ron"),
            ron::ser::to_string_pretty(&next_scene, Default::default()).unwrap(),
        )
        .unwrap();

        let ctrl_script = r#"
fn on_start() {
    load_scene_additive("scenes/overlay.ron");
    let lamp = find_id("SpotLamp");
    if lamp >= 0 {
        set_entity_light_cone(lamp, 90.0, 45.0, 0.15);
    }
    transition_to_scene("scenes/next.ron", 0.4);
}
fn on_update(dt) {
    set_global("tr_active", is_transitioning());
    if get_global_or("do_unload", false) {
        set_global("do_unload", false);
        unload_scene("scenes/overlay.ron");
    }
}
"#;
        fs::write(dir.join("scripts/ctrl.rhai"), ctrl_script).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut lamp = EntityData::new_empty(0, "SpotLamp");
        lamp.light2d = Some(flopr_core::PointLight2D {
            enabled: true,
            ..Default::default()
        });
        let lamp_id = world.spawn_from_data(lamp);

        let mut ctrl = EntityData::new_empty(0, "Ctrl");
        ctrl.script = Some(Script {
            path: String::from("scripts/ctrl.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(ctrl);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.05);

        assert!(world.find_id_by_name("OverlayPanel").is_some());
        let l = world.get_entity_data(lamp_id).unwrap().light2d.unwrap();
        assert!((l.cone_angle_deg - 45.0).abs() < 1e-3);
        assert!((l.direction_deg - 90.0).abs() < 1e-3);
        assert!((l.cone_softness - 0.15).abs() < 1e-3);
        assert!(world.scene_transition.is_some());

        world.globals.insert(String::from("do_unload"), ScriptValue::Bool(true));
        host.step_world(&mut world, 0.05);

        assert_eq!(world.globals.get("tr_active"), Some(&ScriptValue::Bool(true)));
        assert!(world.find_id_by_name("OverlayPanel").is_none());

        host.step_world(&mut world, 0.12);
        assert!(world.find_id_by_name("NextMarker").is_some());
        assert!(matches!(world.take_audio_commands().as_slice(), [flopr_core::AudioCommand::ResetSpatial3D]));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reloading_same_scene_resets_non_persistent_script_state_and_reruns_on_start() {
        let dir = std::env::temp_dir().join("flopr_script_reload_reset_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("scenes")).unwrap();

        fs::write(
            dir.join("scripts/player.rhai"),
            r#"
fn on_start() {
    set_state("won", false);
    set_global("player_starts", get_global_or("player_starts", 0) + 1);
}
fn on_update(dt) {
    if get_global_or("win_now", false) {
        set_global("win_now", false);
        set_state("won", true);
    }
    set_global("player_won", get_state_or("won", false));
    if get_global_or("do_reload", false) {
        set_global("do_reload", false);
        load_scene("scenes/main.ron");
    }
}
"#,
        )
        .unwrap();

        fs::write(
            dir.join("scripts/mgr.rhai"),
            r#"
fn on_start() {
    set_state("runs", 42);
    set_global("mgr_starts", get_global_or("mgr_starts", 0) + 1);
}
fn on_update(dt) {
    set_global("mgr_runs", get_state_or("runs", 0));
}
"#,
        )
        .unwrap();

        let mut player = EntityData::new_empty(17, "Player");
        player.script = Some(Script {
            path: String::from("scripts/player.rhai"),
            params: Default::default(),
        });
        let scene = SceneData {
            name: String::from("Main"),
            entities: vec![player],
            ..Default::default()
        };
        fs::write(
            dir.join("scenes/main.ron"),
            ron::ser::to_string_pretty(&scene, Default::default()).unwrap(),
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        world.load_scene("scenes/main.ron").unwrap();
        let mut mgr = EntityData::new_empty(1, "Manager");
        mgr.persistent = true;
        mgr.script = Some(Script {
            path: String::from("scripts/mgr.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(mgr);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);
        assert_eq!(world.globals.get("player_starts"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("mgr_starts"), Some(&ScriptValue::Int(1)));

        world.globals.insert(String::from("win_now"), ScriptValue::Bool(true));
        host.step_world(&mut world, 0.016);
        assert_eq!(world.globals.get("player_won"), Some(&ScriptValue::Bool(true)));

        world.globals.insert(String::from("do_reload"), ScriptValue::Bool(true));
        host.step_world(&mut world, 0.016);
        host.step_world(&mut world, 0.016);

        assert_eq!(world.globals.get("player_starts"), Some(&ScriptValue::Int(2)));
        assert_eq!(world.globals.get("player_won"), Some(&ScriptValue::Bool(false)));
        assert_eq!(world.globals.get("mgr_starts"), Some(&ScriptValue::Int(1)));
        assert_eq!(world.globals.get("mgr_runs"), Some(&ScriptValue::Int(42)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn math_helpers_work_in_rhai() {
        let dir = std::env::temp_dir().join("flopr_script_math_helpers_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/math.rhai"),
            r#"
fn on_start() {
    set_global("cf", clamp(12.5, 0.0, 5.0));
    set_global("ci", clamp(-3, 0, 10));
    set_global("lr", lerp(10.0, 20.0, 0.25));
    set_global("mt", move_toward(2.0, 10.0, 3.0));
    set_global("ss", smoothstep(0.0, 10.0, 5.0));
    set_global("at", atan2(1.0, 0.0));
    set_global("sg", sign(-7.5));
    set_global("sgi", sign(42));
    set_global("al", angle_lerp_deg(350.0, 10.0, 0.5));
}
"#,
        )
        .unwrap();
        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let mut ent = EntityData::new_empty(1, "MathProbe");
        ent.script = Some(Script {
            path: String::from("scripts/math.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(ent);
        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);
        assert_eq!(world.globals.get("cf"), Some(&ScriptValue::Float(5.0)));
        assert_eq!(world.globals.get("ci"), Some(&ScriptValue::Int(0)));
        assert_eq!(world.globals.get("lr"), Some(&ScriptValue::Float(12.5)));
        assert_eq!(world.globals.get("mt"), Some(&ScriptValue::Float(5.0)));
        assert_eq!(world.globals.get("ss"), Some(&ScriptValue::Float(0.5)));
        let at = match world.globals.get("at") {
            Some(ScriptValue::Float(v)) => *v,
            other => panic!("unexpected atan2 result: {other:?}"),
        };
        assert!((at - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(world.globals.get("sg"), Some(&ScriptValue::Float(-1.0)));
        assert_eq!(world.globals.get("sgi"), Some(&ScriptValue::Int(1)));
        let al = match world.globals.get("al") {
            Some(ScriptValue::Float(v)) => *v,
            other => panic!("unexpected angle_lerp_deg result: {other:?}"),
        };
        assert!((al - 360.0).abs() < 1e-6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mouse_delta_window_focus_and_cursor_state_work_in_rhai() {
        let dir = std::env::temp_dir().join("flopr_script_mouse_focus_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/probe.rhai"),
            r#"
fn on_start() {
    set_cursor_locked(true);
    set_cursor_visible(false);
    set_global("locked_same", is_cursor_locked());
    set_global("vis_same", is_cursor_visible());
}
fn on_update(dt) {
    set_global("dx", mouse_delta_x());
    set_global("dy", mouse_delta_y());
    set_global("focused", is_window_focused());
    set_global("lost", is_focus_just_lost());
    set_global("gained", is_focus_just_gained());
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let mut ent = EntityData::new_empty(1, "Probe");
        ent.script = Some(Script {
            path: String::from("scripts/probe.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(ent);

        let mut host = ScriptHost::new();
        world.input.add_mouse_delta(18.0, -7.5);
        world.input.set_window_focused(false);
        host.step_world(&mut world, 1.0 / 60.0);

        assert_eq!(world.globals.get("locked_same"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("vis_same"), Some(&ScriptValue::Bool(false)));
        assert_eq!(world.globals.get("dx"), Some(&ScriptValue::Float(18.0)));
        assert_eq!(world.globals.get("dy"), Some(&ScriptValue::Float(-7.5)));
        assert_eq!(world.globals.get("focused"), Some(&ScriptValue::Bool(false)));
        assert_eq!(world.globals.get("lost"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("gained"), Some(&ScriptValue::Bool(false)));
        assert!(world.cursor_locked);
        assert!(!world.cursor_visible);

        world.input.set_window_focused(true);
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(world.globals.get("dx"), Some(&ScriptValue::Float(0.0)));
        assert_eq!(world.globals.get("focused"), Some(&ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("lost"), Some(&ScriptValue::Bool(false)));
        assert_eq!(world.globals.get("gained"), Some(&ScriptValue::Bool(true)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_micro_interactions_and_progress_trail_from_rhai() {
        let dir = std::env::temp_dir().join(format!("flopr_ui_fx_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::write(
            dir.join("scripts/ui_fx.rhai"),
            r#"
fn on_update(dt) {
    ui_punch_scale("HpBar", 1.3, 0.25);
    ui_shake("HpBar", 4.0, 0.25);
    ui_flash("HpBar", [1.0, 0.25, 0.2, 0.9], 0.25);
    set_ui_progress_trail("HpBar", 35.0, 100.0, 0.72);
    ui_flash("Badge", 0.95, 0.85, 0.2, 1.0, 0.2);
}
"#,
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.playing = true;
        world.project_root = Some(dir.clone());

        let mut bar = EntityData::new_empty(0, "HpBar");
        bar.ui = Some(UiElement {
            kind: UiKind::ProgressBar {
                value: 100.0,
                max: 100.0,
                fill_color: [0.85, 0.2, 0.2, 1.0],
                bg_color: [0.1, 0.1, 0.12, 0.9],
                trail_value: None,
                trail_color: [0.95, 0.9, 0.78, 0.85],
                segments: 5,
                slant_deg: 12.0,
            },
            ..Default::default()
        });
        let bar_id = world.spawn_from_data(bar);

        let mut badge = EntityData::new_empty(0, "Badge");
        badge.ui = Some(UiElement::default());
        let badge_id = world.spawn_from_data(badge);

        let mut driver = EntityData::new_empty(0, "Driver");
        driver.script = Some(Script {
            path: String::from("scripts/ui_fx.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(driver);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);

        let motion = world.ui_motion(bar_id).expect("HpBar should have active ui_motion FX");
        assert!(motion.scale_multiplier() > 1.2);
        assert!(motion.flash_tint().is_some());
        assert!(world.ui_motion(badge_id).and_then(|m| m.flash_tint()).is_some());

        let bar_ent = *world.id_to_entity.get(&bar_id).unwrap();
        let ui = world.ecs.get::<&UiElement>(bar_ent).unwrap();
        match ui.kind {
            UiKind::ProgressBar {
                value,
                max,
                trail_value,
                ..
            } => {
                assert!((value - 35.0).abs() < 1e-3);
                assert!((max - 100.0).abs() < 1e-3);
                assert!((trail_value.unwrap() - 0.72).abs() < 1e-3);
            }
            _ => panic!("expected ProgressBar"),
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
