use crate::components::{
    AnimationPlayer, AudioCommand, Camera, CameraAspectMode, CameraMode, Collider2D, EasingKind,
    EntityData, EntityMeta, ExtraScripts, LogEntry, LogLevel, Mesh3D, ParticleEmitter2D,
    PointLight2D, PostProcessSettings, PrefabData, ProjectConfig, RigidBody2D, SceneData, Script,
    ScriptTimer, ScriptTween, ScriptValue, Sprite2D, SpriteAnimation, TileMap2D, Transform,
    TweenProperty, UiElement, UiKind, Velocity, ViewMode, WindowCommand, default_gravity,
    default_input_map,
};
use crate::input::InputState;
use crate::pack::AssetPack;
use crate::physics::{CollisionEvent, TriggerEvent};
use glam::Mat4;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("RON serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("RON deserialize error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[error("Entity {0} not found")]
    EntityNotFound(u64),
    #[error("Invalid parent relationship: {0}")]
    InvalidHierarchy(String),
    #[error("No project loaded")]
    NoProjectLoaded,
    #[error("Asset pack error: {0}")]
    Pack(String),
}

pub type CoreResult<T> = Result<T, CoreError>;

pub struct EngineWorld {
    pub ecs: hecs::World,
    pub id_to_entity: HashMap<u64, hecs::Entity>,
    pub next_id: u64,
    pub scene_name: String,
    pub view_mode: ViewMode,
    pub ambient_color: [f32; 3],
    pub light_dir: [f32; 3],
    pub light2d_ambient: Option<[f32; 4]>,
    pub post_process: PostProcessSettings,
    pub gravity: [f32; 2],
    pub input_map: BTreeMap<String, Vec<String>>,
    pub viewport_size: [u32; 2],
    pub tick: u64,
    pub elapsed: f64,
    pub time_scale: f32,
    pub quit_requested: bool,
    pub rng_state: u64,
    pub camera_shake_time: f32,
    pub camera_shake_duration: f32,
    pub camera_shake_intensity: f32,
    pub camera_shake_offset: [f32; 2],
    pub playing: bool,
    pub input: InputState,
    pub collision_events: Vec<CollisionEvent>,
    pub collision_enter_events: Vec<CollisionEvent>,
    pub collision_exit_events: Vec<(u64, u64)>,
    pub trigger_events: Vec<TriggerEvent>,
    pub trigger_enter_events: Vec<TriggerEvent>,
    pub trigger_exit_events: Vec<(u64, u64)>,
    pub(crate) prev_collisions: BTreeSet<(u64, u64)>,
    pub(crate) prev_triggers: BTreeSet<(u64, u64)>,
    pub globals: BTreeMap<String, ScriptValue>,
    pub pending_events: Vec<(String, String)>,
    pub timers: Vec<ScriptTimer>,
    pub tweens: Vec<ScriptTween>,
    pub next_runtime_handle: u64,
    pub pending_scene_load: Option<String>,
    pub pending_additive_scenes: Vec<String>,
    pub pending_audio: Vec<AudioCommand>,
    pub pending_window: Vec<WindowCommand>,
    pub fullscreen: bool,
    pub vsync: bool,
    pub scene_generation: u64,
    pub clicked_ui_buttons: BTreeSet<String>,
    pub hovered_ui_elements: BTreeSet<String>,
    pub hovered_ui_ids: BTreeSet<u64>,
    pub focused_ui_id: Option<u64>,
    pub logs: VecDeque<LogEntry>,
    pub project_root: Option<PathBuf>,
    pub user_data_dir: Option<PathBuf>,
    pub asset_pack: Option<Arc<AssetPack>>,
    pub project_config: Option<ProjectConfig>,
    pub active_scene_path: Option<PathBuf>,
    max_logs: usize,
}

impl Default for EngineWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineWorld {
    pub fn new() -> Self {
        Self {
            ecs: hecs::World::new(),
            id_to_entity: HashMap::new(),
            next_id: 1,
            scene_name: String::from("Main"),
            view_mode: ViewMode::Mode2D,
            ambient_color: [0.22, 0.24, 0.30],
            light_dir: [-0.4, -0.8, -0.5],
            light2d_ambient: None,
            post_process: PostProcessSettings::default(),
            gravity: default_gravity(),
            input_map: default_input_map(),
            viewport_size: [800, 600],
            tick: 0,
            elapsed: 0.0,
            time_scale: 1.0,
            quit_requested: false,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            camera_shake_time: 0.0,
            camera_shake_duration: 0.0,
            camera_shake_intensity: 0.0,
            camera_shake_offset: [0.0, 0.0],
            playing: false,
            input: InputState::default(),
            collision_events: Vec::new(),
            collision_enter_events: Vec::new(),
            collision_exit_events: Vec::new(),
            trigger_events: Vec::new(),
            trigger_enter_events: Vec::new(),
            trigger_exit_events: Vec::new(),
            prev_collisions: BTreeSet::new(),
            prev_triggers: BTreeSet::new(),
            globals: BTreeMap::new(),
            pending_events: Vec::new(),
            timers: Vec::new(),
            tweens: Vec::new(),
            next_runtime_handle: 1,
            pending_scene_load: None,
            pending_additive_scenes: Vec::new(),
            pending_audio: Vec::new(),
            pending_window: Vec::new(),
            fullscreen: false,
            vsync: true,
            scene_generation: 0,
            clicked_ui_buttons: BTreeSet::new(),
            hovered_ui_elements: BTreeSet::new(),
            hovered_ui_ids: BTreeSet::new(),
            focused_ui_id: None,
            logs: VecDeque::with_capacity(256),
            project_root: None,
            user_data_dir: None,
            asset_pack: None,
            project_config: None,
            active_scene_path: None,
            max_logs: 500,
        }
    }

    pub fn log(&mut self, level: LogLevel, source: impl Into<String>, message: impl Into<String>) {
        if self.logs.len() >= self.max_logs {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry {
            tick: self.tick,
            level,
            source: source.into(),
            message: message.into(),
        });
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
    }

    pub fn queue_audio(&mut self, cmd: AudioCommand) {
        self.pending_audio.push(cmd);
    }

    pub fn take_audio_commands(&mut self) -> Vec<AudioCommand> {
        std::mem::take(&mut self.pending_audio)
    }

    pub fn queue_window(&mut self, cmd: WindowCommand) {
        match &cmd {
            WindowCommand::SetFullscreen(on) => self.fullscreen = *on,
            WindowCommand::SetVsync(on) => self.vsync = *on,
            _ => {}
        }
        self.pending_window.push(cmd);
    }

    pub fn take_window_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.pending_window)
    }

    pub fn set_action_bindings(&mut self, action: String, keys: Vec<String>) {
        let trimmed = action.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let norm: Vec<String> = keys
            .into_iter()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        self.input_map.insert(trimmed, norm);
    }

    pub fn get_action_bindings(&self, action: &str) -> Vec<String> {
        self.input_map.get(action).cloned().unwrap_or_default()
    }

    pub fn clear_runtime_events(&mut self) {
        self.time_scale = 1.0;
        self.quit_requested = false;
        self.camera_shake_time = 0.0;
        self.camera_shake_duration = 0.0;
        self.camera_shake_intensity = 0.0;
        self.camera_shake_offset = [0.0, 0.0];
        self.collision_events.clear();
        self.collision_enter_events.clear();
        self.collision_exit_events.clear();
        self.trigger_events.clear();
        self.trigger_enter_events.clear();
        self.trigger_exit_events.clear();
        self.prev_collisions.clear();
        self.prev_triggers.clear();
        self.timers.clear();
        self.tweens.clear();
    }

    pub fn emit_particle_burst(&mut self, id: u64, count: u32) {
        if count == 0 {
            return;
        }
        if let Some(&ent) = self.id_to_entity.get(&id) {
            if let Ok(mut em) = self.ecs.get::<&mut ParticleEmitter2D>(ent) {
                em.burst_queue = em.burst_queue.saturating_add(count);
            }
        }
    }

    pub fn start_timer(
        &mut self,
        owner_id: u64,
        name: String,
        duration: f32,
        repeating: bool,
        event_name: String,
        event_data: String,
    ) {
        let dur = duration.max(0.001);
        self.timers
            .retain(|t| !(t.owner_id == owner_id && t.name == name));
        let id = self.next_runtime_handle;
        self.next_runtime_handle += 1;
        self.timers.push(ScriptTimer {
            id,
            owner_id,
            name,
            remaining: dur,
            duration: dur,
            repeating,
            event_name,
            event_data,
        });
    }

    pub fn cancel_timer(&mut self, owner_id: u64, name: &str) {
        self.timers
            .retain(|t| !(t.owner_id == owner_id && t.name == name));
    }

    pub fn has_timer(&self, owner_id: u64, name: &str) -> bool {
        self.timers
            .iter()
            .any(|t| t.owner_id == owner_id && t.name == name)
    }

    pub fn start_tween(
        &mut self,
        entity_id: u64,
        property: TweenProperty,
        to: f32,
        duration: f32,
        easing: EasingKind,
    ) {
        let Some(&ent) = self.id_to_entity.get(&entity_id) else {
            return;
        };
        let from = match property {
            TweenProperty::PosX => self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| t.position[0])
                .unwrap_or(0.0),
            TweenProperty::PosY => self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| t.position[1])
                .unwrap_or(0.0),
            TweenProperty::RotZ => self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| t.rotation_deg[2])
                .unwrap_or(0.0),
            TweenProperty::ScaleX => self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| t.scale[0])
                .unwrap_or(1.0),
            TweenProperty::ScaleY => self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| t.scale[1])
                .unwrap_or(1.0),
            TweenProperty::Alpha => self
                .ecs
                .get::<&Sprite2D>(ent)
                .map(|s| s.color[3])
                .ok()
                .or_else(|| self.ecs.get::<&Mesh3D>(ent).map(|m| m.color[3]).ok())
                .or_else(|| self.ecs.get::<&UiElement>(ent).map(|u| u.alpha()).ok())
                .unwrap_or(1.0),
            TweenProperty::ColorR => self
                .ecs
                .get::<&Sprite2D>(ent)
                .map(|s| s.color[0])
                .ok()
                .or_else(|| self.ecs.get::<&Mesh3D>(ent).map(|m| m.color[0]).ok())
                .unwrap_or(1.0),
            TweenProperty::ColorG => self
                .ecs
                .get::<&Sprite2D>(ent)
                .map(|s| s.color[1])
                .ok()
                .or_else(|| self.ecs.get::<&Mesh3D>(ent).map(|m| m.color[1]).ok())
                .unwrap_or(1.0),
            TweenProperty::ColorB => self
                .ecs
                .get::<&Sprite2D>(ent)
                .map(|s| s.color[2])
                .ok()
                .or_else(|| self.ecs.get::<&Mesh3D>(ent).map(|m| m.color[2]).ok())
                .unwrap_or(1.0),
        };
        self.tweens
            .retain(|tw| !(tw.entity_id == entity_id && tw.property == property));
        let dur = duration.max(0.0);
        if dur <= 0.0001 {
            self.apply_tween_value(entity_id, property, to);
            return;
        }
        let id = self.next_runtime_handle;
        self.next_runtime_handle += 1;
        self.tweens.push(ScriptTween {
            id,
            entity_id,
            property,
            from,
            to,
            elapsed: 0.0,
            duration: dur,
            easing,
        });
    }

    pub fn cancel_tweens_for(&mut self, entity_id: u64) {
        self.tweens.retain(|tw| tw.entity_id != entity_id);
    }

    pub(crate) fn apply_tween_value(&mut self, entity_id: u64, property: TweenProperty, val: f32) {
        let Some(&ent) = self.id_to_entity.get(&entity_id) else {
            return;
        };
        match property {
            TweenProperty::PosX => {
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.position[0] = val;
                }
            }
            TweenProperty::PosY => {
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.position[1] = val;
                }
            }
            TweenProperty::RotZ => {
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.rotation_deg[2] = val;
                }
            }
            TweenProperty::ScaleX => {
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.scale[0] = val;
                }
            }
            TweenProperty::ScaleY => {
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.scale[1] = val;
                }
            }
            TweenProperty::Alpha => {
                if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(ent) {
                    sp.color[3] = val;
                }
                if let Ok(mut m) = self.ecs.get::<&mut Mesh3D>(ent) {
                    m.color[3] = val;
                }
                if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(ent) {
                    ui.set_alpha(val);
                }
            }
            TweenProperty::ColorR => {
                if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(ent) {
                    sp.color[0] = val;
                }
                if let Ok(mut m) = self.ecs.get::<&mut Mesh3D>(ent) {
                    m.color[0] = val;
                }
            }
            TweenProperty::ColorG => {
                if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(ent) {
                    sp.color[1] = val;
                }
                if let Ok(mut m) = self.ecs.get::<&mut Mesh3D>(ent) {
                    m.color[1] = val;
                }
            }
            TweenProperty::ColorB => {
                if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(ent) {
                    sp.color[2] = val;
                }
                if let Ok(mut m) = self.ecs.get::<&mut Mesh3D>(ent) {
                    m.color[2] = val;
                }
            }
        }
    }

    pub fn seed_rng(&mut self, seed: u64) {
        self.rng_state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
    }

    pub fn next_random_u64(&mut self) -> u64 {
        let mut x = if self.rng_state == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            self.rng_state
        };
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn rand_f64(&mut self) -> f64 {
        let bits = self.next_random_u64() >> 11;
        (bits as f64) / ((1u64 << 53) as f64)
    }

    pub fn rand_range(&mut self, min: f64, max: f64) -> f64 {
        if max <= min {
            min
        } else {
            min + (max - min) * self.rand_f64()
        }
    }

    pub fn rand_int(&mut self, min: i64, max: i64) -> i64 {
        if max <= min {
            return min;
        }
        let span = (max as i128 - min as i128 + 1) as u128;
        let r = (self.next_random_u64() as u128) % span;
        (min as i128 + r as i128) as i64
    }

    pub fn trigger_camera_shake(&mut self, intensity: f32, duration: f32) {
        let dur = duration.max(0.0);
        if dur <= 0.0 || intensity <= 0.0 {
            self.camera_shake_time = 0.0;
            self.camera_shake_duration = 0.0;
            self.camera_shake_intensity = 0.0;
            self.camera_shake_offset = [0.0, 0.0];
        } else {
            self.camera_shake_time = dur;
            self.camera_shake_duration = dur;
            self.camera_shake_intensity = intensity;
        }
    }

    pub fn ui_reference_size(&self) -> [f32; 2] {
        self.project_config
            .as_ref()
            .map(|c| c.ui_reference_size)
            .unwrap_or([0.0, 0.0])
    }

    pub fn default_ui_font(&self) -> Option<&str> {
        self.project_config
            .as_ref()
            .and_then(|c| c.default_font.as_deref())
            .filter(|s| !s.trim().is_empty())
    }

    pub fn read_project_bytes(&self, rel: &str) -> CoreResult<Vec<u8>> {
        if let Some(pack) = &self.asset_pack
            && let Some(bytes) = pack.read_bytes(rel)
        {
            return Ok(bytes.to_vec());
        }
        let p = PathBuf::from(rel);
        let target = if p.is_absolute() {
            p
        } else {
            let root = self.project_root.as_ref().ok_or(CoreError::NoProjectLoaded)?;
            root.join(p)
        };
        Ok(fs::read(target)?)
    }

    pub fn read_project_string(&self, rel: &str) -> CoreResult<String> {
        let bytes = self.read_project_bytes(rel)?;
        String::from_utf8(bytes).map_err(|e| CoreError::Pack(format!("Invalid UTF-8 in {rel}: {e}")))
    }

    pub fn open_pack(&mut self, pack_path: impl AsRef<Path>) -> CoreResult<()> {
        let path = pack_path.as_ref();
        let pack = Arc::new(AssetPack::from_file(path)?);
        let root = path.parent().map(Path::to_path_buf);
        self.apply_loaded_pack(pack, root)?;
        self.log(
            LogLevel::Info,
            "core",
            format!("Opened asset pack {}", path.display()),
        );
        Ok(())
    }

    pub fn open_pack_bytes(&mut self, bytes: &[u8]) -> CoreResult<()> {
        let pack = Arc::new(AssetPack::from_bytes(bytes)?);
        self.apply_loaded_pack(pack, None)?;
        self.log(
            LogLevel::Info,
            "core",
            String::from("Opened in-memory asset pack"),
        );
        Ok(())
    }

    pub fn open_pack_manifest_only(
        &mut self,
        pack: Arc<AssetPack>,
        project_root: Option<PathBuf>,
    ) -> CoreResult<String> {
        let raw_manifest = pack
            .read_string("project.ron")
            .ok_or_else(|| CoreError::Pack(String::from("Missing project.ron in pack")))?;
        let config: ProjectConfig = ron::from_str(&raw_manifest)?;
        let scene_rel = config.start_scene.clone();
        self.gravity = config.gravity;
        self.input_map = config.input_map.clone();
        self.fullscreen = config.fullscreen;
        self.vsync = config.vsync;
        self.project_root = project_root;
        self.asset_pack = Some(pack);
        self.project_config = Some(config);
        self.globals.clear();
        self.pending_events.clear();
        self.pending_scene_load = None;
        self.pending_additive_scenes.clear();
        self.pending_audio.clear();
        self.clicked_ui_buttons.clear();
        self.hovered_ui_elements.clear();
        self.hovered_ui_ids.clear();
        self.clear_runtime_events();
        Ok(scene_rel)
    }

    fn apply_loaded_pack(
        &mut self,
        pack: Arc<AssetPack>,
        project_root: Option<PathBuf>,
    ) -> CoreResult<()> {
        let scene_rel = self.open_pack_manifest_only(pack, project_root)?;
        self.load_scene(&scene_rel)
    }

    pub fn load_scene(&mut self, rel: &str) -> CoreResult<()> {
        let raw = self.read_project_string(rel)?;
        let scene: SceneData = ron::from_str(&raw)?;
        self.load_scene_data_preserving_persistent(&scene);
        self.active_scene_path = self.project_root.as_ref().map(|r| r.join(rel));
        Ok(())
    }

    pub fn load_scene_additive(&mut self, rel: &str) -> CoreResult<Vec<u64>> {
        let raw = self.read_project_string(rel)?;
        let scene: SceneData = ron::from_str(&raw)?;
        let mut old_to_new: HashMap<u64, u64> = HashMap::with_capacity(scene.entities.len());
        let mut new_ids = Vec::with_capacity(scene.entities.len());
        for ent in &scene.entities {
            let new_id = self.allocate_id();
            old_to_new.insert(ent.id, new_id);
            new_ids.push(new_id);
        }
        for mut ent in scene.entities {
            ent.id = old_to_new[&ent.id];
            ent.parent = ent.parent.and_then(|pid| old_to_new.get(&pid).copied());
            self.insert_entity_data(ent);
        }
        Ok(new_ids)
    }

    pub fn load_scene_data_preserving_persistent(&mut self, scene: &SceneData) {
        let mut persistent_roots: Vec<u64> = Vec::new();
        for meta in self.ecs.query::<&EntityMeta>().iter() {
            if meta.persistent {
                persistent_roots.push(meta.id);
            }
        }
        if persistent_roots.is_empty() {
            self.load_scene_data(scene);
            return;
        }
        let mut keep_ids: BTreeSet<u64> = BTreeSet::new();
        let mut queue: VecDeque<u64> = VecDeque::from(persistent_roots);
        while let Some(curr) = queue.pop_front() {
            if !keep_ids.insert(curr) {
                continue;
            }
            for child in self.children_of(Some(curr)) {
                queue.push_back(child);
            }
        }
        let mut preserved: Vec<EntityData> = keep_ids
            .iter()
            .filter_map(|id| self.get_entity_data(*id))
            .collect();
        preserved.sort_by_key(|e| e.id);

        let saved_timers: Vec<ScriptTimer> = self
            .timers
            .iter()
            .filter(|t| keep_ids.contains(&t.owner_id))
            .cloned()
            .collect();
        let saved_tweens: Vec<ScriptTween> = self
            .tweens
            .iter()
            .filter(|tw| keep_ids.contains(&tw.entity_id))
            .cloned()
            .collect();
        let saved_prev_cols: BTreeSet<(u64, u64)> = self
            .prev_collisions
            .iter()
            .copied()
            .filter(|&(a, b)| keep_ids.contains(&a) && keep_ids.contains(&b))
            .collect();
        let saved_prev_trigs: BTreeSet<(u64, u64)> = self
            .prev_triggers
            .iter()
            .copied()
            .filter(|&(a, b)| keep_ids.contains(&a) && keep_ids.contains(&b))
            .collect();
        let saved_time_scale = self.time_scale;

        let preserved_ids: BTreeSet<u64> = preserved.iter().map(|e| e.id).collect();
        let max_preserved = preserved_ids.iter().copied().max().unwrap_or(0);
        let max_scene = scene.entities.iter().map(|e| e.id).max().unwrap_or(0);
        let mut next_free = max_preserved.max(max_scene) + 1;

        let mut remap: HashMap<u64, u64> = HashMap::new();
        for ent in &scene.entities {
            if preserved_ids.contains(&ent.id) {
                remap.insert(ent.id, next_free);
                next_free += 1;
            }
        }

        if remap.is_empty() {
            self.load_scene_data(scene);
        } else {
            let mut adjusted = scene.clone();
            for ent in &mut adjusted.entities {
                if let Some(&new_id) = remap.get(&ent.id) {
                    ent.id = new_id;
                }
                if let Some(pid) = ent.parent {
                    if let Some(&new_pid) = remap.get(&pid) {
                        ent.parent = Some(new_pid);
                    }
                }
            }
            self.load_scene_data(&adjusted);
        }

        for p in preserved {
            let pid = p.id;
            if let Some(parent) = p.parent
                && !preserved_ids.contains(&parent)
            {
                let mut p_detached = p;
                p_detached.parent = None;
                self.insert_entity_data(p_detached);
            } else {
                self.insert_entity_data(p);
            }
            if pid >= self.next_id {
                self.next_id = pid + 1;
            }
        }

        self.timers = saved_timers;
        self.tweens = saved_tweens;
        self.prev_collisions = saved_prev_cols;
        self.prev_triggers = saved_prev_trigs;
        self.time_scale = saved_time_scale;
    }

    pub fn camera_target_aspect(&self, cam: &Camera) -> f32 {
        if let (Some(vw), Some(vh)) = (
            cam.virtual_width.filter(|&w| w > 1.0),
            cam.virtual_height.filter(|&h| h > 1.0),
        ) {
            return vw / vh;
        }
        let ref_size = self.ui_reference_size();
        if ref_size[0] > 1.0 && ref_size[1] > 1.0 {
            return ref_size[0] / ref_size[1];
        }
        16.0 / 9.0
    }

    pub fn compute_camera_viewport_rect(&self, width: f32, height: f32) -> [f32; 4] {
        let w = width.max(1.0);
        let h = height.max(1.0);
        if let Some((_, cam)) = self.active_camera()
            && matches!(cam.mode, CameraMode::Ortho2D { .. })
            && cam.aspect_mode == CameraAspectMode::Fit
        {
            let target_aspect = self.camera_target_aspect(&cam);
            let cur_aspect = w / h;
            if cur_aspect > target_aspect {
                let vw = (h * target_aspect).max(1.0);
                let vx = (w - vw) * 0.5;
                return [vx, 0.0, vw, h];
            }
            let vh = (w / target_aspect).max(1.0);
            let vy = (h - vh) * 0.5;
            return [0.0, vy, w, vh];
        }
        [0.0, 0.0, w, h]
    }

    pub fn resolve_all_ui_rects(&self, viewport_w: f32, viewport_h: f32) -> HashMap<u64, ([f32; 4], f32)> {
        let bounds = self.compute_camera_viewport_rect(viewport_w, viewport_h);
        let ref_size = self.ui_reference_size();
        let scale = if ref_size[0] > 0.0 && ref_size[1] > 0.0 {
            (bounds[2] / ref_size[0])
                .min(bounds[3] / ref_size[1])
                .max(0.1)
        } else {
            1.0
        };

        let mut ui_nodes: HashMap<u64, (Option<u64>, UiElement)> = HashMap::new();
        for (meta, ui) in self.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
            if ui.visible && self.is_entity_active_in_hierarchy(meta.id) {
                ui_nodes.insert(meta.id, (meta.parent, ui.clone()));
            }
        }

        let mut children_map: HashMap<Option<u64>, Vec<(i32, u64)>> = HashMap::new();
        for (&id, (parent, ui)) in &ui_nodes {
            let ui_parent = parent.filter(|pid| ui_nodes.contains_key(pid));
            children_map
                .entry(ui_parent)
                .or_default()
                .push((ui.layer, id));
        }
        for list in children_map.values_mut() {
            list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        }

        let mut resolved = HashMap::new();
        if let Some(roots) = children_map.get(&None) {
            for &(_, root_id) in roots {
                if let Some((_, ui)) = ui_nodes.get(&root_id) {
                    let rect = ui.resolve_rect_in_bounds(bounds, scale);
                    resolved.insert(root_id, (rect, scale));
                    layout_ui_children(root_id, rect, scale, &ui_nodes, &children_map, &mut resolved, 0);
                }
            }
        }
        resolved
    }

    pub fn resolve_ui_clip_rects(
        &self,
        resolved: &HashMap<u64, ([f32; 4], f32)>,
    ) -> HashMap<u64, [f32; 4]> {
        let mut clips = HashMap::new();
        for &id in resolved.keys() {
            let mut acc: Option<[f32; 4]> = None;
            let mut cursor = self
                .id_to_entity
                .get(&id)
                .and_then(|ent| self.ecs.get::<&EntityMeta>(*ent).ok())
                .and_then(|m| m.parent);
            let mut steps = 0usize;
            while let Some(pid) = cursor {
                if steps >= 32 {
                    break;
                }
                steps += 1;
                let Some(&pent) = self.id_to_entity.get(&pid) else {
                    break;
                };
                if let Some(&(prect, _)) = resolved.get(&pid)
                    && let Ok(pui) = self.ecs.get::<&UiElement>(pent)
                    && matches!(pui.kind, UiKind::ScrollContainer { .. })
                {
                    acc = Some(match acc {
                        None => prect,
                        Some(cur) => {
                            let x0 = cur[0].max(prect[0]);
                            let y0 = cur[1].max(prect[1]);
                            let x1 = (cur[0] + cur[2]).min(prect[0] + prect[2]);
                            let y1 = (cur[1] + cur[3]).min(prect[1] + prect[3]);
                            [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
                        }
                    });
                }
                cursor = self
                    .ecs
                    .get::<&EntityMeta>(pent)
                    .ok()
                    .and_then(|m| m.parent);
            }
            if let Some(clip) = acc {
                clips.insert(id, clip);
            }
        }
        clips
    }

    pub fn peek_project_config_dir(root: impl AsRef<Path>) -> CoreResult<ProjectConfig> {
        let manifest_path = root.as_ref().join("project.ron");
        let raw = fs::read_to_string(&manifest_path)?;
        Ok(ron::from_str(&raw)?)
    }

    pub fn open_project_manifest_only(&mut self, root: impl AsRef<Path>) -> CoreResult<String> {
        let root_path = root.as_ref().to_path_buf();
        let config = Self::peek_project_config_dir(&root_path)?;
        let scene_rel = config.start_scene.clone();
        self.gravity = config.gravity;
        self.input_map = config.input_map.clone();
        self.fullscreen = config.fullscreen;
        self.vsync = config.vsync;
        self.project_root = Some(root_path);
        self.asset_pack = None;
        self.project_config = Some(config);
        self.globals.clear();
        self.pending_events.clear();
        self.pending_scene_load = None;
        self.pending_additive_scenes.clear();
        self.pending_audio.clear();
        self.clicked_ui_buttons.clear();
        self.hovered_ui_elements.clear();
        self.hovered_ui_ids.clear();
        self.clear_runtime_events();
        Ok(scene_rel)
    }

    pub fn open_project(&mut self, root: impl AsRef<Path>) -> CoreResult<()> {
        let root_path = root.as_ref().to_path_buf();
        let scene_rel = self.open_project_manifest_only(&root_path)?;
        self.load_scene_file(root_path.join(scene_rel))?;
        self.log(
            LogLevel::Info,
            "core",
            format!("Opened project at {}", root_path.display()),
        );
        Ok(())
    }

    pub fn save_project_config(&self) -> CoreResult<()> {
        let root = self.project_root.as_ref().ok_or(CoreError::NoProjectLoaded)?;
        let config = self
            .project_config
            .as_ref()
            .ok_or(CoreError::NoProjectLoaded)?;
        let pretty = ron::ser::PrettyConfig::default();
        let encoded = ron::ser::to_string_pretty(config, pretty)?;
        fs::write(root.join("project.ron"), encoded)?;
        Ok(())
    }

    pub fn load_scene_file(&mut self, path: impl AsRef<Path>) -> CoreResult<()> {
        let scene_path = path.as_ref().to_path_buf();
        let raw = fs::read_to_string(&scene_path)?;
        let scene: SceneData = ron::from_str(&raw)?;
        self.load_scene_data(&scene);
        self.active_scene_path = Some(scene_path);
        Ok(())
    }

    pub fn save_scene_file(&self, path: Option<&Path>) -> CoreResult<PathBuf> {
        let target = match path {
            Some(p) => p.to_path_buf(),
            None => self
                .active_scene_path
                .clone()
                .ok_or(CoreError::NoProjectLoaded)?,
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let scene = self.to_scene_data();
        let pretty = ron::ser::PrettyConfig::default();
        let encoded = ron::ser::to_string_pretty(&scene, pretty)?;
        fs::write(&target, encoded)?;
        Ok(target)
    }

    fn collect_subtree_data(&self, root_id: u64) -> CoreResult<Vec<EntityData>> {
        if !self.id_to_entity.contains_key(&root_id) {
            return Err(CoreError::EntityNotFound(root_id));
        }
        let mut queue = VecDeque::from([root_id]);
        let mut seen = BTreeSet::new();
        let mut collected = Vec::new();
        while let Some(curr) = queue.pop_front() {
            if !seen.insert(curr) {
                continue;
            }
            if let Some(data) = self.get_entity_data(curr) {
                collected.push(data);
            }
            for child in self.children_of(Some(curr)) {
                queue.push_back(child);
            }
        }
        Ok(collected)
    }

    pub fn save_prefab(&self, id: u64, rel_path: impl AsRef<Path>) -> CoreResult<PathBuf> {
        let mut subtree = self.collect_subtree_data(id)?;
        let path_ref = rel_path.as_ref();
        let target = if path_ref.is_absolute() {
            path_ref.to_path_buf()
        } else {
            let root = self.project_root.as_ref().ok_or(CoreError::NoProjectLoaded)?;
            root.join(path_ref)
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let pretty = ron::ser::PrettyConfig::default();
        let encoded = if subtree.len() <= 1 {
            let mut data = subtree.remove(0);
            data.id = 0;
            data.parent = None;
            ron::ser::to_string_pretty(&data, pretty)?
        } else {
            let mut id_map = HashMap::new();
            for (idx, ent) in subtree.iter().enumerate() {
                id_map.insert(ent.id, (idx + 1) as u64);
            }
            let mut root_data = subtree.remove(0);
            root_data.id = 1;
            root_data.parent = None;
            for child in &mut subtree {
                child.id = id_map[&child.id];
                child.parent = child.parent.and_then(|pid| id_map.get(&pid).copied());
            }
            let prefab = PrefabData {
                root: root_data,
                children: subtree,
            };
            ron::ser::to_string_pretty(&prefab, pretty)?
        };
        fs::write(&target, encoded)?;
        Ok(target)
    }

    pub fn spawn_prefab(
        &mut self,
        rel_path: impl AsRef<Path>,
        position: Option<[f32; 3]>,
        name_override: Option<String>,
    ) -> CoreResult<u64> {
        self.spawn_prefab_with_id(None, rel_path, position, name_override)
    }

    pub fn spawn_prefab_with_id(
        &mut self,
        id_override: Option<u64>,
        rel_path: impl AsRef<Path>,
        position: Option<[f32; 3]>,
        name_override: Option<String>,
    ) -> CoreResult<u64> {
        self.spawn_prefab_with_params(id_override, rel_path, position, name_override, None)
    }

    pub fn spawn_prefab_with_params(
        &mut self,
        id_override: Option<u64>,
        rel_path: impl AsRef<Path>,
        position: Option<[f32; 3]>,
        name_override: Option<String>,
        params: Option<BTreeMap<String, ScriptValue>>,
    ) -> CoreResult<u64> {
        let path_ref = rel_path.as_ref();
        let raw = if let Some(pack) = &self.asset_pack
            && !path_ref.is_absolute()
        {
            let rel_str = path_ref.to_string_lossy();
            pack.read_string(&rel_str)
                .ok_or_else(|| CoreError::Pack(format!("Missing prefab {rel_str} in pack")))?
        } else {
            let target = if path_ref.is_absolute() {
                path_ref.to_path_buf()
            } else {
                let root = self.project_root.as_ref().ok_or(CoreError::NoProjectLoaded)?;
                root.join(path_ref)
            };
            fs::read_to_string(&target)?
        };
        let prefab_source = if !path_ref.is_absolute() {
            Some(crate::pack::normalize_rel_path(&path_ref.to_string_lossy()))
        } else {
            None
        };
        if let Ok(mut prefab) = ron::from_str::<PrefabData>(&raw) {
            let old_root_id = prefab.root.id;
            prefab.root.id = id_override.unwrap_or(0);
            prefab.root.parent = None;
            prefab.root.prefab_source = prefab_source;
            if let Some(pos) = position {
                prefab.root.transform.position = pos;
            }
            if let Some(name) = name_override {
                prefab.root.name = name;
            }
            if let Some(ref extra_params) = params {
                if let Some(ref mut sc) = prefab.root.script {
                    for (k, v) in extra_params {
                        sc.params.insert(k.clone(), v.clone());
                    }
                }
            }
            let new_root_id = self.spawn_from_data(prefab.root);
            let mut local_to_world = HashMap::new();
            local_to_world.insert(old_root_id, new_root_id);
            for mut child in prefab.children {
                let old_id = child.id;
                child.id = 0;
                child.parent = child
                    .parent
                    .and_then(|pid| local_to_world.get(&pid).copied())
                    .or(Some(new_root_id));
                let spawned_id = self.spawn_from_data(child);
                local_to_world.insert(old_id, spawned_id);
            }
            return Ok(new_root_id);
        }

        let mut data: EntityData = ron::from_str(&raw)?;
        data.id = id_override.unwrap_or(0);
        data.parent = None;
        data.prefab_source = prefab_source;
        if let Some(pos) = position {
            data.transform.position = pos;
        }
        if let Some(name) = name_override {
            data.name = name;
        }
        if let Some(ref extra_params) = params {
            if let Some(ref mut sc) = data.script {
                for (k, v) in extra_params {
                    sc.params.insert(k.clone(), v.clone());
                }
            }
        }
        Ok(self.spawn_from_data(data))
    }

    pub fn duplicate_entity(&mut self, id: u64, offset: [f32; 3]) -> CoreResult<u64> {
        let mut subtree = self.collect_subtree_data(id)?;
        let mut old_to_new = HashMap::new();
        let mut root_data = subtree.remove(0);
        let old_root_id = root_data.id;
        root_data.id = 0;
        root_data.name = format!("{}_copy", root_data.name);
        root_data.transform.position[0] += offset[0];
        root_data.transform.position[1] += offset[1];
        root_data.transform.position[2] += offset[2];
        let new_root_id = self.spawn_from_data(root_data);
        old_to_new.insert(old_root_id, new_root_id);
        for mut child in subtree {
            let old_id = child.id;
            child.id = 0;
            child.parent = child.parent.and_then(|pid| old_to_new.get(&pid).copied());
            let new_child_id = self.spawn_from_data(child);
            old_to_new.insert(old_id, new_child_id);
        }
        Ok(new_root_id)
    }

    pub fn load_scene_data(&mut self, scene: &SceneData) {
        self.ecs.clear();
        self.id_to_entity.clear();
        self.scene_name = scene.name.clone();
        self.view_mode = scene.view_mode;
        self.ambient_color = scene.ambient_color;
        self.light_dir = scene.light_dir;
        self.light2d_ambient = scene.light2d_ambient;
        self.post_process = scene.post_process;
        self.tick = 0;
        self.elapsed = 0.0;
        self.scene_generation = self.scene_generation.wrapping_add(1);
        self.clear_runtime_events();
        self.clicked_ui_buttons.clear();
        self.hovered_ui_elements.clear();
        self.hovered_ui_ids.clear();
        self.focused_ui_id = None;
        let mut max_id = 0u64;
        for entity_data in &scene.entities {
            if entity_data.id > max_id {
                max_id = entity_data.id;
            }
            self.insert_entity_data(entity_data.clone());
        }
        self.next_id = max_id + 1;
    }

    pub fn to_scene_data(&self) -> SceneData {
        let mut entities: Vec<EntityData> = self
            .id_to_entity
            .keys()
            .filter_map(|id| self.get_entity_data(*id))
            .collect();
        entities.sort_by_key(|e| e.id);
        SceneData {
            name: self.scene_name.clone(),
            view_mode: self.view_mode,
            ambient_color: self.ambient_color,
            light_dir: self.light_dir,
            light2d_ambient: self.light2d_ambient,
            post_process: self.post_process,
            entities,
        }
    }

    pub fn spawn_from_data(&mut self, mut data: EntityData) -> u64 {
        if data.id == 0 || self.id_to_entity.contains_key(&data.id) {
            data.id = self.allocate_id();
        } else if data.id >= self.next_id {
            self.next_id = data.id + 1;
        }
        if data.parent == Some(data.id) {
            data.parent = None;
        }
        let id = data.id;
        self.insert_entity_data(data);
        id
    }

    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn insert_entity_data(&mut self, data: EntityData) {
        let meta = EntityMeta {
            id: data.id,
            name: data.name,
            tag: data.tag,
            active: data.active,
            parent: data.parent,
            persistent: data.persistent,
            prefab_source: data.prefab_source,
        };
        let entity = self.ecs.spawn((meta, data.transform));
        if let Some(sprite) = data.sprite {
            let _ = self.ecs.insert_one(entity, sprite);
        }
        if let Some(animation) = data.animation {
            let _ = self.ecs.insert_one(entity, animation);
        }
        if let Some(anim_player) = data.anim_player {
            let _ = self.ecs.insert_one(entity, anim_player);
        }
        if let Some(tilemap) = data.tilemap {
            let _ = self.ecs.insert_one(entity, tilemap);
        }
        if let Some(particles) = data.particles {
            let _ = self.ecs.insert_one(entity, particles);
        }
        if let Some(ui) = data.ui {
            let _ = self.ecs.insert_one(entity, ui);
        }
        if let Some(mesh) = data.mesh {
            let _ = self.ecs.insert_one(entity, mesh);
        }
        if let Some(velocity) = data.velocity {
            let _ = self.ecs.insert_one(entity, velocity);
        }
        if let Some(collider2d) = data.collider2d {
            let _ = self.ecs.insert_one(entity, collider2d);
        }
        if let Some(rigidbody2d) = data.rigidbody2d {
            let _ = self.ecs.insert_one(entity, rigidbody2d);
        }
        if let Some(camera) = data.camera {
            let _ = self.ecs.insert_one(entity, camera);
        }
        if let Some(light2d) = data.light2d {
            let _ = self.ecs.insert_one(entity, light2d);
        }
        if let Some(script) = data.script {
            let _ = self.ecs.insert_one(entity, script);
        }
        if !data.extra_scripts.is_empty() {
            let _ = self.ecs.insert_one(entity, ExtraScripts(data.extra_scripts));
        }
        self.id_to_entity.insert(data.id, entity);
    }

    pub fn update_entity_data(&mut self, data: EntityData) -> CoreResult<()> {
        let entity = *self
            .id_to_entity
            .get(&data.id)
            .ok_or(CoreError::EntityNotFound(data.id))?;

        let safe_parent = if let Some(pid) = data.parent {
            if self.would_create_cycle(data.id, pid) {
                self.ecs.get::<&EntityMeta>(entity).ok().and_then(|m| m.parent)
            } else {
                Some(pid)
            }
        } else {
            None
        };

        let meta = EntityMeta {
            id: data.id,
            name: data.name,
            tag: data.tag,
            active: data.active,
            parent: safe_parent,
            persistent: data.persistent,
            prefab_source: data.prefab_source,
        };
        let _ = self.ecs.insert_one(entity, meta);
        let _ = self.ecs.insert_one(entity, data.transform);

        sync_optional_component(&mut self.ecs, entity, data.sprite);

        let existing_timer = self
            .ecs
            .get::<&SpriteAnimation>(entity)
            .ok()
            .map(|a| a.timer)
            .unwrap_or(0.0);
        let anim = data.animation.map(|mut a| {
            if a.timer == 0.0 {
                a.timer = existing_timer;
            }
            a
        });
        sync_optional_component(&mut self.ecs, entity, anim);

        let existing_player = self
            .ecs
            .get::<&AnimationPlayer>(entity)
            .ok()
            .map(|p| (p.current_clip.clone(), p.time));
        let anim_player = data.anim_player.map(|mut p| {
            if let Some((prev_clip, prev_time)) = existing_player
                && p.current_clip == prev_clip
                && p.time == 0.0
            {
                p.time = prev_time;
            }
            p
        });
        sync_optional_component(&mut self.ecs, entity, anim_player);

        sync_optional_component(&mut self.ecs, entity, data.tilemap);

        let existing_particles = self
            .ecs
            .get::<&ParticleEmitter2D>(entity)
            .ok()
            .map(|p| (p.spawn_accum, p.burst_queue, p.particles.clone()));
        let particles = data.particles.map(|mut p| {
            if let Some((accum, burst, live)) = existing_particles {
                if p.particles.is_empty() {
                    p.spawn_accum = accum;
                    p.burst_queue = p.burst_queue.max(burst);
                    p.particles = live;
                }
            }
            p
        });
        sync_optional_component(&mut self.ecs, entity, particles);

        sync_optional_component(&mut self.ecs, entity, data.ui);
        sync_optional_component(&mut self.ecs, entity, data.mesh);
        sync_optional_component(&mut self.ecs, entity, data.velocity);
        sync_optional_component(&mut self.ecs, entity, data.collider2d);

        let existing_grounded = self
            .ecs
            .get::<&RigidBody2D>(entity)
            .ok()
            .map(|r| r.is_grounded)
            .unwrap_or(false);
        let rb = data.rigidbody2d.map(|mut r| {
            r.is_grounded = existing_grounded;
            r
        });
        sync_optional_component(&mut self.ecs, entity, rb);

        sync_optional_component(&mut self.ecs, entity, data.camera);
        sync_optional_component(&mut self.ecs, entity, data.light2d);
        sync_optional_component(&mut self.ecs, entity, data.script);
        let extra = if data.extra_scripts.is_empty() {
            None
        } else {
            Some(ExtraScripts(data.extra_scripts))
        };
        sync_optional_component(&mut self.ecs, entity, extra);

        Ok(())
    }

    pub fn would_create_cycle(&self, child_id: u64, parent_id: u64) -> bool {
        if child_id == parent_id {
            return true;
        }
        let mut cursor = Some(parent_id);
        let mut steps = 0usize;
        while let Some(curr) = cursor {
            if curr == child_id {
                return true;
            }
            steps += 1;
            if steps > 32 {
                return true;
            }
            cursor = self
                .id_to_entity
                .get(&curr)
                .and_then(|e| self.ecs.get::<&EntityMeta>(*e).ok())
                .and_then(|m| m.parent);
        }
        false
    }

    pub fn set_parent(&mut self, child_id: u64, parent_id: Option<u64>) -> CoreResult<()> {
        let entity = *self
            .id_to_entity
            .get(&child_id)
            .ok_or(CoreError::EntityNotFound(child_id))?;
        if let Some(pid) = parent_id {
            if !self.id_to_entity.contains_key(&pid) {
                return Err(CoreError::EntityNotFound(pid));
            }
            if self.would_create_cycle(child_id, pid) {
                return Err(CoreError::InvalidHierarchy(format!(
                    "Parenting {child_id} under {pid} creates a cycle"
                )));
            }
        }
        if let Ok(mut meta) = self.ecs.get::<&mut EntityMeta>(entity) {
            meta.parent = parent_id;
        }
        Ok(())
    }

    pub fn children_of(&self, parent_id: Option<u64>) -> Vec<u64> {
        let mut out = Vec::new();
        for meta in self.ecs.query::<&EntityMeta>().iter() {
            let matches = match parent_id {
                Some(pid) => meta.parent == Some(pid),
                None => match meta.parent {
                    None => true,
                    Some(pid) => !self.id_to_entity.contains_key(&pid),
                },
            };
            if matches {
                out.push(meta.id);
            }
        }
        out.sort_unstable();
        out
    }

    pub fn is_entity_active_in_hierarchy(&self, id: u64) -> bool {
        let mut curr = Some(id);
        let mut steps = 0usize;
        while let Some(cid) = curr {
            let Some(&ent) = self.id_to_entity.get(&cid) else {
                break;
            };
            let Ok(meta) = self.ecs.get::<&EntityMeta>(ent) else {
                return false;
            };
            if !meta.active {
                return false;
            }
            curr = meta.parent;
            steps += 1;
            if steps >= 32 {
                break;
            }
        }
        true
    }

    pub fn world_matrix(&self, id: u64) -> Mat4 {
        let mut chain = Vec::with_capacity(8);
        let mut curr = Some(id);
        let mut seen = BTreeSet::new();
        while let Some(cid) = curr {
            if !seen.insert(cid) || chain.len() >= 32 {
                break;
            }
            let Some(&ent) = self.id_to_entity.get(&cid) else {
                break;
            };
            let Ok(tr) = self.ecs.get::<&Transform>(ent) else {
                break;
            };
            chain.push(tr.matrix());
            curr = self
                .ecs
                .get::<&EntityMeta>(ent)
                .ok()
                .and_then(|m| m.parent);
        }
        let mut mat = Mat4::IDENTITY;
        for m in chain.into_iter().rev() {
            mat *= m;
        }
        mat
    }

    pub fn world_transform(&self, id: u64) -> Transform {
        if let Some(&ent) = self.id_to_entity.get(&id) {
            let has_parent = self
                .ecs
                .get::<&EntityMeta>(ent)
                .ok()
                .and_then(|m| m.parent)
                .is_some_and(|pid| self.id_to_entity.contains_key(&pid));
            if !has_parent {
                if let Ok(tr) = self.ecs.get::<&Transform>(ent) {
                    return *tr;
                }
            }
        }
        Transform::from_matrix(self.world_matrix(id))
    }

    pub fn despawn(&mut self, id: u64) -> CoreResult<()> {
        if !self.id_to_entity.contains_key(&id) {
            return Err(CoreError::EntityNotFound(id));
        }
        let mut queue = VecDeque::from([id]);
        let mut to_remove = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some(curr) = queue.pop_front() {
            if !seen.insert(curr) {
                continue;
            }
            to_remove.push(curr);
            for child in self.children_of(Some(curr)) {
                queue.push_back(child);
            }
        }
        for rem_id in to_remove {
            if let Some(entity) = self.id_to_entity.remove(&rem_id) {
                let _ = self.ecs.despawn(entity);
            }
        }
        self.timers.retain(|t| !seen.contains(&t.owner_id));
        self.tweens.retain(|tw| !seen.contains(&tw.entity_id));
        self.prev_collisions
            .retain(|&(a, b)| !seen.contains(&a) && !seen.contains(&b));
        self.prev_triggers
            .retain(|&(a, b)| !seen.contains(&a) && !seen.contains(&b));
        if self.focused_ui_id.is_some_and(|fid| seen.contains(&fid)) {
            self.focused_ui_id = None;
        }
        Ok(())
    }

    pub fn find_id_by_name(&self, name: &str) -> Option<u64> {
        for meta in self.ecs.query::<&EntityMeta>().iter() {
            if meta.name == name {
                return Some(meta.id);
            }
        }
        None
    }

    pub fn set_entity_position_2d(&mut self, id: u64, pos: [f32; 2]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(entity) {
            tr.position[0] = pos[0];
            tr.position[1] = pos[1];
            return true;
        }
        false
    }

    pub fn set_entity_velocity_2d(&mut self, id: u64, vel: [f32; 2]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut v) = self.ecs.get::<&mut Velocity>(entity) {
            v.linear[0] = vel[0];
            v.linear[1] = vel[1];
            return true;
        }
        let v = Velocity {
            linear: [vel[0], vel[1], 0.0],
            angular_deg: [0.0; 3],
        };
        self.ecs.insert_one(entity, v).is_ok()
    }

    pub fn set_entity_active(&mut self, id: u64, active: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut meta) = self.ecs.get::<&mut EntityMeta>(entity) {
            meta.active = active;
            return true;
        }
        false
    }

    pub fn set_entity_color(&mut self, id: u64, color: [f32; 4]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        let mut changed = false;
        if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(entity) {
            sp.color = color;
            changed = true;
        }
        if let Ok(mut m) = self.ecs.get::<&mut Mesh3D>(entity) {
            m.color = color;
            changed = true;
        }
        changed
    }

    pub fn set_entity_scale(&mut self, id: u64, scale: [f32; 3]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(entity) {
            tr.scale = scale;
            return true;
        }
        false
    }

    pub fn set_entity_rotation_z(&mut self, id: u64, rot_z: f32) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(entity) {
            tr.rotation_deg[2] = rot_z;
            return true;
        }
        false
    }

    pub fn set_entity_frame(&mut self, id: u64, frame: u32) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(entity) {
            sp.frame = frame;
            return true;
        }
        false
    }

    pub fn set_entity_flip_x(&mut self, id: u64, flip_x: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(entity) {
            sp.flip_x = flip_x;
            return true;
        }
        false
    }

    pub fn set_entity_param(&mut self, id: u64, key: String, val: ScriptValue) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut sc) = self.ecs.get::<&mut Script>(entity) {
            sc.params.insert(key, val);
            return true;
        }
        false
    }

    pub fn set_entity_persistent(&mut self, id: u64, persistent: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut meta) = self.ecs.get::<&mut EntityMeta>(entity) {
            meta.persistent = persistent;
            return true;
        }
        false
    }

    pub fn set_entity_shader_params(&mut self, id: u64, params: [f32; 4]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut sp) = self.ecs.get::<&mut Sprite2D>(entity) {
            sp.shader_params = params;
            return true;
        }
        false
    }

    pub fn set_entity_light(
        &mut self,
        id: u64,
        color: [f32; 3],
        intensity: f32,
        radius: f32,
    ) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut light) = self.ecs.get::<&mut PointLight2D>(entity) {
            light.color = color;
            light.intensity = intensity.max(0.0);
            light.radius = radius.max(1.0);
            return true;
        }
        false
    }

    pub fn set_entity_light_enabled(&mut self, id: u64, enabled: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut light) = self.ecs.get::<&mut PointLight2D>(entity) {
            light.enabled = enabled;
            return true;
        }
        false
    }

    pub fn set_entity_collider_layer(&mut self, id: u64, layer: u32, mask: u32) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut col) = self.ecs.get::<&mut Collider2D>(entity) {
            col.layer = layer;
            col.mask = mask;
            return true;
        }
        false
    }

    pub fn set_entity_collider_trigger(&mut self, id: u64, is_trigger: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut col) = self.ecs.get::<&mut Collider2D>(entity) {
            col.is_trigger = is_trigger;
            return true;
        }
        false
    }

    pub fn sync_prefab_instances(&mut self, rel_path: &str) -> CoreResult<usize> {
        let norm = crate::pack::normalize_rel_path(rel_path);
        let raw = self.read_project_string(&norm)?;
        let (tpl_root, tpl_children) = if let Ok(prefab) = ron::from_str::<PrefabData>(&raw) {
            (prefab.root, prefab.children)
        } else {
            (ron::from_str::<EntityData>(&raw)?, Vec::new())
        };

        let mut target_ids: Vec<u64> = Vec::new();
        for meta in self.ecs.query::<&EntityMeta>().iter() {
            if meta.prefab_source.as_deref() == Some(norm.as_str()) {
                target_ids.push(meta.id);
            }
        }
        let mut count = 0usize;
        for root_id in target_ids {
            let Some(curr_root) = self.get_entity_data(root_id) else {
                continue;
            };
            let next_root = merge_prefab_entity(&tpl_root, &curr_root, Some(norm.clone()), true);
            if self.update_entity_data(next_root).is_err() {
                continue;
            }

            if !tpl_children.is_empty() {
                let mut existing_descendants: Vec<EntityData> = self
                    .collect_subtree_data(root_id)
                    .unwrap_or_default()
                    .into_iter()
                    .skip(1)
                    .collect();
                let mut claimed: BTreeSet<u64> = BTreeSet::new();
                let mut local_to_world: HashMap<u64, u64> = HashMap::new();
                local_to_world.insert(tpl_root.id, root_id);

                for tpl_child in &tpl_children {
                    let mapped_parent = tpl_child
                        .parent
                        .and_then(|pid| local_to_world.get(&pid).copied())
                        .or(Some(root_id));
                    let match_pos = existing_descendants
                        .iter()
                        .position(|c| !claimed.contains(&c.id) && c.name == tpl_child.name);
                    if let Some(pos) = match_pos {
                        let curr_child = existing_descendants.swap_remove(pos);
                        claimed.insert(curr_child.id);
                        let mut next_child =
                            merge_prefab_entity(tpl_child, &curr_child, curr_child.prefab_source.clone(), false);
                        next_child.parent = mapped_parent;
                        let cid = next_child.id;
                        if self.update_entity_data(next_child).is_ok() {
                            local_to_world.insert(tpl_child.id, cid);
                        }
                    } else {
                        let mut new_child = tpl_child.clone();
                        let old_cid = new_child.id;
                        new_child.id = 0;
                        new_child.parent = mapped_parent;
                        let spawned_cid = self.spawn_from_data(new_child);
                        local_to_world.insert(old_cid, spawned_cid);
                    }
                }
            }
            count += 1;
        }
        Ok(count)
    }

    pub fn set_tile_by_id(
        &mut self,
        id: u64,
        col: i32,
        row: i32,
        tile: Option<u32>,
    ) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut tm) = self.ecs.get::<&mut TileMap2D>(entity) {
            match tile {
                Some(tile_id) => {
                    tm.tiles.insert((col, row), tile_id);
                }
                None => {
                    tm.tiles.remove(&(col, row));
                }
            }
            return true;
        }
        let mut tm = TileMap2D::default();
        if let Some(tile_id) = tile {
            tm.tiles.insert((col, row), tile_id);
        }
        self.ecs.insert_one(entity, tm).is_ok()
    }

    pub fn set_tile_by_name(
        &mut self,
        name: &str,
        col: i32,
        row: i32,
        tile: Option<u32>,
    ) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_tile_by_id(target_id, col, row, tile)
    }

    pub fn set_ui_text_by_id(&mut self, id: u64, text_val: String) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            match &mut ui.kind {
                UiKind::Label { text, .. }
                | UiKind::Button { text, .. }
                | UiKind::TextInput { text, .. } => {
                    *text = text_val;
                    return true;
                }
                UiKind::Toggle { label, .. } => {
                    *label = text_val;
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub fn set_ui_text_by_name(&mut self, name: &str, text_val: String) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_text_by_id(target_id, text_val)
    }

    pub fn get_ui_value_by_id(&self, id: u64) -> Option<ScriptValue> {
        let &entity = self.id_to_entity.get(&id)?;
        let ui = self.ecs.get::<&UiElement>(entity).ok()?;
        match &ui.kind {
            UiKind::Slider { value, .. } => Some(ScriptValue::Float(*value as f64)),
            UiKind::Toggle { checked, .. } => Some(ScriptValue::Bool(*checked)),
            UiKind::TextInput { text, .. }
            | UiKind::Label { text, .. }
            | UiKind::Button { text, .. } => Some(ScriptValue::String(text.clone())),
            UiKind::ProgressBar { value, .. } => Some(ScriptValue::Float(*value as f64)),
            UiKind::ScrollContainer { scroll_y, .. } => Some(ScriptValue::Float(*scroll_y as f64)),
            _ => None,
        }
    }

    pub fn get_ui_value(&self, name: &str) -> Option<ScriptValue> {
        let target_id = self.find_id_by_name(name)?;
        self.get_ui_value_by_id(target_id)
    }

    pub fn set_ui_value_by_id(&mut self, id: u64, val: ScriptValue) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) else {
            return false;
        };
        let ui_h = ui.size[1];
        match &mut ui.kind {
            UiKind::Slider {
                value, min, max, ..
            } => {
                if let Some(f) = val.as_f64() {
                    let lo = (*min).min(*max);
                    let hi = (*min).max(*max);
                    *value = (f as f32).clamp(lo, hi);
                    return true;
                }
            }
            UiKind::Toggle { checked, .. } => {
                if let ScriptValue::Bool(b) = val {
                    *checked = b;
                    return true;
                }
            }
            UiKind::TextInput { text, max_len, .. } => {
                if let ScriptValue::String(s) = val {
                    *text = s.chars().take(*max_len as usize).collect();
                    return true;
                }
            }
            UiKind::ScrollContainer {
                scroll_y,
                content_height,
                ..
            } => {
                if let Some(f) = val.as_f64() {
                    let max_scroll = (*content_height - ui_h).max(0.0);
                    *scroll_y = (f as f32).clamp(0.0, max_scroll);
                    return true;
                }
            }
            UiKind::ProgressBar { value, .. } => {
                if let Some(f) = val.as_f64() {
                    *value = (f as f32).max(0.0);
                    return true;
                }
            }
            UiKind::Label { text, .. } | UiKind::Button { text, .. } => {
                if let ScriptValue::String(s) = val {
                    *text = s;
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    pub fn set_ui_value(&mut self, name: &str, val: ScriptValue) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_value_by_id(target_id, val)
    }

    pub fn focused_ui_name(&self) -> Option<String> {
        let fid = self.focused_ui_id?;
        let &entity = self.id_to_entity.get(&fid)?;
        self.ecs
            .get::<&EntityMeta>(entity)
            .ok()
            .map(|m| m.name.clone())
    }

    pub fn set_focused_ui_by_id(&mut self, id: Option<u64>) -> bool {
        match id {
            None | Some(0) => {
                self.focused_ui_id = None;
                true
            }
            Some(target_id) => {
                if self.id_to_entity.contains_key(&target_id) {
                    self.focused_ui_id = Some(target_id);
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn set_focused_ui_by_name(&mut self, name: Option<&str>) -> bool {
        match name {
            None | Some("") => {
                self.focused_ui_id = None;
                true
            }
            Some(target) => {
                if let Some(id) = self.find_id_by_name(target) {
                    self.focused_ui_id = Some(id);
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn set_ui_progress_by_id(&mut self, id: u64, value_v: f32, max_v: f32) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            if let UiKind::ProgressBar { value, max, .. } = &mut ui.kind {
                *value = value_v;
                if max_v > 0.0 {
                    *max = max_v;
                }
                return true;
            }
        }
        false
    }

    pub fn set_ui_progress_by_name(&mut self, name: &str, value_v: f32, max_v: f32) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_progress_by_id(target_id, value_v, max_v)
    }

    pub fn set_ui_visible_by_id(&mut self, id: u64, visible: bool) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            ui.visible = visible;
            return true;
        }
        false
    }

    pub fn set_ui_visible_by_name(&mut self, name: &str, visible: bool) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_visible_by_id(target_id, visible)
    }

    pub fn set_ui_visible_chars_by_id(&mut self, id: u64, count: Option<u32>) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            if let UiKind::Label { visible_chars, .. } = &mut ui.kind {
                *visible_chars = count;
                return true;
            }
        }
        false
    }

    pub fn set_ui_visible_chars_by_name(&mut self, name: &str, count: Option<u32>) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_visible_chars_by_id(target_id, count)
    }

    pub fn set_ui_alpha_by_id(&mut self, id: u64, alpha: f32) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            ui.set_alpha(alpha);
            return true;
        }
        false
    }

    pub fn set_ui_alpha_by_name(&mut self, name: &str, alpha: f32) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_alpha_by_id(target_id, alpha)
    }

    pub fn set_ui_color_by_id(&mut self, id: u64, color: [f32; 4]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            ui.set_color(color);
            return true;
        }
        false
    }

    pub fn set_ui_color_by_name(&mut self, name: &str, color: [f32; 4]) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_color_by_id(target_id, color)
    }

    pub fn set_ui_offset_by_id(&mut self, id: u64, offset: [f32; 2]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            ui.offset = offset;
            return true;
        }
        false
    }

    pub fn set_ui_offset_by_name(&mut self, name: &str, offset: [f32; 2]) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_offset_by_id(target_id, offset)
    }

    pub fn set_ui_size_by_id(&mut self, id: u64, size: [f32; 2]) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(entity) {
            ui.size = [size[0].max(1.0), size[1].max(1.0)];
            return true;
        }
        false
    }

    pub fn set_ui_size_by_name(&mut self, name: &str, size: [f32; 2]) -> bool {
        let Some(target_id) = self.find_id_by_name(name) else {
            return false;
        };
        self.set_ui_size_by_id(target_id, size)
    }

    pub fn is_entity_grounded(&self, id: u64) -> bool {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return false;
        };
        self.ecs
            .get::<&RigidBody2D>(entity)
            .map(|r| r.is_grounded)
            .unwrap_or(false)
    }

    pub fn get_entity_data(&self, id: u64) -> Option<EntityData> {
        let entity = *self.id_to_entity.get(&id)?;
        let meta = (*self.ecs.get::<&EntityMeta>(entity).ok()?).clone();
        let transform = *self.ecs.get::<&Transform>(entity).ok()?;
        let sprite = self.ecs.get::<&Sprite2D>(entity).ok().map(|v| (*v).clone());
        let animation = self.ecs.get::<&SpriteAnimation>(entity).ok().map(|v| (*v).clone());
        let anim_player = self.ecs.get::<&AnimationPlayer>(entity).ok().map(|v| (*v).clone());
        let tilemap = self.ecs.get::<&TileMap2D>(entity).ok().map(|v| (*v).clone());
        let particles = self
            .ecs
            .get::<&ParticleEmitter2D>(entity)
            .ok()
            .map(|v| (*v).clone());
        let ui = self.ecs.get::<&UiElement>(entity).ok().map(|v| (*v).clone());
        let mesh = self.ecs.get::<&Mesh3D>(entity).ok().map(|v| (*v).clone());
        let velocity = self.ecs.get::<&Velocity>(entity).ok().map(|v| *v);
        let collider2d = self.ecs.get::<&Collider2D>(entity).ok().map(|v| *v);
        let rigidbody2d = self.ecs.get::<&RigidBody2D>(entity).ok().map(|v| *v);
        let camera = self.ecs.get::<&Camera>(entity).ok().map(|v| (*v).clone());
        let light2d = self.ecs.get::<&PointLight2D>(entity).ok().map(|v| (*v).clone());
        let script = self.ecs.get::<&Script>(entity).ok().map(|v| (*v).clone());
        let extra_scripts = self
            .ecs
            .get::<&ExtraScripts>(entity)
            .ok()
            .map(|v| v.0.clone())
            .unwrap_or_default();
        Some(EntityData {
            id: meta.id,
            name: meta.name,
            tag: meta.tag,
            active: meta.active,
            parent: meta.parent,
            persistent: meta.persistent,
            prefab_source: meta.prefab_source,
            transform,
            sprite,
            animation,
            anim_player,
            tilemap,
            particles,
            ui,
            mesh,
            velocity,
            collider2d,
            rigidbody2d,
            camera,
            light2d,
            script,
            extra_scripts,
        })
    }

    pub fn list_entities(&self) -> Vec<EntityData> {
        self.to_scene_data().entities
    }

    pub fn active_camera(&self) -> Option<(Transform, Camera)> {
        for (meta, cam) in self.ecs.query::<(&EntityMeta, &Camera)>().iter() {
            if cam.active && self.is_entity_active_in_hierarchy(meta.id) {
                return Some((self.world_transform(meta.id), cam.clone()));
            }
        }
        None
    }
}

fn merge_prefab_entity(
    template: &EntityData,
    curr: &EntityData,
    prefab_source: Option<String>,
    keep_world_pos: bool,
) -> EntityData {
    let merge_sc = |tpl_sc: &Script, curr_sc: Option<&Script>| -> Script {
        let mut out = tpl_sc.clone();
        if let Some(c) = curr_sc
            && c.path == out.path
        {
            for (k, v) in &c.params {
                out.params.insert(k.clone(), v.clone());
            }
        }
        out
    };
    let merged_script = template
        .script
        .as_ref()
        .map(|tpl_sc| merge_sc(tpl_sc, curr.script.as_ref()));
    let merged_extra: Vec<Script> = template
        .extra_scripts
        .iter()
        .enumerate()
        .map(|(i, tpl_sc)| merge_sc(tpl_sc, curr.extra_scripts.get(i)))
        .collect();
    let mut next = template.clone();
    next.id = curr.id;
    next.name = curr.name.clone();
    next.parent = curr.parent;
    next.persistent = curr.persistent;
    next.prefab_source = prefab_source;
    if keep_world_pos {
        next.transform.position = curr.transform.position;
    }
    next.script = merged_script;
    next.extra_scripts = merged_extra;
    next
}

fn sync_optional_component<T: hecs::Component>(
    ecs: &mut hecs::World,
    entity: hecs::Entity,
    value: Option<T>,
) {
    match value {
        Some(component) => {
            let _ = ecs.insert_one(entity, component);
        }
        None => {
            let _ = ecs.remove_one::<T>(entity);
        }
    }
}

fn layout_ui_children(
    parent_id: u64,
    parent_rect: [f32; 4],
    scale: f32,
    ui_nodes: &HashMap<u64, (Option<u64>, UiElement)>,
    children_map: &HashMap<Option<u64>, Vec<(i32, u64)>>,
    out: &mut HashMap<u64, ([f32; 4], f32)>,
    depth: usize,
) {
    use crate::components::UiKind;
    if depth >= 16 {
        return;
    }
    let Some(children) = children_map.get(&Some(parent_id)) else {
        return;
    };
    let Some((_, parent_ui)) = ui_nodes.get(&parent_id) else {
        return;
    };

    match &parent_ui.kind {
        UiKind::HBox {
            spacing, padding, ..
        } => {
            let mut cursor_x = parent_rect[0] + padding[0] * scale;
            let start_y = parent_rect[1] + padding[1] * scale;
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let cw = (cui.size[0] * scale).max(1.0);
                    let ch = (cui.size[1] * scale).max(1.0);
                    let rect = [
                        cursor_x + cui.offset[0] * scale,
                        start_y + cui.offset[1] * scale,
                        cw,
                        ch,
                    ];
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                    cursor_x += cw + spacing * scale;
                }
            }
        }
        UiKind::VBox {
            spacing, padding, ..
        } => {
            let start_x = parent_rect[0] + padding[0] * scale;
            let mut cursor_y = parent_rect[1] + padding[1] * scale;
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let cw = (cui.size[0] * scale).max(1.0);
                    let ch = (cui.size[1] * scale).max(1.0);
                    let rect = [
                        start_x + cui.offset[0] * scale,
                        cursor_y + cui.offset[1] * scale,
                        cw,
                        ch,
                    ];
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                    cursor_y += ch + spacing * scale;
                }
            }
        }
        UiKind::ScrollContainer {
            scroll_y,
            spacing,
            padding,
            ..
        } => {
            let start_x = parent_rect[0] + padding[0] * scale;
            let mut cursor_y = parent_rect[1] + padding[1] * scale - scroll_y * scale;
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let cw = (cui.size[0] * scale).max(1.0);
                    let ch = (cui.size[1] * scale).max(1.0);
                    let rect = [
                        start_x + cui.offset[0] * scale,
                        cursor_y + cui.offset[1] * scale,
                        cw,
                        ch,
                    ];
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                    cursor_y += ch + spacing * scale;
                }
            }
        }
        UiKind::GridContainer {
            columns,
            spacing,
            padding,
            ..
        } => {
            let cols = (*columns).max(1) as usize;
            let origin_x = parent_rect[0] + padding[0] * scale;
            let origin_y = parent_rect[1] + padding[1] * scale;
            let mut cell_w = 0.0f32;
            let mut cell_h = 0.0f32;
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    cell_w = cell_w.max((cui.size[0] * scale).max(1.0));
                    cell_h = cell_h.max((cui.size[1] * scale).max(1.0));
                }
            }
            for (idx, &(_, cid)) in children.iter().enumerate() {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let col = (idx % cols) as f32;
                    let row = (idx / cols) as f32;
                    let cw = (cui.size[0] * scale).max(1.0);
                    let ch = (cui.size[1] * scale).max(1.0);
                    let rx = origin_x + col * (cell_w + spacing[0] * scale) + cui.offset[0] * scale;
                    let ry = origin_y + row * (cell_h + spacing[1] * scale) + cui.offset[1] * scale;
                    let rect = [rx, ry, cw, ch];
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                }
            }
        }
        UiKind::Margin { padding, .. } => {
            let pl = padding[0] * scale;
            let pt = padding[1] * scale;
            let pr = padding[2] * scale;
            let pb = padding[3] * scale;
            let inner = [
                parent_rect[0] + pl,
                parent_rect[1] + pt,
                (parent_rect[2] - pl - pr).max(1.0),
                (parent_rect[3] - pt - pb).max(1.0),
            ];
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let rect = if cui.size[0] <= 0.0 && cui.size[1] <= 0.0 {
                        inner
                    } else {
                        cui.resolve_rect_in_bounds(inner, scale)
                    };
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                }
            }
        }
        _ => {
            for &(_, cid) in children {
                if let Some((_, cui)) = ui_nodes.get(&cid) {
                    let rect = cui.resolve_rect_in_bounds(parent_rect, scale);
                    out.insert(cid, (rect, scale));
                    layout_ui_children(cid, rect, scale, ui_nodes, children_map, out, depth + 1);
                }
            }
        }
    }
}
