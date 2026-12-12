use crate::sim_seq::{apply_input_step, capture_viewport_png};
use crate::design_pipeline::story;
use crate::{EngineRuntime, json_to_script_value};
use flopr_core::{EngineWorld, LogLevel, QuestStatus, SceneData, ScriptValue, UiKind, ViewMode};
use flopr_render::SceneRenderer;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

mod motion;

pub(crate) fn load_art(w: &EngineWorld) -> Option<crate::anti_slop::ArtDirectionSpec> {
    let path = w.project_root.as_ref()?.join("art_direction.ron");
    ron::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

#[derive(Default)]
pub(crate) struct PhaseTracker {
    motion: motion::MotionSamples,
    min_pos: HashMap<u64, [f32; 3]>,
    max_pos: HashMap<u64, [f32; 3]>,
    ever_grounded_2d: HashSet<u64>,
    ever_grounded_3d: HashSet<u64>,
    clicked_buttons: HashSet<String>,
    seen_triggers: HashSet<(u64, u64)>,
}

impl PhaseTracker {
    pub(crate) fn sample_world(&mut self, world: &EngineWorld) {
        self.motion.sample(world);
        for meta in world.ecs.query::<&flopr_core::EntityMeta>().iter() {
            let id = meta.id;
            let p = world.world_transform(id).position;
            self.min_pos
                .entry(id)
                .and_modify(|m| {
                    m[0] = m[0].min(p[0]);
                    m[1] = m[1].min(p[1]);
                    m[2] = m[2].min(p[2]);
                })
                .or_insert(p);
            self.max_pos
                .entry(id)
                .and_modify(|m| {
                    m[0] = m[0].max(p[0]);
                    m[1] = m[1].max(p[1]);
                    m[2] = m[2].max(p[2]);
                })
                .or_insert(p);
            if world.is_entity_grounded(id) {
                self.ever_grounded_2d.insert(id);
            }
            if world.is_entity_grounded_3d(id) {
                self.ever_grounded_3d.insert(id);
            }
        }
        for b in &world.clicked_ui_buttons {
            self.clicked_buttons.insert(b.clone());
        }
        for ev in &world.trigger_events {
            self.seen_triggers.insert((ev.entity_a, ev.entity_b));
            self.seen_triggers.insert((ev.entity_b, ev.entity_a));
        }
        for ev in &world.trigger_enter_events {
            self.seen_triggers.insert((ev.entity_a, ev.entity_b));
            self.seen_triggers.insert((ev.entity_b, ev.entity_a));
        }
        for ev in &world.trigger_events_3d {
            self.seen_triggers.insert((ev.entity_a, ev.entity_b));
            self.seen_triggers.insert((ev.entity_b, ev.entity_a));
        }
        for ev in &world.trigger_enter_events_3d {
            self.seen_triggers.insert((ev.entity_a, ev.entity_b));
            self.seen_triggers.insert((ev.entity_b, ev.entity_a));
        }
    }
}

pub(crate) fn snapshot_positions(world: &EngineWorld) -> HashMap<u64, [f32; 3]> {
    let mut map = HashMap::new();
    for meta in world.ecs.query::<&flopr_core::EntityMeta>().iter() {
        map.insert(meta.id, world.world_transform(meta.id).position);
    }
    map
}

fn resolve_optional_entity_id(world: &EngineWorld, val: &Value) -> Option<u64> {
    if let Some(id) = val.as_u64() {
        return world.id_to_entity.contains_key(&id).then_some(id);
    }
    if let Some(name) = val.as_str() {
        return world.find_id_by_name(name);
    }
    if let Some(obj) = val.as_object() {
        if let Some(id) = obj.get("id").and_then(|v| v.as_u64()) {
            return world.id_to_entity.contains_key(&id).then_some(id);
        }
        if let Some(name) = obj.get("entity").or_else(|| obj.get("name")).and_then(|v| v.as_str()) {
            return world.find_id_by_name(name);
        }
    }
    None
}

fn entity_label(assn: &Value) -> String {
    assn.get("entity")
        .or_else(|| assn.get("name"))
        .and_then(|v| {
            v.as_str()
                .map(ToString::to_string)
                .or_else(|| v.as_u64().map(|n| format!("#{n}")))
        })
        .unwrap_or_else(|| String::from("<entity>"))
}

fn check_numeric_bound(label: &str, actual: f32, spec: &Value) -> Result<(), String> {
    if let Some(exact) = spec.as_f64() {
        let e = exact as f32;
        if (actual - e).abs() > 0.25 {
            return Err(format!("{label}: expected ~{e:.3}, got {actual:.3}"));
        }
        return Ok(());
    }
    let Some(obj) = spec.as_object() else {
        return Err(format!("{label}: expected numeric value or {{ min, max, near, tolerance }}"));
    };
    if let Some(min) = obj.get("min").and_then(|v| v.as_f64())
        && actual < min as f32
    {
        return Err(format!("{label}: {actual:.3} < min {:.3}", min as f32));
    }
    if let Some(max) = obj.get("max").and_then(|v| v.as_f64())
        && actual > max as f32
    {
        return Err(format!("{label}: {actual:.3} > max {:.3}", max as f32));
    }
    if let Some(near) = obj.get("near").and_then(|v| v.as_f64()) {
        let tol = obj
            .get("tolerance")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.25) as f32;
        let target = near as f32;
        if (actual - target).abs() > tol {
            return Err(format!(
                "{label}: {actual:.3} outside {target:.3} +/- {tol:.3}"
            ));
        }
    }
    Ok(())
}

fn script_val_eq_json(sv: &ScriptValue, jv: &Value) -> bool {
    match (sv, jv) {
        (ScriptValue::Bool(a), Value::Bool(b)) => a == b,
        (ScriptValue::String(a), Value::String(b)) => a == b,
        (ScriptValue::Int(a), Value::Number(n)) => {
            if let Some(bi) = n.as_i64() {
                *a == bi
            } else if let Some(bf) = n.as_f64() {
                (*a as f64 - bf).abs() < 1e-4
            } else {
                false
            }
        }
        (ScriptValue::Float(a), Value::Number(n)) => n
            .as_f64()
            .is_some_and(|bf| (*a - bf).abs() < 1e-4),
        _ => false,
    }
}

fn script_val_f64(sv: &ScriptValue) -> Option<f64> {
    match sv {
        ScriptValue::Int(v) => Some(*v as f64),
        ScriptValue::Float(v) => Some(*v),
        _ => None,
    }
}

fn resolve_ui_center(world: &EngineWorld, name: &str) -> Result<(u64, [f32; 2]), String> {
    let vw = world.viewport_size[0].max(1) as f32;
    let vh = world.viewport_size[1].max(1) as f32;
    let Some(id) = world.find_id_by_name(name) else {
        return Err(format!("UI element '{name}' not found"));
    };
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return Err(format!("UI entity '{name}' missing"));
    };
    let ui = world.ecs.get::<&flopr_core::UiElement>(ent)
        .map_err(|_| format!("Entity '{name}' is not a UI element"))?;
    if !ui.visible || !world.is_entity_active_in_hierarchy(id) {
        return Err(format!("UI element '{name}' is not visible/active"));
    }
    if !matches!(ui.kind, UiKind::Button { .. } | UiKind::Toggle { .. }
        | UiKind::Slider { .. } | UiKind::TextInput { .. }) {
        return Err(format!("UI element '{name}' does not accept clicks"));
    }
    let resolved = world.resolve_all_ui_rects(vw, vh);
    let Some(&(rect, _)) = resolved.get(&id) else {
        return Err(format!("UI element '{name}' has no resolved rect"));
    };
    Ok((id, [rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5]))
}

pub(crate) fn step_and_track(
    runtime: &mut EngineRuntime,
    frames: u64,
    dt: f32,
    tracker: &mut PhaseTracker,
) {
    for _ in 0..frames {
        runtime.step_one_frame(dt);
        tracker.sample_world(&runtime.world);
    }
}

pub(crate) fn eval_single_assertion(
    runtime: &EngineRuntime,
    assn: &Value,
    start_pos: &HashMap<u64, [f32; 3]>,
    phase_start_pos: &HashMap<u64, [f32; 3]>,
    tracker: &PhaseTracker,
    errors_before: u64,
) -> Result<(), String> {
    let kind = assn
        .get("type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Assertion missing 'type' string"))?
        .to_ascii_lowercase();

    let world = &runtime.world;

    match kind.as_str() {
        "motion" => tracker.motion.verify(assn),
        "scene_is" => {
            let path = assn.get("path").and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or("scene_is requires 'path'")?;
            let expected = runtime.resolve_project_path(path)?;
            if world.active_scene_path.as_ref() != Some(&expected) {
                return Err(format!("scene_is: expected '{path}', got {:?}", world.active_scene_path));
            }
            Ok(())
        }
        "exists" => {
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let found = assn
                .get("entity")
                .or_else(|| assn.get("name"))
                .and_then(|v| resolve_optional_entity_id(world, v))
                .is_some();
            if found != expected {
                return Err(format!(
                    "exists({}): expected {expected}, got {found}",
                    entity_label(assn)
                ));
            }
            Ok(())
        }
        "despawned" => {
            let found = assn
                .get("entity")
                .or_else(|| assn.get("name"))
                .and_then(|v| resolve_optional_entity_id(world, v))
                .is_some();
            if found {
                return Err(format!(
                    "despawned({}): entity still exists",
                    entity_label(assn)
                ));
            }
            Ok(())
        }
        "grounded" | "grounded_2d" | "grounded_3d" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("grounded({}): entity not found", entity_label(assn)))?;
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let ever = assn.get("ever").and_then(|v| v.as_bool()).unwrap_or(false);
            let use_3d = match kind.as_str() {
                "grounded_3d" => true,
                "grounded_2d" => false,
                _ => matches!(world.view_mode, ViewMode::Mode3D),
            };
            let actual = if ever {
                if use_3d {
                    tracker.ever_grounded_3d.contains(&id)
                } else {
                    tracker.ever_grounded_2d.contains(&id)
                }
            } else if use_3d {
                world.is_entity_grounded_3d(id)
            } else {
                world.is_entity_grounded(id)
            };
            if actual != expected {
                return Err(format!(
                    "{kind}({}): expected {expected}, got {actual}",
                    entity_label(assn)
                ));
            }
            Ok(())
        }
        "position" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("position({}): entity not found", entity_label(assn)))?;
            let pos = world.world_transform(id).position;
            let lbl = entity_label(assn);
            if let Some(x) = assn.get("x") {
                check_numeric_bound(&format!("{lbl}.x"), pos[0], x)?;
            }
            if let Some(y) = assn.get("y") {
                check_numeric_bound(&format!("{lbl}.y"), pos[1], y)?;
            }
            if let Some(z) = assn.get("z") {
                check_numeric_bound(&format!("{lbl}.z"), pos[2], z)?;
            }
            if let Some(target) = assn.get("target").and_then(|v| v.as_array())
                && target.len() >= 2
            {
                let tx = target[0].as_f64().unwrap_or(0.0) as f32;
                let ty = target[1].as_f64().unwrap_or(0.0) as f32;
                let tz = target.get(2).and_then(|v| v.as_f64()).unwrap_or(pos[2] as f64) as f32;
                let max_d = assn
                    .get("max_distance")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                let dx = pos[0] - tx;
                let dy = pos[1] - ty;
                let dz = pos[2] - tz;
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if dist > max_d {
                    return Err(format!(
                        "{lbl}: distance {dist:.3} > max_distance {max_d:.3}"
                    ));
                }
            }
            Ok(())
        }
        "peak_position" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("peak_position({}): entity not found", entity_label(assn)))?;
            let lbl = entity_label(assn);
            let min_p = tracker
                .min_pos
                .get(&id)
                .copied()
                .unwrap_or_else(|| world.world_transform(id).position);
            let max_p = tracker
                .max_pos
                .get(&id)
                .copied()
                .unwrap_or_else(|| world.world_transform(id).position);
            for (field, val) in [
                ("min_x", min_p[0]),
                ("max_x", max_p[0]),
                ("min_y", min_p[1]),
                ("max_y", max_p[1]),
                ("min_z", min_p[2]),
                ("max_z", max_p[2]),
            ] {
                if let Some(spec) = assn.get(field) {
                    check_numeric_bound(&format!("{lbl}.{field}"), val, spec)?;
                }
            }
            Ok(())
        }
        "moved_by" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("moved_by({}): entity not found", entity_label(assn)))?;
            let lbl = entity_label(assn);
            let base = if assn
                .get("baseline")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("start"))
            {
                start_pos.get(&id).copied()
            } else {
                phase_start_pos.get(&id).copied()
            }
            .unwrap_or_else(|| world.world_transform(id).position);
            let cur = world.world_transform(id).position;
            let d = [cur[0] - base[0], cur[1] - base[1], cur[2] - base[2]];
            if let Some(dx) = assn.get("dx") {
                check_numeric_bound(&format!("{lbl}.dx"), d[0], dx)?;
            }
            if let Some(dy) = assn.get("dy") {
                check_numeric_bound(&format!("{lbl}.dy"), d[1], dy)?;
            }
            if let Some(dz) = assn.get("dz") {
                check_numeric_bound(&format!("{lbl}.dz"), d[2], dz)?;
            }
            let axis = assn
                .get("axis")
                .and_then(|v| v.as_str())
                .unwrap_or("xyz")
                .to_ascii_lowercase();
            let metric = match axis.as_str() {
                "x" => d[0].abs(),
                "y" => d[1].abs(),
                "z" => d[2].abs(),
                "xy" => (d[0] * d[0] + d[1] * d[1]).sqrt(),
                "xz" => (d[0] * d[0] + d[2] * d[2]).sqrt(),
                _ => (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
            };
            if let Some(min) = assn.get("min").and_then(|v| v.as_f64())
                && metric < min as f32
            {
                return Err(format!(
                    "{lbl}.moved_by({axis}): {metric:.3} < min {:.3}",
                    min as f32
                ));
            }
            if let Some(max) = assn.get("max").and_then(|v| v.as_f64())
                && metric > max as f32
            {
                return Err(format!(
                    "{lbl}.moved_by({axis}): {metric:.3} > max {:.3}",
                    max as f32
                ));
            }
            Ok(())
        }
        "velocity" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("velocity({}): entity not found", entity_label(assn)))?;
            let vel = world
                .get_entity_data(id)
                .and_then(|d| d.velocity.map(|v| v.linear))
                .unwrap_or([0.0; 3]);
            let lbl = entity_label(assn);
            if let Some(vx) = assn.get("vx") {
                check_numeric_bound(&format!("{lbl}.vx"), vel[0], vx)?;
            }
            if let Some(vy) = assn.get("vy") {
                check_numeric_bound(&format!("{lbl}.vy"), vel[1], vy)?;
            }
            if let Some(vz) = assn.get("vz") {
                check_numeric_bound(&format!("{lbl}.vz"), vel[2], vz)?;
            }
            let spd = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
            if let Some(smin) = assn.get("speed_min").and_then(|v| v.as_f64())
                && spd < smin as f32
            {
                return Err(format!("{lbl}.speed: {spd:.3} < min {:.3}", smin as f32));
            }
            if let Some(smax) = assn.get("speed_max").and_then(|v| v.as_f64())
                && spd > smax as f32
            {
                return Err(format!("{lbl}.speed: {spd:.3} > max {:.3}", smax as f32));
            }
            Ok(())
        }
        "global_equals" => {
            let key = assn
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("global_equals missing 'key'"))?;
            let expected = assn
                .get("value")
                .ok_or_else(|| String::from("global_equals missing 'value'"))?;
            let Some(actual) = world.globals.get(key) else {
                return Err(format!("global '{key}' is unset (expected {expected})"));
            };
            if !script_val_eq_json(actual, expected) {
                return Err(format!(
                    "global '{key}': expected {expected}, got {actual:?}"
                ));
            }
            Ok(())
        }
        "global_at_least" => {
            let key = assn
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("global_at_least missing 'key'"))?;
            let min_val = assn
                .get("value")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| String::from("global_at_least missing numeric 'value'"))?;
            let Some(actual) = world.globals.get(key).and_then(script_val_f64) else {
                return Err(format!("global '{key}' missing or non-numeric"));
            };
            if actual < min_val {
                return Err(format!("global '{key}': {actual} < {min_val}"));
            }
            Ok(())
        }
        "quest_status" => {
            let qid = assn
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_status missing 'quest_id'"))?;
            let expected_str = assn
                .get("expected")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_status missing 'expected'"))?;
            let expected = QuestStatus::from_str_loose(expected_str)
                .ok_or_else(|| format!("Invalid quest status '{expected_str}'"))?;
            let actual = world.quests.status(qid);
            if actual != Some(expected) {
                return Err(format!(
                    "quest '{qid}': expected {:?}, got {:?}",
                    expected, actual
                ));
            }
            Ok(())
        }
        "quest_step_completed" => {
            let qid = assn
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_step_completed missing 'quest_id'"))?;
            let sid = assn
                .get("step_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_step_completed missing 'step_id'"))?;
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if !world.quests.get(qid).is_some_and(|q| q.steps.iter().any(|s| s.id == sid)) {
                return Err(format!("Unknown quest step '{qid}/{sid}'"));
            }
            let actual = world.quests.is_step_completed(qid, sid);
            if actual != expected {
                return Err(format!(
                    "quest '{qid}' step '{sid}': expected completed={expected}, got {actual}"
                ));
            }
            Ok(())
        }
        "dialogue_active" => {
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let snap = world.dialogue_snapshot();
            if let Some(source) = assn.get("source").and_then(Value::as_str)
                && snap.source_entity_name != source
            {
                return Err(format!("dialogue source: expected '{source}', got '{}'", snap.source_entity_name));
            }
            if snap.active != expected {
                return Err(format!(
                    "dialogue_active: expected {expected}, got {}",
                    snap.active
                ));
            }
            if let Some(spk) = assn.get("speaker").and_then(|v| v.as_str())
                && snap.speaker != spk
            {
                return Err(format!(
                    "dialogue speaker: expected '{spk}', got '{}'",
                    snap.speaker
                ));
            }
            if let Some(nid) = assn.get("node_id").and_then(|v| v.as_str())
                && snap.node_id != nid
            {
                return Err(format!(
                    "dialogue node_id: expected '{nid}', got '{}'",
                    snap.node_id
                ));
            }
            Ok(())
        }
        "interactable_active" => {
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let actual = world.active_interactable.is_some();
            if actual != expected {
                return Err(format!(
                    "interactable_active: expected {expected}, got {actual}"
                ));
            }
            if let Some(info) = &world.active_interactable {
                if let Some(ent) = assn.get("entity").and_then(|v| v.as_str())
                    && info.entity_name != ent
                {
                    return Err(format!(
                        "interactable entity: expected '{ent}', got '{}'",
                        info.entity_name
                    ));
                }
                if let Some(sub) = assn.get("prompt_contains").and_then(|v| v.as_str())
                    && !info.prompt.contains(sub)
                {
                    return Err(format!(
                        "interactable prompt '{}' missing '{sub}'",
                        info.prompt
                    ));
                }
            }
            Ok(())
        }
        "ui_visible" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("ui_visible({}): entity not found", entity_label(assn)))?;
            let expected = assn
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let vis = world
                .get_entity_data(id)
                .and_then(|d| d.ui.map(|u| u.visible))
                .unwrap_or(false)
                && world.ui_is_visible(id);
            if vis != expected {
                return Err(format!(
                    "ui_visible({}): expected {expected}, got {vis}",
                    entity_label(assn)
                ));
            }
            Ok(())
        }
        "ui_text" => {
            let id = resolve_optional_entity_id(world, assn)
                .ok_or_else(|| format!("ui_text({}): entity not found", entity_label(assn)))?;
            let data = world
                .get_entity_data(id)
                .ok_or_else(|| format!("ui_text({}): missing data", entity_label(assn)))?;
            let ui = data
                .ui
                .ok_or_else(|| format!("ui_text({}): not a UI element", entity_label(assn)))?;
            let text = match &ui.kind {
                UiKind::Label { text, .. } => text.as_str(),
                UiKind::Button { text, .. } => text.as_str(),
                UiKind::Toggle { label, .. } => label.as_str(),
                UiKind::TextInput { text, .. } => text.as_str(),
                _ => {
                    return Err(format!(
                        "ui_text({}): widget has no text field",
                        entity_label(assn)
                    ));
                }
            };
            if let Some(eq) = assn.get("equals").and_then(|v| v.as_str())
                && text != eq
            {
                return Err(format!(
                    "ui_text({}): expected '{eq}', got '{text}'",
                    entity_label(assn)
                ));
            }
            if let Some(sub) = assn.get("contains").and_then(|v| v.as_str())
                && !text.contains(sub)
            {
                return Err(format!(
                    "ui_text({}): '{text}' does not contain '{sub}'",
                    entity_label(assn)
                ));
            }
            Ok(())
        }
        "ui_clicked" => {
            let name = assn
                .get("entity")
                .or_else(|| assn.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("ui_clicked missing 'entity' string"))?;
            if !tracker.clicked_buttons.contains(name) {
                return Err(format!("ui_clicked: '{name}' was not clicked in this phase"));
            }
            Ok(())
        }
        "trigger_entered" => {
            let a = assn
                .get("entity_a")
                .or_else(|| assn.get("entity"))
                .and_then(|v| resolve_optional_entity_id(world, v))
                .ok_or_else(|| String::from("trigger_entered: entity_a not found"))?;
            if let Some(b_val) = assn.get("entity_b") {
                let b = resolve_optional_entity_id(world, b_val)
                    .ok_or_else(|| String::from("trigger_entered: entity_b not found"))?;
                if !tracker.seen_triggers.contains(&(a, b)) {
                    return Err(format!("trigger_entered: no trigger between #{a} and #{b}"));
                }
            } else if !tracker.seen_triggers.iter().any(|&(x, y)| x == a || y == a) {
                return Err(format!("trigger_entered: no triggers observed for #{a}"));
            }
            Ok(())
        }
        "ui_layout_clean" => {
            let report = runtime.inspect_ui_layout_impl(assn);
            let allow_warn = assn
                .get("allow_warnings")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let allow_panel_ov = assn
                .get("allow_panel_overlaps")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let panel_ov = report
                .get("panel_overlaps")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if !allow_panel_ov && panel_ov > 0 {
                return Err(format!(
                    "ui_layout_clean: {panel_ov} cross-hierarchy panel overlaps detected"
                ));
            }
            let warn_count = report
                .get("warnings")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if !allow_warn && warn_count > 0 {
                return Err(format!("ui_layout_clean: {warn_count} UI layout warnings: {}", report["warnings"]));
            }
            Ok(())
        }
        "no_error_logs" => {
            let errs = world.logged_error_count() - errors_before;
            if errs > 0 {
                return Err(format!("no_error_logs: {errs} runtime errors logged"));
            }
            Ok(())
        }
        other => Err(format!("Unknown assertion type '{other}'")),
    }
}

pub(crate) fn execute_verify_playtest(
    runtime: &mut EngineRuntime,
    args: &Value,
    mut gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let restore_after = args
        .get("restore_after")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let allow_errors = args
        .get("allow_errors")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let default_dt = args
        .get("dt")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0 / 60.0) as f32;

    if runtime.world.playing {
        runtime.stop_play();
    }

    let phases = args.get("phases").and_then(Value::as_array).map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(args));
    let story_spec = if phases.iter().any(|p| p.get("expect_outcome").is_some()) {
        if phases.iter().any(|p| p.get("set_globals").is_some()) {
            return Err("Story routes must exercise gameplay without set_globals".into());
        }
        Some(story::load_for_test(&runtime.world)?)
    } else {
        None
    };
    let prev_viewport = runtime.world.viewport_size;
    let errors_before = runtime.world.logged_error_count();
    let prev_scene: Option<(SceneData, Option<PathBuf>)> = if args.get("scene_path").is_some()
        && restore_after
    {
        Some((
            runtime.world.to_scene_data(),
            runtime.world.active_scene_path.clone(),
        ))
    } else {
        None
    };

    if let Some(rel) = args.get("scene_path").and_then(|v| v.as_str()) {
        let full = runtime.resolve_project_path(rel)?;
        runtime
            .world
            .load_scene_file(full)
            .map_err(|e| e.to_string())?;
        runtime.scripts.reset_runtime();
        runtime.scripts.reload_if_changed(&mut runtime.world);
    }

    if let Some(w) = args.get("width").and_then(|v| v.as_u64())
        && let Some(h) = args.get("height").and_then(|v| v.as_u64())
    {
        runtime.world.viewport_size = [w.max(1) as u32, h.max(1) as u32];
    }

    runtime.start_play();
    let mut budget = motion::Budget::load(&runtime.world);
    let start_pos = snapshot_positions(&runtime.world);

    let mut total_frames: u64 = 0;
    let mut assertion_count: usize = 0;
    let mut passed_count: usize = 0;
    let mut failures: Vec<Value> = Vec::new();
    let mut phase_results: Vec<Value> = Vec::new();
    let mut screenshots: Vec<String> = Vec::new();
    let mut last_b64: Option<String> = None;

    for (idx, phase) in phases.iter().enumerate() {
        let pname = phase
            .get("name")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("phase_{idx}"));
        let dt = phase
            .get("dt")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32)
            .unwrap_or(default_dt);

        if let Some(globals) = phase.get("set_globals").and_then(|v| v.as_object()) {
            for (k, v) in globals {
                runtime
                    .world
                    .globals
                    .insert(k.clone(), json_to_script_value(v));
            }
        }

        let phase_start_pos = snapshot_positions(&runtime.world);
        let mut tracker = PhaseTracker {
            motion: motion::MotionSamples::from_phase(phase, &runtime.world, &budget),
            ..Default::default()
        };
        tracker.sample_world(&runtime.world);
        let mut phase_failures: Vec<String> = Vec::new();
        let mut phase_frames: u64 = 0;

        if let Some(click_val) = phase.get("click_ui") {
            let targets = click_val.as_array().map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(click_val));
            for target in targets {
                let center = target.as_str()
                    .ok_or_else(|| "click_ui requires a widget name".to_owned())
                    .and_then(|name| resolve_ui_center(&runtime.world, name));
                match center {
                    Ok((_, center)) => {
                        runtime.world.input.mouse_pos = center;
                        runtime.world.input.inject_mouse_button("left", true);
                        step_and_track(runtime, 1, dt, &mut tracker);
                        runtime.world.input.inject_mouse_button("left", false);
                        step_and_track(runtime, 1, dt, &mut tracker);
                        phase_frames += 2;
                    }
                    Err(e) => {
                        failures.push(json!({
                            "phase": pname, "action": "click_ui", "target": target, "error": e
                        }));
                        phase_failures.push(e);
                    }
                }
            }
        }

        if let Some(steps) = phase.get("steps").and_then(|v| v.as_array()) {
            for step in steps {
                apply_input_step(&mut runtime.world, step);
                let frames = step
                    .get("frames")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1)
                    .min(7200_u64.saturating_sub(total_frames + phase_frames));
                step_and_track(runtime, frames, dt, &mut tracker);
                phase_frames += frames;
                if total_frames + phase_frames >= 7200 {
                    break;
                }
            }
        } else if let Some(frames) = phase.get("frames").and_then(|v| v.as_u64()) {
            let clamped = frames.min(7200_u64.saturating_sub(total_frames + phase_frames));
            step_and_track(runtime, clamped, dt, &mut tracker);
            phase_frames += clamped;
        }
        total_frames += phase_frames;

        if let Some(assns) = phase.get("assertions").and_then(|v| v.as_array()) {
            for a in assns {
                assertion_count += 1;
                match eval_single_assertion(
                    runtime,
                    a,
                    &start_pos,
                    &phase_start_pos,
                    &tracker,
                    errors_before,
                ) {
                    Ok(()) => passed_count += 1,
                    Err(msg) => {
                        phase_failures.push(msg.clone());
                        failures.push(json!({ "phase": pname, "error": msg, "assertion": a }));
                    }
                }
            }
        }

        if let (Some(spec), Some(id)) = (&story_spec, phase.get("expect_outcome")) {
            assertion_count += 1;
            let result = story::verify_outcome(spec, id.as_str().unwrap_or(""), |check| {
                eval_single_assertion(runtime, check, &start_pos, &phase_start_pos, &tracker, errors_before)
            });
            match result {
                Ok(()) => passed_count += 1,
                Err(msg) => {
                    failures.push(json!({"phase":pname,"error":msg,"expect_outcome":id}));
                    phase_failures.push(msg);
                }
            }
        }
        let want_shot = phase
            .get("capture_screenshot")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || phase.get("screenshot_path").is_some()
            || (!phase_failures.is_empty()
                && phase
                    .get("screenshot_on_failure")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true));
        if want_shot
            && let Some((dev, queue, ren)) = gpu.as_mut().map(|(d, q, r)| (*d, *q, &mut **r))
        {
            let viewport = runtime.world.viewport_size;
            let mut shot = phase.clone();
            if let Some(opts) = shot.as_object_mut() {
                opts.entry("width").or_insert(json!(viewport[0]));
                opts.entry("height").or_insert(json!(viewport[1]));
            }
            if let Ok((sp, b64)) = capture_viewport_png(&mut runtime.world, &shot, Some((dev, queue, ren))) {
                if let Some(p) = sp {
                    screenshots.push(p);
                }
                last_b64 = Some(b64);
            }
            runtime.world.viewport_size = viewport;
        }

        budget.observe(&pname, &tracker.motion);
        phase_results.push(json!({
            "name": pname,
            "frames": phase_frames,
            "active_scene_path": runtime.world.active_scene_path,
            "expect_outcome": phase.get("expect_outcome"),
            "motion": tracker.motion.report(),
            "motion_events": tracker.motion.events(),
            "passed": phase_failures.is_empty(),
            "failures": phase_failures,
        }));
    }

    if args.get("phases").is_some()
        && let Some(top_assns) = args.get("assertions").and_then(|v| v.as_array())
    {
        let empty_tracker = PhaseTracker::default();
        for a in top_assns {
            assertion_count += 1;
            match eval_single_assertion(
                runtime,
                a,
                &start_pos,
                &start_pos,
                &empty_tracker,
                errors_before,
            ) {
                Ok(()) => passed_count += 1,
                Err(msg) => {
                    failures.push(json!({ "phase": "final", "error": msg, "assertion": a }));
                }
            }
        }
    }

    let new_errors = runtime.world.logged_error_count() - errors_before;
    let mut error_logs: Vec<Value> = runtime
        .world
        .logs
        .iter()
        .rev()
        .filter(|e| matches!(e.level, LogLevel::Error))
        .take(new_errors as usize)
        .map(|e| json!({ "source": e.source, "message": e.message, "tick": e.tick }))
        .collect();
    error_logs.reverse();
    if !allow_errors && new_errors > 0 {
        failures.push(json!({
            "phase": "logs",
            "error": format!("{new_errors} runtime error(s) logged during playtest"),
        }));
    }

    let final_shot = args
        .get("capture_screenshot")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || args.get("screenshot_path").is_some();
    if final_shot
        && let Some((dev, queue, ren)) = gpu.as_mut().map(|(d, q, r)| (*d, *q, &mut **r))
        && let Ok((sp, b64)) = capture_viewport_png(&mut runtime.world, args, Some((dev, queue, ren)))
    {
        if let Some(p) = sp {
            screenshots.push(p);
        }
        last_b64 = Some(b64);
    }

    if restore_after {
        runtime.stop_play();
        runtime.world.viewport_size = prev_viewport;
        if let Some((orig_scene, orig_path)) = prev_scene {
            runtime.world.load_scene_data(&orig_scene);
            runtime.world.active_scene_path = orig_path;
            runtime.scripts.reset_runtime();
            runtime.scripts.reload_if_changed(&mut runtime.world);
        }
    }

    let motion_budget = budget.report();
    if args["enforce_motion_budget"] == true && motion_budget["status"] != "passed" {
        failures.push(json!({"phase":"motion_budget","error":"Motion requirements failed or lack evidence","details":motion_budget}));
    }
    let status = if !failures.is_empty() {
        "failed"
    } else if total_frames == 0 && assertion_count == 0 {
        "not_run"
    } else {
        "passed"
    };
    Ok((
        json!({
            "passed": status == "passed",
            "status": status,
            "total_frames": total_frames,
            "assertion_count": assertion_count,
            "passed_count": passed_count,
            "failed_count": failures.len(),
            "new_errors": new_errors,
            "error_logs": error_logs,
            "failures": failures,
            "phase_results": phase_results,
            "motion_budget": motion_budget,
            "screenshots": screenshots,
        }),
        last_b64,
    ))
}

pub(crate) fn tool_definition_verify_playtest() -> Value {
    json!({
        "name": "verify_playtest",
        "description": "Automated deterministic playtest verifier: runs start_play -> ordered input/click_ui/set_globals phases -> evaluates physics, movement, trigger, narrative/quest, UI text/visibility/layout, and error-log assertions -> cleanly restores the scene via stop_play.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "scene_path": { "type": "string", "description": "Optional scene RON path to verify (restored afterward when restore_after is true)" },
                "enforce_motion_budget": {"type":"boolean","description":"Require an art contract, gradual evidence for every required category and no motion issues."},
                "intentional_cut":{"type":"string","description":"Reason for a direct scene cut in single-phase mode."},
                "restore_after": { "type": "boolean", "description": "Restore scene via stop_play when finished (default true)" },
                "allow_errors": { "type": "boolean", "description": "Fail when runtime LogLevel::Error occurs unless true (default false)" },
                "dt": { "type": "number", "description": "Timestep in seconds (default 1/60)" },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "phases": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "dt": { "type": "number" },
                            "intentional_cut":{"type":"string","description":"Reason for a deliberate direct scene cut. Does not count as a fade."},
                            "set_globals": { "type": "object" },
                            "expect_outcome": {"type":"string","description":"Require all checks of this story_bible outcome and no competing outcome in that act. Use real inputs without set_globals."},
                            "click_ui": { "description": "UI element name or array of names to click at rect center" },
                            "steps": { "type": "array", "items": { "type": "object" } },
                            "frames": { "type": "integer" },
                            "assertions": { "type": "array", "items": { "type": "object" } },
                            "capture_screenshot": { "type": "boolean" },
                            "screenshot_path": { "type": "string" },
                            "screenshot_on_failure": { "type": "boolean" }
                        }
                    }
                },
                "frames": { "type": "integer", "minimum": 0 },
                "expect_outcome": {"type":"string","description":"Single phase story outcome id"},
                "click_ui": { "description": "UI element name or array of names for a single phase" },
                "steps": { "type": "array", "items": { "type": "object" }, "description": "Shorthand single-phase steps when 'phases' is omitted" },
                "assertions": { "type": "array", "items": { "type": "object" } },
                "capture_screenshot": { "type": "boolean" },
                "screenshot_path": { "type": "string" }
            }
        }
    })
}

pub(crate) fn engine_api_playtest_section() -> Value {
    json!({
        "playtest_verifier": {
            "tool": "verify_playtest",
            "assertion_types": [
                "motion", "scene_is", "exists", "despawned", "grounded", "grounded_2d", "grounded_3d",
                "position", "peak_position", "moved_by", "velocity",
                "global_equals", "global_at_least", "quest_status", "quest_step_completed",
                "dialogue_active", "interactable_active", "ui_visible", "ui_text",
                "ui_clicked", "trigger_entered", "ui_layout_clean", "no_error_logs"
            ],
            "motion": "In a phase assert {type:'motion',entity:'PlayButton',property:'opacity',end:1,max_step:0.35}. Properties: opacity, highlight, press, pose (mesh entity, optional end_clip requires switch), scene_fade (one full transition), camera, camera_target, camera_lens (no entity). Camera position/target and pose measure distance from initial sample. Check start/middle/end and max_step. See motion_budget, motion_events.",
            "restarts": "Use transition_to_scene(path) for restarts too. Exercise the restart after winning, assert scene_fade and scene_is. Each phase reports motion_events including same-scene reloads, direct cuts and skips.",
            "note": "Use phases[].expect_outcome to verify a story_bible outcome by id without set_globals. Assert {type:'scene_is', path:'scenes/next.ron'} after real input. Empty runs return status 'not_run' and passed false."
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn verify_playtest_checks_physics_jump_ui_click_and_narrative() {
        let mut rt = EngineRuntime::new_headless();
        let build = rt.execute_tool(
            "build_scene_blueprint",
            &json!({
                "clear_scene": true,
                "view_mode": "2d",
                "entities": [
                    {
                        "name": "Floor",
                        "position": [0.0, -32.0, 0.0],
                        "collider2d": { "half_extents": [240.0, 16.0], "is_static": true }
                    },
                    {
                        "name": "Player",
                        "tag": "player",
                        "position": [0.0, 4.0, 0.0],
                        "collider2d": { "half_extents": [12.0, 16.0] },
                        "platformer2d": { "move_speed": 220.0, "jump_velocity": 420.0 }
                    },
                    {
                        "name": "Elder",
                        "position": [36.0, 0.0, 0.0],
                        "interactable": { "radius": 80.0, "prompt": "[E] Greet" },
                        "dialogue": {
                            "start_node": "n0",
                            "nodes": [{
                                "id": "n0",
                                "speaker": "Elder",
                                "text": "Forge ahead.",
                                "choices": [{
                                    "text": "On it!",
                                    "effects": [{ "type": "start_quest", "quest_id": "main_q" }]
                                }]
                            }]
                        },
                        "quest_tracker": {
                            "quests": [{
                                "id": "main_q",
                                "title": "First Step",
                                "steps": [{ "id": "s1", "description": "Move", "target": 1 }]
                            }]
                        }
                    }
                ],
                "ui": {
                    "preset": "dialogue_box",
                    "choice_count": 1,
                    "bind_dialogue": true
                }
            }),
            None,
        );
        assert!(build.ok, "{:?}", build.error);

        let verify = rt.execute_tool(
            "verify_playtest",
            &json!({
                "phases": [
                    {
                        "name": "land_and_prompt",
                        "frames": 25,
                        "assertions": [
                            { "type": "grounded", "entity": "Player", "expected": true },
                            { "type": "interactable_active", "entity": "Elder", "prompt_contains": "Greet" },
                            { "type": "ui_layout_clean" }
                        ]
                    },
                    {
                        "name": "jump_and_talk",
                        "steps": [
                            { "keys_down": ["space", "e"], "frames": 2 },
                            { "keys_up": ["space", "e"], "frames": 25 }
                        ],
                        "assertions": [
                            { "type": "peak_position", "entity": "Player", "max_y": { "min": 25.0 } },
                            { "type": "dialogue_active", "expected": true, "speaker": "Elder" }
                        ]
                    },
                    {
                        "name": "choose_dialogue_button",
                        "click_ui": "DialogueChoice0",
                        "assertions": [
                            { "type": "ui_clicked", "entity": "DialogueChoice0" },
                            { "type": "quest_status", "quest_id": "main_q", "expected": "active" }
                        ]
                    }
                ]
            }),
            None,
        );
        assert!(verify.ok, "{:?}", verify.error);
        assert_eq!(verify.result["passed"], json!(true), "{}", verify.result);
        assert!(!rt.world.playing);
    }

    #[test]
    fn verify_playtest_reports_failed_assertions_cleanly() {
        let mut rt = EngineRuntime::new_headless();
        rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Orb", "position": [0.0, 0.0, 0.0] }),
            None,
        );
        let res = rt.execute_tool(
            "verify_playtest",
            &json!({
                "steps": [{ "frames": 2 }],
                "assertions": [
                    { "type": "position", "entity": "Orb", "x": { "min": 50.0 } }
                ]
            }),
            None,
        );
        assert!(res.ok);
        assert_eq!(res.result["passed"], json!(false));
        assert_eq!(res.result["failed_count"], json!(1));
        assert!(!rt.world.playing);
    }

    #[test]
    fn verify_demo_projects_pass_quality_and_playtest() {
        let mut all_issues = Vec::new();
        for proj in ["demo_2d_lantern", "demo_3d_outpost"] {
            let project_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../projects/{proj}"));
            if !project_dir.is_dir() {
                continue;
            }
            let mut rt = EngineRuntime::new_headless();
            rt.open_project(&project_dir).unwrap();
            for scene in ["scenes/main.ron", "scenes/title.ron"] {
                assert!(rt.execute_tool("load_scene", &json!({ "path": scene }), None).ok);
                let val = rt.execute_tool("validate_project", &json!({}), None);
                let slop = rt.execute_tool("audit_slop", &json!({}), None);
                let scene_lay = rt.execute_tool("inspect_scene_layout", &json!({}), None);
                let ui_lay = rt.execute_tool("inspect_ui_layout", &json!({}), None);

                if val.result["error_count"] != json!(0) {
                    all_issues.push(format!("{proj}/{scene} validate: {}", val.result));
                }
                if slop.result["passed"] != json!(true)
                    || slop.result["warning_count"] != json!(0)
                {
                    all_issues.push(format!("{proj}/{scene} audit_slop: {}", slop.result));
                }
                if scene_lay.result["passed"] != json!(true) {
                    all_issues.push(format!("{proj}/{scene} scene_layout: {}", scene_lay.result));
                }
                if ui_lay.result["warnings"] != json!([]) {
                    all_issues.push(format!("{proj}/{scene} ui_layout: {}", ui_lay.result["warnings"]));
                }
            }

            let pt = if proj == "demo_2d_lantern" {
                rt.execute_tool(
                    "verify_playtest",
                    &json!({
                        "scene_path": "scenes/main.ron",
                        "phases": [
                            {
                                "name": "grounded_start",
                                "frames": 30,
                                "assertions": [
                                    { "type": "grounded_2d", "entity": "Player", "expected": true },
                                    { "type": "ui_layout_clean" }
                                ]
                            },
                            {
                                "name": "run_jump_collect_cell",
                                "steps": [
                                    { "keys_down": ["d"], "frames": 80 },
                                    { "keys_down": ["space"], "frames": 15 },
                                    { "keys_up": ["space"], "frames": 25 },
                                    { "keys_up": ["d"], "frames": 10 }
                                ],
                                "assertions": [
                                    { "type": "despawned", "entity": "PowerCell1" },
                                    { "type": "global_equals", "key": "cells_collected", "value": 1 },
                                    { "type": "ui_text", "entity": "CellsLabel", "equals": "CELLS  1 / 5" },
                                    { "type": "ui_layout_clean" }
                                ]
                            }
                        ]
                    }),
                    None,
                )
            } else {
                rt.execute_tool(
                    "verify_playtest",
                    &json!({
                        "scene_path": "scenes/main.ron",
                        "phases": [
                            {
                                "name": "cutscene_hides_hud",
                                "frames": 5,
                                "assertions": [
                                    { "type": "ui_visible", "entity": "RelayHudPanel", "expected": false }
                                ]
                            },
                            {
                                "name": "skip_cutscene_and_ground",
                                "steps": [
                                    { "keys_down": ["w"], "frames": 4 },
                                    { "keys_up": ["w"], "frames": 15 }
                                ],
                                "assertions": [
                                    { "type": "ui_visible", "entity": "RelayHudPanel", "expected": true },
                                    { "type": "grounded_3d", "entity": "Scout", "expected": true },
                                    { "type": "ui_layout_clean" }
                                ]
                            },
                            {
                                "name": "jump_and_move_forward",
                                "steps": [
                                    { "keys_down": ["space"], "frames": 2 },
                                    { "keys_up": ["space"], "frames": 80 },
                                    { "keys_down": ["w"], "frames": 25 },
                                    { "keys_up": ["w"], "frames": 2 }
                                ],
                                "assertions": [
                                    { "type": "peak_position", "entity": "Scout", "min_y": { "min": 0.5 }, "max_y": { "min": 1.6 } },
                                    { "type": "grounded_3d", "entity": "Scout", "expected": true },
                                    { "type": "position", "entity": "Scout", "z": { "max": 5.0 } }
                                ]
                            }
                        ]
                    }),
                    None,
                )
            };
            if !pt.ok || pt.result["passed"] != json!(true) {
                all_issues.push(format!("{proj} verify_playtest failed: {}", pt.result));
            }
            assert!(!rt.world.playing, "{proj} left playing=true after verify_playtest");
        }
        assert!(all_issues.is_empty(), "Demo quality issues:\n{}", all_issues.join("\n"));
    }
}
