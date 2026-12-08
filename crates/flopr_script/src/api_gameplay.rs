use crate::snapshot::ControllerSnapshot;
use crate::state::{GameplayMutation, SharedScriptFrame};
use flopr_core::{
    DialogueUiBinding, EngineWorld, Interactable, PlatformerController2D, QuestDef, QuestStatus,
    QuestStep, ThirdPersonController3D, TopDownController2D,
};
use rhai::{Array, Dynamic, Engine, Map};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn controller_snapshot_to_map(c: &ControllerSnapshot) -> Map {
    let mut m = Map::new();
    m.insert("enabled".into(), Dynamic::from(c.enabled));
    m.insert("grounded".into(), Dynamic::from(c.grounded));
    m.insert("facing_right".into(), Dynamic::from(c.facing_right));
    m.insert("just_jumped".into(), Dynamic::from(c.just_jumped));
    m.insert("just_landed".into(), Dynamic::from(c.just_landed));
    m.insert("dashing".into(), Dynamic::from(c.dashing));
    m.insert("camera_yaw_deg".into(), Dynamic::from(c.camera_yaw_deg as f64));
    m
}

fn quest_to_map(q: &QuestDef) -> Map {
    let mut m = Map::new();
    m.insert("id".into(), Dynamic::from(q.id.clone()));
    m.insert("title".into(), Dynamic::from(q.title.clone()));
    m.insert("description".into(), Dynamic::from(q.description.clone()));
    m.insert("status".into(), Dynamic::from(q.status.as_str().to_string()));
    m.insert("auto_complete".into(), Dynamic::from(q.auto_complete));
    let mut steps = Array::new();
    for s in &q.steps {
        let mut sm = Map::new();
        sm.insert("id".into(), Dynamic::from(s.id.clone()));
        sm.insert("description".into(), Dynamic::from(s.description.clone()));
        sm.insert("current".into(), Dynamic::from(s.current));
        sm.insert("target".into(), Dynamic::from(s.target));
        sm.insert("optional".into(), Dynamic::from(s.optional));
        sm.insert("completed".into(), Dynamic::from(s.completed));
        steps.push(Dynamic::from_map(sm));
    }
    m.insert("steps".into(), Dynamic::from_array(steps));
    m
}

fn resolve_id_from_name(frame: &SharedScriptFrame, name: &str) -> Option<u64> {
    frame.snapshot.get_by_name(name).map(|e| e.id)
}

pub(crate) fn register_api_gameplay(engine: &mut Engine, shared: Arc<Mutex<SharedScriptFrame>>) {
    let s = Arc::clone(&shared);
    engine.register_fn("set_controller_enabled", move |enabled: bool| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.gameplay_mutations
            .push(GameplayMutation::SetControllerEnabled(id, enabled));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_entity_controller_enabled", move |id: i64, enabled: bool| {
        if id > 0 {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::SetControllerEnabled(id as u64, enabled));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_controller_speed", move |speed: f64| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.gameplay_mutations
            .push(GameplayMutation::SetControllerSpeed(id, speed.max(0.0) as f32));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_entity_controller_speed", move |id: i64, speed: f64| {
        if id > 0 {
            s.lock().unwrap().gameplay_mutations.push(
                GameplayMutation::SetControllerSpeed(id as u64, speed.max(0.0) as f32),
            );
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_controller_state", move || -> Map {
        let f = s.lock().unwrap();
        f.snapshot
            .controllers
            .get(&f.self_id)
            .map(controller_snapshot_to_map)
            .unwrap_or_default()
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_entity_controller_state", move |id: i64| -> Map {
        if id <= 0 {
            return Map::new();
        }
        let f = s.lock().unwrap();
        f.snapshot
            .controllers
            .get(&(id as u64))
            .map(controller_snapshot_to_map)
            .unwrap_or_default()
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_camera_orbit_yaw", move |yaw_deg: f64| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.gameplay_mutations
            .push(GameplayMutation::SetCameraOrbitYaw(id, yaw_deg as f32));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_entity_camera_orbit_yaw", move |id: i64, yaw_deg: f64| {
        if id > 0 {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::SetCameraOrbitYaw(id as u64, yaw_deg as f32));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_active_interactable", move || -> Dynamic {
        let f = s.lock().unwrap();
        let Some(info) = f.snapshot.active_interactable.as_ref() else {
            return Dynamic::UNIT;
        };
        let mut m = Map::new();
        m.insert("id".into(), Dynamic::from(info.entity_id as i64));
        m.insert("name".into(), Dynamic::from(info.entity_name.clone()));
        m.insert("prompt".into(), Dynamic::from(info.prompt.clone()));
        m.insert("action".into(), Dynamic::from(info.action.clone()));
        m.insert("distance".into(), Dynamic::from(info.distance as f64));
        m.insert("x".into(), Dynamic::from(info.world_pos[0] as f64));
        m.insert("y".into(), Dynamic::from(info.world_pos[1] as f64));
        m.insert("z".into(), Dynamic::from(info.world_pos[2] as f64));
        Dynamic::from_map(m)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("interact_set_enabled", move |id: i64, enabled: bool| {
        if id > 0 {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::SetInteractableEnabled(id as u64, enabled));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("interact_set_enabled", move |name: &str, enabled: bool| {
        let mut f = s.lock().unwrap();
        if let Some(id) = resolve_id_from_name(&f, name) {
            f.gameplay_mutations
                .push(GameplayMutation::SetInteractableEnabled(id, enabled));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("interact_reset", move |id: i64| {
        if id > 0 {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::ResetInteractable(id as u64));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("interact_reset", move |name: &str| {
        let mut f = s.lock().unwrap();
        if let Some(id) = resolve_id_from_name(&f, name) {
            f.gameplay_mutations
                .push(GameplayMutation::ResetInteractable(id));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("interact_bind_ui", move |ui_name: &str| {
        let opt = (!ui_name.trim().is_empty()).then(|| ui_name.to_string());
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::BindInteractPromptUi(opt));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_start", move |id: i64| {
        if id > 0 {
            s.lock().unwrap().gameplay_mutations.push(GameplayMutation::DialogueStart {
                entity_id: id as u64,
                start_node: None,
            });
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_start", move |name: &str| {
        let mut f = s.lock().unwrap();
        if let Some(id) = resolve_id_from_name(&f, name) {
            f.gameplay_mutations.push(GameplayMutation::DialogueStart {
                entity_id: id,
                start_node: None,
            });
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_start_node", move |id: i64, node_id: &str| {
        if id > 0 {
            s.lock().unwrap().gameplay_mutations.push(GameplayMutation::DialogueStart {
                entity_id: id as u64,
                start_node: Some(node_id.to_string()),
            });
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_start_node", move |name: &str, node_id: &str| {
        let mut f = s.lock().unwrap();
        if let Some(id) = resolve_id_from_name(&f, name) {
            f.gameplay_mutations.push(GameplayMutation::DialogueStart {
                entity_id: id,
                start_node: Some(node_id.to_string()),
            });
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_advance", move || {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::DialogueAdvance);
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_choose", move |index: i64| {
        if index >= 0 {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::DialogueChoose(index as usize));
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_close", move || {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::DialogueClose);
    });

    let s = Arc::clone(&shared);
    engine.register_fn("is_dialogue_active", move || -> bool {
        s.lock().unwrap().snapshot.dialogue.active
    });

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_state", move || -> Map {
        let d = &s.lock().unwrap().snapshot.dialogue;
        let mut m = Map::new();
        m.insert("active".into(), Dynamic::from(d.active));
        m.insert("node_id".into(), Dynamic::from(d.node_id.clone()));
        m.insert("speaker".into(), Dynamic::from(d.speaker.clone()));
        m.insert("text".into(), Dynamic::from(d.text.clone()));
        m.insert("selected_choice".into(), Dynamic::from(d.selected_choice as i64));
        m.insert(
            "source_name".into(),
            Dynamic::from(d.source_entity_name.clone()),
        );
        m.insert(
            "source_id".into(),
            Dynamic::from(d.source_entity_id.map(|id| id as i64).unwrap_or(-1)),
        );
        let mut choices = Array::new();
        for (idx, txt) in &d.choices {
            let mut cm = Map::new();
            cm.insert("index".into(), Dynamic::from(*idx as i64));
            cm.insert("text".into(), Dynamic::from(txt.clone()));
            choices.push(Dynamic::from_map(cm));
        }
        m.insert("choices".into(), Dynamic::from_array(choices));
        m
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "dialogue_bind_ui",
        move |root: &str, speaker: &str, text: &str, choice_names: Array| {
            let opt = |v: &str| (!v.trim().is_empty()).then(|| v.to_string());
            let choices: Vec<String> = choice_names
                .into_iter()
                .filter_map(|d| d.into_string().ok())
                .filter(|v| !v.trim().is_empty())
                .collect();
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::DialogueBindUi(DialogueUiBinding {
                    root_ui: opt(root),
                    speaker_ui: opt(speaker),
                    text_ui: opt(text),
                    choice_uis: choices,
                }));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("dialogue_set_typewriter", move |chars_per_sec: f64| {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::DialogueSetTypewriter(
                chars_per_sec.max(0.0) as f32,
            ));
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "quest_register",
        move |id: &str, title: &str, description: &str, steps_arr: Array| {
            let mut steps = Vec::with_capacity(steps_arr.len());
            for item in steps_arr {
                if let Some(m) = item.read_lock::<Map>() {
                    let sid = m
                        .get("id")
                        .and_then(|v| v.clone().into_string().ok())
                        .unwrap_or_default();
                    let desc = m
                        .get("description")
                        .and_then(|v| v.clone().into_string().ok())
                        .unwrap_or_default();
                    let target = m.get("target").and_then(|v| v.as_int().ok()).unwrap_or(1);
                    let optional = m
                        .get("optional")
                        .and_then(|v| v.as_bool().ok())
                        .unwrap_or(false);
                    if !sid.is_empty() {
                        steps.push(QuestStep {
                            id: sid,
                            description: desc,
                            target: target.max(1),
                            current: 0,
                            optional,
                            completed: false,
                        });
                    }
                }
            }
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::QuestRegister(QuestDef {
                    id: id.to_string(),
                    title: title.to_string(),
                    description: description.to_string(),
                    status: QuestStatus::Inactive,
                    steps,
                    auto_complete: true,
                }));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("quest_start", move |id: &str| {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::QuestStart(id.to_string()));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_advance", move |quest_id: &str, step_id: &str| {
        s.lock().unwrap().gameplay_mutations.push(GameplayMutation::QuestAdvance(
            quest_id.to_string(),
            step_id.to_string(),
            1,
        ));
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "quest_advance",
        move |quest_id: &str, step_id: &str, amount: i64| {
            s.lock().unwrap().gameplay_mutations.push(GameplayMutation::QuestAdvance(
                quest_id.to_string(),
                step_id.to_string(),
                amount,
            ));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn(
        "quest_set_progress",
        move |quest_id: &str, step_id: &str, value: i64| {
            s.lock()
                .unwrap()
                .gameplay_mutations
                .push(GameplayMutation::QuestSetProgress(
                    quest_id.to_string(),
                    step_id.to_string(),
                    value,
                ));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("quest_complete", move |id: &str| {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::QuestComplete(id.to_string()));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_fail", move |id: &str| {
        s.lock()
            .unwrap()
            .gameplay_mutations
            .push(GameplayMutation::QuestFail(id.to_string()));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_status", move |id: &str| -> String {
        s.lock()
            .unwrap()
            .snapshot
            .quests
            .status(id)
            .unwrap_or(QuestStatus::Inactive)
            .as_str()
            .to_string()
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_is_active", move |id: &str| -> bool {
        s.lock().unwrap().snapshot.quests.status(id) == Some(QuestStatus::Active)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_is_completed", move |id: &str| -> bool {
        s.lock().unwrap().snapshot.quests.status(id) == Some(QuestStatus::Completed)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_get", move |id: &str| -> Dynamic {
        let f = s.lock().unwrap();
        match f.snapshot.quests.get(id) {
            Some(q) => Dynamic::from_map(quest_to_map(q)),
            None => Dynamic::UNIT,
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quests_list", move || -> Array {
        let f = s.lock().unwrap();
        f.snapshot
            .quests
            .quests
            .iter()
            .map(|q| Dynamic::from_map(quest_to_map(q)))
            .collect()
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quests_active", move || -> Array {
        let f = s.lock().unwrap();
        f.snapshot
            .quests
            .quests
            .iter()
            .filter(|q| q.status == QuestStatus::Active)
            .map(|q| Dynamic::from_map(quest_to_map(q)))
            .collect()
    });

    let s = Arc::clone(&shared);
    engine.register_fn("quest_summary_text", move || -> String {
        s.lock().unwrap().snapshot.quests.summary_text()
    });
}

pub(crate) fn apply_gameplay_mutation(world: &mut EngineWorld, cmd: GameplayMutation) {
    match cmd {
        GameplayMutation::SetControllerEnabled(id, enabled) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                if let Ok(mut c) = world.ecs.get::<&mut PlatformerController2D>(ent) {
                    c.enabled = enabled;
                }
                if let Ok(mut c) = world.ecs.get::<&mut TopDownController2D>(ent) {
                    c.enabled = enabled;
                }
                if let Ok(mut c) = world.ecs.get::<&mut ThirdPersonController3D>(ent) {
                    c.enabled = enabled;
                }
            }
        }
        GameplayMutation::SetControllerSpeed(id, speed) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                if let Ok(mut c) = world.ecs.get::<&mut PlatformerController2D>(ent) {
                    c.move_speed = speed;
                }
                if let Ok(mut c) = world.ecs.get::<&mut TopDownController2D>(ent) {
                    c.move_speed = speed;
                }
                if let Ok(mut c) = world.ecs.get::<&mut ThirdPersonController3D>(ent) {
                    c.move_speed = speed;
                }
            }
        }
        GameplayMutation::SetCameraOrbitYaw(id, yaw_deg) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut c) = world.ecs.get::<&mut ThirdPersonController3D>(ent)
            {
                c.camera_yaw_deg = yaw_deg;
                c.current_cam_yaw_deg = yaw_deg;
                c.cam_yaw_initialized = true;
            }
        }
        GameplayMutation::SetInteractableEnabled(id, enabled) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut inter) = world.ecs.get::<&mut Interactable>(ent)
            {
                inter.enabled = enabled;
            }
        }
        GameplayMutation::ResetInteractable(id) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut inter) = world.ecs.get::<&mut Interactable>(ent)
            {
                inter.triggered = false;
                inter.cooldown_timer = 0.0;
            }
        }
        GameplayMutation::BindInteractPromptUi(name) => {
            world.interact_prompt_ui = name;
        }
        GameplayMutation::DialogueStart {
            entity_id,
            start_node,
        } => {
            world.start_dialogue_from_entity(entity_id, start_node.as_deref());
        }
        GameplayMutation::DialogueAdvance => {
            world.dialogue_advance();
        }
        GameplayMutation::DialogueChoose(idx) => {
            world.dialogue_choose(idx);
        }
        GameplayMutation::DialogueClose => {
            world.dialogue_close();
        }
        GameplayMutation::DialogueBindUi(binding) => {
            world.dialogue.ui_binding = binding;
        }
        GameplayMutation::DialogueSetTypewriter(cps) => {
            world.dialogue.typewriter_speed = cps;
        }
        GameplayMutation::QuestRegister(def) => {
            world.quests.register(def);
        }
        GameplayMutation::QuestStart(id) => {
            world.quests.start(&id, &mut world.pending_events);
        }
        GameplayMutation::QuestAdvance(qid, sid, amt) => {
            world
                .quests
                .advance_step(&qid, &sid, amt, &mut world.pending_events);
        }
        GameplayMutation::QuestSetProgress(qid, sid, val) => {
            world
                .quests
                .set_step_progress(&qid, &sid, val, &mut world.pending_events);
        }
        GameplayMutation::QuestComplete(id) => {
            world.quests.complete(&id, &mut world.pending_events);
        }
        GameplayMutation::QuestFail(id) => {
            world.quests.fail(&id, &mut world.pending_events);
        }
    }
}

pub(crate) fn rhai_api_gameplay_reference() -> Value {
    json!({
        "controllers_and_narrative": [
            "set_controller_enabled(bool) / set_entity_controller_enabled(id, bool) / set_controller_speed(speed) / set_entity_controller_speed(id, speed)",
            "get_controller_state() / get_entity_controller_state(id) -> #{ enabled, grounded, facing_right, just_jumped, just_landed, dashing, camera_yaw_deg }",
            "set_camera_orbit_yaw(deg) / set_entity_camera_orbit_yaw(id, deg)",
            "get_active_interactable() -> #{ id, name, prompt, action, distance, x, y, z } | ()",
            "interact_set_enabled(id_or_name, bool) / interact_reset(id_or_name) / interact_bind_ui(ui_name)",
            "dialogue_start(id_or_name) / dialogue_start_node(id_or_name, node_id) / dialogue_advance() / dialogue_choose(idx) / dialogue_close()",
            "is_dialogue_active() -> bool / dialogue_state() -> #{ active, node_id, speaker, text, selected_choice, source_id, source_name, choices: [{ index, text }] }",
            "dialogue_bind_ui(root_ui, speaker_ui, text_ui, choice_ui_names_array) / dialogue_set_typewriter(chars_per_sec)",
            "quest_register(id, title, description, [#{ id, description, target, optional }]) / quest_start(id) / quest_advance(qid, sid[, amount]) / quest_set_progress(qid, sid, val)",
            "quest_complete(id) / quest_fail(id) / quest_status(id) / quest_is_active(id) / quest_is_completed(id) / quest_get(id) / quests_list() / quests_active() / quest_summary_text()"
        ]
    })
}

#[cfg(test)]
mod tests {
    use crate::ScriptHost;
    use flopr_core::{
        Dialogue, DialogueChoice, DialogueNode, EngineWorld, EntityData, Interactable,
        NarrativeEffect, Script, TopDownController2D,
    };
    use std::fs;

    #[test]
    fn rhai_controllers_interactable_dialogue_and_quests_work() {
        let dir = std::env::temp_dir().join("flopr_script_gameplay_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let src = r#"
fn on_start() {
    quest_register("q_main", "Main Quest", "Help village", [
        #{ id: "talk", description: "Talk to NPC", target: 1 },
        #{ id: "collect", description: "Collect herbs", target: 2 }
    ]);
    set_controller_speed(280.0);
}
fn on_update(dt) {
    let st = get_controller_state();
    set_global("ctrl_enabled", st.enabled);
    if get_active_interactable() != () {
        set_global("near_npc", get_active_interactable().name);
    }
    if is_dialogue_active() {
        set_global("dlg_node", dialogue_state().node_id);
    }
    set_global("q_status", quest_status("q_main"));
    set_global("q_summary", quest_summary_text());
}
fn on_event(name, data) {
    if name == "interact" {
        set_global("saw_interact", data);
    }
    if name == "quest_completed" {
        set_global("saw_q_done", data);
    }
    if name == "advance_step" {
        quest_advance("q_main", "collect", 2);
    }
}
"#;
        fs::write(dir.join("scripts/hero.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.tag = String::from("player");
        hero.topdown2d = Some(TopDownController2D::default());
        hero.script = Some(Script {
            path: String::from("scripts/hero.rhai"),
            params: Default::default(),
        });
        let hid = world.spawn_from_data(hero);

        let mut npc = EntityData::new_empty(0, "Guide");
        npc.transform.position = [20.0, 0.0, 0.0];
        npc.interactable = Some(Interactable::default());
        npc.dialogue = Some(Dialogue {
            start_node: String::from("s0"),
            auto_advance_input: true,
            nodes: vec![DialogueNode {
                id: String::from("s0"),
                speaker: String::from("Guide"),
                text: String::from("Ready?"),
                choices: vec![DialogueChoice {
                    text: String::from("Yes"),
                    next: None,
                    conditions: vec![],
                    effects: vec![
                        NarrativeEffect::StartQuest {
                            quest_id: String::from("q_main"),
                        },
                        NarrativeEffect::AdvanceQuest {
                            quest_id: String::from("q_main"),
                            step_id: String::from("talk"),
                            amount: 1,
                        },
                    ],
                }],
                ..Default::default()
            }],
        });
        world.spawn_from_data(npc);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(
            world.globals.get("near_npc"),
            Some(&flopr_core::ScriptValue::String(String::from("Guide")))
        );

        world.input.set_key_down("e", true);
        host.step_world(&mut world, 1.0 / 60.0);
        world.input.set_key_down("e", false);
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(
            world.globals.get("dlg_node"),
            Some(&flopr_core::ScriptValue::String(String::from("s0")))
        );

        world.input.set_key_down("e", true);
        host.step_world(&mut world, 1.0 / 60.0);
        world.input.set_key_down("e", false);
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(
            world.globals.get("q_status"),
            Some(&flopr_core::ScriptValue::String(String::from("active")))
        );

        world
            .pending_events
            .push((String::from("advance_step"), String::new()));
        host.step_world(&mut world, 1.0 / 60.0);
        host.step_world(&mut world, 1.0 / 60.0);
        assert_eq!(
            world.globals.get("q_status"),
            Some(&flopr_core::ScriptValue::String(String::from("completed")))
        );
        assert_eq!(
            world.globals.get("saw_q_done"),
            Some(&flopr_core::ScriptValue::String(String::from("q_main")))
        );
        let _ = hid;
        let _ = fs::remove_dir_all(&dir);
    }
}
