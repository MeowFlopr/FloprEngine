use crate::anti_slop::ArtDirectionSpec;
use crate::character_quality::{load_asset, visible_targets};
use flopr_core::{
    Animator3D, CameraMode, EngineWorld, EntityMeta, GltfSceneAsset, Mesh3D, MeshKind, UiElement,
};
use serde_json::{Value, json};

type Points = Vec<[f32; 3]>;

fn distance(a: &Points, b: &Points) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
        })
        .fold(0., f32::max)
}

#[derive(Default)]
struct Trace {
    entity: String,
    property: String,
    pose: Option<(String, GltfSceneAsset, Vec<usize>)>,
    clip: String,
    switches: u32,
    start: Points,
    previous: Points,
    values: Vec<f32>,
    max_step: f32,
    changes: u32,
    missing: u32,
    automatic: bool,
    segmented: bool,
}

impl Trace {
    fn points(&mut self, w: &EngineWorld) -> Option<Points> {
        let scalar = |x| Some(vec![[x, 0., 0.]]);
        match self.property.as_str() {
            "scene_fade" => return scalar(fade(w)),
            "camera" | "camera_target" | "camera_lens" => {
                let (t, c) = w.active_camera()?;
                if self.property == "camera" {
                    let mut p = t.position;
                    if matches!(c.mode, CameraMode::Ortho2D { .. }) {
                        p[0] += w.camera_shake_offset[0];
                        p[1] += w.camera_shake_offset[1];
                        p[2] = 0.;
                    }
                    return Some(vec![p]);
                }
                return match c.mode {
                    CameraMode::Perspective3D { target, .. }
                    | CameraMode::Ortho3D { target, .. }
                        if self.property == "camera_target" =>
                    {
                        let dir = flopr_core::transform_forward(&t);
                        Some(vec![if c.use_transform_rotation {
                            std::array::from_fn(|i| t.position[i] + dir[i])
                        } else {
                            target
                        }])
                    }
                    CameraMode::Perspective3D { fov_deg, .. } => scalar(fov_deg),
                    CameraMode::Ortho3D { ortho_height, .. } => scalar(ortho_height),
                    CameraMode::Ortho2D { zoom } if self.property == "camera_lens" => scalar(zoom),
                    _ => None,
                };
            }
            _ => {}
        }
        let id = w.find_id_by_name(&self.entity)?;
        let ent = *w.id_to_entity.get(&id)?;
        if self.property == "pose" {
            if !w.is_entity_active_in_hierarchy(id) {
                return None;
            }
            let mesh = w.ecs.get::<&Mesh3D>(ent).ok()?;
            let path = mesh.asset_path.as_ref()?;
            if mesh.kind != MeshKind::Asset {
                return None;
            }
            let animator = w.ecs.get::<&Animator3D>(ent).ok()?;
            if self.pose.is_none() {
                let asset = load_asset(w, path).ok()?;
                let mut nodes: Vec<_> = visible_targets(&asset).into_iter().collect();
                nodes.sort_unstable();
                self.pose = Some((path.clone(), asset, nodes));
            }
            let (cached, asset, nodes) = self.pose.as_ref()?;
            if cached != path || nodes.is_empty() {
                return None;
            }
            let current = if animator.current_clip.is_empty() {
                &asset.animations.first()?.name
            } else {
                &animator.current_clip
            };
            if !asset.animations.iter().any(|a| &a.name == current) {
                return None;
            }
            if !self.clip.is_empty() && self.clip != *current {
                self.switches += 1
            }
            self.clip.clone_from(current);
            let matrices = asset.evaluate_nodes(Some(&animator));
            let mut points = Vec::with_capacity(nodes.len() * 4);
            for &i in nodes {
                for column in matrices.get(i)?.to_cols_array_2d() {
                    points.push([column[0], column[1], column[2]]);
                }
            }
            return Some(points);
        }
        let ui = w.ecs.get::<&UiElement>(ent).ok()?;
        let m = w.ui_motion(id);
        scalar(match self.property.as_str() {
            "opacity" => {
                ui.alpha()
                    * m.map_or_else(
                        || if w.ui_is_visible(id) { 1. } else { 0. },
                        |v| v.opacity(),
                    )
            }
            "highlight" => m.map_or(0., |v| v.highlight()),
            "press" => m.map_or(0., |v| v.press()),
            _ => return None,
        })
    }

    fn sample(&mut self, w: &EngineWorld, reset: bool) {
        if self.missing > 0 {
            return;
        }
        if reset && self.property != "scene_fade" {
            self.previous.clear();
            self.pose = None;
            self.clip.clear();
            self.segmented = true;
        }
        let Some(p) = self.points(w) else {
            self.missing += 1;
            return;
        };
        if !p.iter().flatten().all(|n| n.is_finite()) {
            self.missing += 1;
            return;
        }
        if self.previous.is_empty() {
            self.start = p.clone()
        } else {
            let step = distance(&self.previous, &p);
            if step > 1e-5 {
                self.changes += 1
            }
            self.max_step = self.max_step.max(step);
        }
        self.values.push(match self.property.as_str() {
            "pose" | "camera" | "camera_target" => distance(&self.start, &p),
            _ => p[0][0],
        });
        self.previous = p;
    }

    fn bounds(&self) -> (f32, f32) {
        self.values
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            })
    }
    fn check(&self, a: &Value) -> Result<(), String> {
        let label = format!("motion({}/{})", self.entity, self.property);
        let (lo, hi) = self.bounds();
        if self.missing > 0 || self.values.is_empty() {
            return Err(format!(
                "{label}: missing samples, check active camera, widget, deployed mesh and clip"
            ));
        }
        if self.changes < 2
            || hi - lo
                < (if matches!(self.property.as_str(), "opacity" | "press" | "highlight") {
                    0.01
                } else {
                    1e-4
                })
            || self.max_step >= (hi - lo) - 1e-5
        {
            return Err(format!(
                "{label}: no gradual motion across {} samples",
                self.values.len()
            ));
        }
        if let Some(max) = a["max_step"].as_f64()
            && self.max_step > max as f32 + 1e-5
        {
            return Err(format!("{label}: jump {:.3} exceeds {max}", self.max_step));
        }
        if let Some(clip) = a["end_clip"].as_str()
            && (self.clip != clip || self.switches == 0)
        {
            return Err(format!(
                "{label}: expected a switch to {clip}, got {}",
                self.clip
            ));
        }
        for (field, idx) in [
            ("start", 0),
            ("middle", self.values.len() / 2),
            ("end", self.values.len() - 1),
        ] {
            if let Some(v) = a[field].as_f64()
                && (self.values[idx] - v as f32).abs() > 0.01
            {
                return Err(format!(
                    "{label}: expected {field} {v}, got {}",
                    self.values[idx]
                ));
            }
        }
        Ok(())
    }
}

fn fade(w: &EngineWorld) -> f32 {
    w.scene_transition_overlay().map_or(0., |(_, a)| a)
}

#[derive(Default)]
pub(super) struct MotionSamples {
    traces: Vec<Trace>,
    loads: u64,
    skips: u64,
    cinematic_skips: u64,
    scene_changes: u64,
    player_skips: u64,
    cutscene_skips: u64,
    cuts: u64,
    previous_fade: f32,
    fade_jump: f32,
    completed_fades: usize,
    masked_load: bool,
    reason: Option<String>,
    initialized: bool,
}

fn key(a: &Value) -> (&str, &str) {
    (
        a["entity"].as_str().unwrap_or(""),
        a["property"].as_str().unwrap_or("opacity"),
    )
}

impl MotionSamples {
    fn add(&mut self, entity: &str, property: &str, automatic: bool) {
        if !self
            .traces
            .iter()
            .any(|t| t.entity == entity && t.property == property)
        {
            self.traces.push(Trace {
                entity: entity.into(),
                property: property.into(),
                automatic,
                ..Default::default()
            })
        }
    }

    pub fn from_phase(phase: &Value, w: &EngineWorld, budget: &Budget) -> Self {
        let spec = budget.spec.as_ref();
        let mut m = Self {
            masked_load: budget.masked_load,
            reason: phase["intentional_cut"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
            ..Default::default()
        };
        for a in phase["assertions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["type"] == "motion")
        {
            let (e, p) = key(a);
            m.add(e, p, false)
        }
        if let Some(s) = spec {
            let b = &s.motion_budget;
            if b.require_camera_motion {
                m.add("", "camera", true)
            }
            if b.require_scene_transitions {
                m.add("", "scene_fade", true)
            }
            if b.require_character_animations {
                for (e, _, mesh) in w.ecs.query::<(&EntityMeta, &Animator3D, &Mesh3D)>().iter() {
                    if mesh.kind == MeshKind::Asset && w.is_entity_active_in_hierarchy(e.id) {
                        m.add(&e.name, "pose", true)
                    }
                }
            }
            if b.require_ui_transitions {
                for (e, ui) in w.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
                    if ui.transition_ms > 0 || matches!(ui.kind, flopr_core::UiKind::Button { .. })
                    {
                        m.add(&e.name, "opacity", true)
                    }
                }
            }
        }
        m
    }

    pub fn sample(&mut self, w: &EngineWorld) {
        let mut reset = false;
        if self.initialized {
            let loaded = w.scene_load_count - self.loads;
            let skip = w.scene_skip_count - self.skips;
            let cinema = w.cutscene_skip_count - self.cinematic_skips;
            self.scene_changes += loaded;
            self.player_skips += skip;
            self.cutscene_skips += cinema;
            if skip == 0 {
                if loaded > 0 && fade(w) < 0.999 {
                    self.cuts += loaded
                }
                self.fade_jump = self.fade_jump.max((fade(w) - self.previous_fade).abs());
            }
            if skip > 0 || loaded > 0 {
                self.masked_load = skip == 0 && loaded == 1 && fade(w) >= 0.999;
            }
            if self.masked_load && w.scene_transition.is_none() {
                self.completed_fades += 1;
                self.masked_load = false;
            }
            reset = loaded > 0 && (fade(w) >= 0.999 || skip > 0 || self.reason.is_some());
        }
        self.initialized = true;
        self.previous_fade = fade(w);
        self.loads = w.scene_load_count;
        self.skips = w.scene_skip_count;
        self.cinematic_skips = w.cutscene_skip_count;
        for t in &mut self.traces {
            t.sample(w, reset)
        }
    }

    pub fn verify(&self, a: &Value) -> Result<(), String> {
        let (e, p) = key(a);
        let t = self
            .traces
            .iter()
            .find(|t| t.entity == e && t.property == p)
            .ok_or("Put motion assertions in the phase that exercises the transition")?;
        if p == "scene_fade"
            && (self.scene_changes != 1
                || self.player_skips > 0
                || self.cuts > 0
                || self.previous_fade > 0.001
                || self.fade_jump >= 0.999
                || t.values.first().is_none_or(|v| *v > 0.001))
        {
            return Err(
                "scene_fade requires one complete gradual out/load/in without cuts or skips".into(),
            );
        }
        t.check(a)
    }

    pub fn report(&self) -> Vec<Value> {
        self.traces.iter().map(|t|{
            let (lo,hi)=t.bounds();
            json!({"entity":t.entity,"property":t.property,"samples":t.values.len(),"start":t.values.first(),"middle":t.values.get(t.values.len()/2),"end":t.values.last(),"min":lo,"max":hi,"max_step":t.max_step,"intermediate_changes":t.changes,"clip_changes":t.switches,"end_clip":t.clip,"missing":t.missing>0,"new_segment":t.segmented,"automatic":t.automatic})
        }).collect()
    }
    pub fn events(&self) -> Value {
        json!({"scene_changes":self.scene_changes,"player_skips":self.player_skips,"cutscene_skips":self.cutscene_skips,"cuts":self.cuts,"intentional_cut":self.reason,"max_fade_step":self.fade_jump})
    }
}

#[derive(Default)]
pub(super) struct Budget {
    spec: Option<ArtDirectionSpec>,
    masked_load: bool,
    pub issues: Vec<String>,
    verified: std::collections::BTreeSet<&'static str>,
    exceptions: Vec<Value>,
}
impl Budget {
    pub fn load(w: &EngineWorld) -> Self {
        let spec = super::load_art(w);
        Self {
            spec,
            ..Default::default()
        }
    }
    pub fn observe(&mut self, name: &str, m: &MotionSamples) {
        let Some(spec) = &self.spec else { return };
        self.masked_load = m.masked_load;
        if m.completed_fades > 0 && m.fade_jump < 0.999 {
            self.verified.insert("scene");
        }
        if m.player_skips + m.cutscene_skips > 0 || m.cuts > 0 && m.reason.is_some() {
            self.exceptions
                .push(json!({"phase":name,"events":m.events()}))
        }
        if spec.motion_budget.require_scene_transitions
            && (m.cuts > 0 && m.reason.is_none() || m.fade_jump >= 0.999)
        {
            self.issues.push(format!(
                "{name}: abrupt scene change without a gradual fade"
            ))
        }
        for t in &m.traces {
            let category = match t.property.as_str() {
                "scene_fade" => "scene",
                "pose" => "character",
                "camera" | "camera_target" | "camera_lens" => "camera",
                _ => "ui",
            };
            if category == "scene"
                || !match category {
                    "camera" => spec.motion_budget.require_camera_motion,
                    "character" => spec.motion_budget.require_character_animations,
                    _ => spec.motion_budget.require_ui_transitions,
                }
            {
                continue;
            }
            if category == "camera" && m.cutscene_skips > 0 {
                continue;
            }
            let (lo, hi) = t.bounds();
            let dominant_step = t.values.len() >= 5 && t.max_step > 0.8 * (hi - lo);
            if !dominant_step && t.check(&Value::Null).is_ok() {
                self.verified.insert(category);
            } else if t.changes > 0 && !t.segmented && t.missing == 0 && t.values.len() > 2 {
                self.issues.push(format!(
                    "{name}: {} {} changed abruptly",
                    t.entity, t.property
                ))
            }
        }
    }
    pub fn report(&self) -> Value {
        let Some(s) = &self.spec else {
            return json!({"status":"no_contract"});
        };
        let b = &s.motion_budget;
        let missing: Vec<_> = [
            ("ui", b.require_ui_transitions),
            ("character", b.require_character_animations),
            ("scene", b.require_scene_transitions),
            ("camera", b.require_camera_motion),
        ]
        .into_iter()
        .filter_map(|(k, required)| (required && !self.verified.contains(k)).then_some(k))
        .collect();
        json!({"status":if !self.issues.is_empty(){"failed"}else if !missing.is_empty(){"unverified"}else{"passed"},"verified":self.verified,"unverified":missing,"issues":self.issues,"exceptions":self.exceptions})
    }
}
