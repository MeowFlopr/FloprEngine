use super::{
    ActiveInteractableInfo, Dialogue, DialogueNode, DialogueSnapshot, Interactable, apply_effect,
    eval_condition,
};
use crate::components::{EntityMeta, UiElement, UiKind, ViewMode};
use crate::controllers::{
    PlatformerController2D, ThirdPersonController3D, TopDownController2D, input_just_pressed,
};
use crate::world::EngineWorld;
use std::collections::BTreeMap;

fn filtered_choice_indices(world: &EngineWorld, node: &DialogueNode) -> Vec<usize> {
    node.choices
        .iter()
        .enumerate()
        .filter(|(_, ch)| ch.conditions.iter().all(|c| eval_condition(world, c)))
        .map(|(idx, _)| idx)
        .collect()
}

fn enter_dialogue_node(world: &mut EngineWorld, start_id: Option<&str>) -> bool {
    let mut cursor = start_id.map(str::to_string);
    let mut hops = 0usize;
    while let Some(nid) = cursor {
        if hops >= 32 {
            break;
        }
        hops += 1;
        let Some(node) = world.dialogue.nodes.get(&nid).cloned() else {
            break;
        };
        if node.conditions.iter().all(|c| eval_condition(world, c)) {
            world.dialogue.current_node_id = Some(nid.clone());
            world.dialogue.selected_choice = 0;
            world.dialogue.typewriter_chars = 0.0;
            for eff in &node.effects {
                apply_effect(world, eff);
            }
            world
                .pending_events
                .push((String::from("dialogue_node"), nid));
            return true;
        }
        cursor = node.next;
    }
    world.dialogue_close();
    false
}

impl EngineWorld {
    pub fn start_dialogue_from_entity(
        &mut self,
        entity_id: u64,
        start_node_override: Option<&str>,
    ) -> bool {
        let Some(&ent) = self.id_to_entity.get(&entity_id) else {
            return false;
        };
        let Ok(dlg) = self.ecs.get::<&Dialogue>(ent).map(|d| (*d).clone()) else {
            return false;
        };
        if dlg.nodes.is_empty() {
            return false;
        }
        let source_name = self
            .ecs
            .get::<&EntityMeta>(ent)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let mut map = BTreeMap::new();
        for node in &dlg.nodes {
            map.insert(node.id.clone(), node.clone());
        }
        let start_id = start_node_override
            .map(str::to_string)
            .filter(|s| map.contains_key(s))
            .or_else(|| {
                (!dlg.start_node.is_empty() && map.contains_key(&dlg.start_node))
                    .then(|| dlg.start_node.clone())
            })
            .or_else(|| dlg.nodes.first().map(|n| n.id.clone()));
        let Some(entry_id) = start_id else {
            return false;
        };

        self.dialogue.active = true;
        self.dialogue.source_entity_id = Some(entity_id);
        self.dialogue.source_entity_name = source_name.clone();
        self.dialogue.nodes = map;
        self.dialogue.auto_advance_input = dlg.auto_advance_input;
        self.dialogue.just_started_this_tick = true;
        self.pending_events
            .push((String::from("dialogue_started"), source_name));
        enter_dialogue_node(self, Some(&entry_id))
    }

    pub fn dialogue_advance(&mut self) -> bool {
        if !self.dialogue.active {
            return false;
        }
        let Some(nid) = self.dialogue.current_node_id.clone() else {
            self.dialogue_close();
            return false;
        };
        let Some(node) = self.dialogue.nodes.get(&nid).cloned() else {
            self.dialogue_close();
            return false;
        };
        if self.dialogue.typewriter_speed > 0.0 {
            let total_chars = node.text.chars().count() as f32;
            if self.dialogue.typewriter_chars < total_chars - 0.5 {
                self.dialogue.typewriter_chars = total_chars;
                return true;
            }
        }
        let avail = filtered_choice_indices(self, &node);
        if !avail.is_empty() {
            let sel = self.dialogue.selected_choice.min(avail.len() - 1);
            return self.dialogue_choose(sel);
        }
        enter_dialogue_node(self, node.next.as_deref())
    }

    pub fn dialogue_choose(&mut self, visible_choice_idx: usize) -> bool {
        if !self.dialogue.active {
            return false;
        }
        let Some(nid) = self.dialogue.current_node_id.clone() else {
            self.dialogue_close();
            return false;
        };
        let Some(node) = self.dialogue.nodes.get(&nid).cloned() else {
            self.dialogue_close();
            return false;
        };
        let avail = filtered_choice_indices(self, &node);
        let Some(&actual_idx) = avail.get(visible_choice_idx) else {
            return false;
        };
        let choice = node.choices[actual_idx].clone();
        self.pending_events.push((
            String::from("dialogue_choice"),
            format!("{nid}:{visible_choice_idx}"),
        ));
        for eff in &choice.effects {
            apply_effect(self, eff);
        }
        enter_dialogue_node(self, choice.next.as_deref())
    }

    pub fn dialogue_close(&mut self) {
        if self.dialogue.active {
            let name = self.dialogue.source_entity_name.clone();
            self.dialogue.reset();
            self.pending_events
                .push((String::from("dialogue_ended"), name));
        }
    }

    pub fn dialogue_snapshot(&self) -> DialogueSnapshot {
        if !self.dialogue.active {
            return DialogueSnapshot::default();
        }
        let Some(nid) = self.dialogue.current_node_id.as_ref() else {
            return DialogueSnapshot::default();
        };
        let Some(node) = self.dialogue.nodes.get(nid) else {
            return DialogueSnapshot::default();
        };
        let choices: Vec<(usize, String)> = filtered_choice_indices(self, node)
            .into_iter()
            .enumerate()
            .map(|(vis_idx, actual_idx)| (vis_idx, node.choices[actual_idx].text.clone()))
            .collect();
        let selected_choice = if choices.is_empty() {
            0
        } else {
            self.dialogue.selected_choice.min(choices.len() - 1)
        };
        let visible_chars = if self.dialogue.typewriter_speed > 0.0 {
            let total = node.text.chars().count() as u32;
            let shown = (self.dialogue.typewriter_chars.floor().max(0.0) as u32).min(total);
            (shown < total).then_some(shown)
        } else {
            None
        };
        DialogueSnapshot {
            active: true,
            node_id: node.id.clone(),
            speaker: node.speaker.clone(),
            text: node.text.clone(),
            portrait: node.portrait.clone(),
            visible_chars,
            choices,
            selected_choice,
            source_entity_id: self.dialogue.source_entity_id,
            source_entity_name: self.dialogue.source_entity_name.clone(),
        }
    }
}

fn find_actor_world_pos(world: &EngineWorld, actor_tag: &str) -> Option<(u64, [f32; 3])> {
    let mut tagged: Option<u64> = None;
    let mut controller_fallback: Option<u64> = None;
    for (meta, p2, td2, tp3) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&PlatformerController2D>,
            Option<&TopDownController2D>,
            Option<&ThirdPersonController3D>,
        )>()
        .iter()
    {
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        if !actor_tag.is_empty() && meta.tag == actor_tag {
            tagged = Some(match tagged {
                Some(prev) => prev.min(meta.id),
                None => meta.id,
            });
        }
        if p2.is_some() || td2.is_some() || tp3.is_some() {
            controller_fallback = Some(match controller_fallback {
                Some(prev) => prev.min(meta.id),
                None => meta.id,
            });
        }
    }
    let id = tagged.or(controller_fallback)?;
    let wt = world.world_transform(id);
    Some((id, wt.position))
}

fn sync_narrative_ui(world: &mut EngineWorld) {
    if let Some(prompt_name) = world.interact_prompt_ui.clone() {
        if let Some(info) = world.active_interactable.clone() {
            world.set_ui_visible_by_name(&prompt_name, true);
            world.set_ui_text_by_name(&prompt_name, info.prompt);
        } else {
            world.set_ui_visible_by_name(&prompt_name, false);
        }
    }

    let binding = world.dialogue.ui_binding.clone();
    let snap = world.dialogue_snapshot();
    if let Some(root) = binding.root_ui.as_deref() {
        world.set_ui_visible_by_name(root, snap.active);
    }
    if !snap.active {
        for cname in &binding.choice_uis {
            world.set_ui_visible_by_name(cname, false);
        }
        return;
    }
    if let Some(speaker_ui) = binding.speaker_ui.as_deref() {
        world.set_ui_text_by_name(speaker_ui, snap.speaker);
    }
    if let Some(text_ui) = binding.text_ui.as_deref() {
        world.set_ui_text_by_name(text_ui, snap.text);
        world.set_ui_visible_chars_by_name(text_ui, snap.visible_chars);
    }
    for (idx, cname) in binding.choice_uis.iter().enumerate() {
        if let Some((_, ctext)) = snap.choices.get(idx) {
            world.set_ui_visible_by_name(cname, true);
            let is_label = world
                .find_id_by_name(cname)
                .and_then(|id| world.id_to_entity.get(&id).copied())
                .and_then(|ent| world.ecs.get::<&UiElement>(ent).ok())
                .is_some_and(|u| matches!(u.kind, UiKind::Label { .. }));
            let formatted = if is_label && idx == snap.selected_choice {
                format!("> {ctext}")
            } else {
                ctext.clone()
            };
            world.set_ui_text_by_name(cname, formatted);
        } else {
            world.set_ui_visible_by_name(cname, false);
        }
    }
}

pub(crate) fn step_narrative(world: &mut EngineWorld, dt: f32) {
    if world.dialogue.active {
        if world.dialogue.typewriter_speed > 0.0 {
            world.dialogue.typewriter_chars += world.dialogue.typewriter_speed * dt;
        }
        // Skip input on the tick immediately after starting so the interact key does not skip node 0.
        if world.dialogue.just_started_this_tick {
            world.dialogue.just_started_this_tick = false;
        } else {
            let mut clicked_choice: Option<usize> = None;
            for (idx, cname) in world.dialogue.ui_binding.choice_uis.iter().enumerate() {
                if world.clicked_ui_buttons.contains(cname) {
                    clicked_choice = Some(idx);
                    break;
                }
            }
            if let Some(choice_idx) = clicked_choice {
                world.dialogue_choose(choice_idx);
            } else if world.dialogue.auto_advance_input {
                let snap = world.dialogue_snapshot();
                let choice_count = snap.choices.len();
                let mut direct_choice: Option<usize> = None;
                for i in 0..choice_count.min(9) {
                    let key_str = (i + 1).to_string();
                    if world.input.is_key_just_pressed(&key_str) {
                        direct_choice = Some(i);
                        break;
                    }
                }
                if let Some(cidx) = direct_choice {
                    world.dialogue_choose(cidx);
                } else if choice_count > 1 && input_just_pressed(world, "move_up") {
                    world.dialogue.selected_choice = if snap.selected_choice == 0 {
                        choice_count - 1
                    } else {
                        snap.selected_choice - 1
                    };
                } else if choice_count > 1 && input_just_pressed(world, "move_down") {
                    world.dialogue.selected_choice = (snap.selected_choice + 1) % choice_count;
                } else if input_just_pressed(world, "action")
                    || world.input.is_key_just_pressed("space")
                {
                    world.dialogue_advance();
                } else if world.input.is_key_just_pressed("escape") {
                    world.dialogue_close();
                }
            }
        }
    }

    let interact_ids: Vec<u64> = world
        .ecs
        .query::<(&EntityMeta, &Interactable)>()
        .iter()
        .map(|(m, _)| m.id)
        .collect();
    for &id in &interact_ids {
        if let Some(&ent) = world.id_to_entity.get(&id)
            && let Ok(mut inter) = world.ecs.get::<&mut Interactable>(ent)
        {
            inter.cooldown_timer = (inter.cooldown_timer - dt).max(0.0);
            inter.in_range = false;
        }
    }

    if world.dialogue.active || world.cutscene.is_active() {
        world.active_interactable = None;
        sync_narrative_ui(world);
        return;
    }

    let mut best: Option<(f32, ActiveInteractableInfo, String, String, String, bool, f32, bool)> =
        None;
    for id in interact_ids {
        if !world.is_entity_active_in_hierarchy(id) {
            continue;
        }
        let Some(&ent) = world.id_to_entity.get(&id) else {
            continue;
        };
        let Ok(name) = world.ecs.get::<&EntityMeta>(ent).map(|m| m.name.clone()) else {
            continue;
        };
        let Ok(inter) = world.ecs.get::<&Interactable>(ent).map(|i| (*i).clone()) else {
            continue;
        };
        if !inter.enabled || (inter.one_shot && inter.triggered) {
            continue;
        }
        let Some((actor_id, actor_pos)) = find_actor_world_pos(world, &inter.actor_tag) else {
            continue;
        };
        if actor_id == id {
            continue;
        }
        let iwt = world.world_transform(id);
        let dist = match world.view_mode {
            ViewMode::Mode2D => {
                let dx = iwt.position[0] - actor_pos[0];
                let dy = iwt.position[1] - actor_pos[1];
                (dx * dx + dy * dy).sqrt()
            }
            ViewMode::Mode3D => {
                let dx = iwt.position[0] - actor_pos[0];
                let dy = iwt.position[1] - actor_pos[1];
                let dz = iwt.position[2] - actor_pos[2];
                (dx * dx + dy * dy + dz * dz).sqrt()
            }
        };
        let max_r = inter.effective_radius(world.view_mode);
        if dist <= max_r && best.as_ref().is_none_or(|b| dist < b.0) {
            let info = ActiveInteractableInfo {
                entity_id: id,
                entity_name: name.clone(),
                prompt: inter.prompt.clone(),
                action: inter.action.clone(),
                distance: dist,
                world_pos: iwt.position,
            };
            best = Some((
                dist,
                info,
                inter.event.clone(),
                inter.event_data.clone(),
                name,
                inter.one_shot,
                inter.cooldown,
                inter.auto_start_dialogue,
            ));
        }
    }

    if let Some((_, info, ev_name, ev_data, ent_name, one_shot, cooldown, auto_dlg)) = best {
        let target_id = info.entity_id;
        let action_name = info.action.clone();
        let mut triggered_now = false;
        if let Some(&ent) = world.id_to_entity.get(&target_id) {
            let pressed = input_just_pressed(world, &action_name);
            if let Ok(mut inter) = world.ecs.get::<&mut Interactable>(ent) {
                inter.in_range = true;
                let ready = inter.cooldown_timer <= 0.0;
                if ready && pressed {
                    inter.cooldown_timer = cooldown.max(0.0);
                    if one_shot {
                        inter.triggered = true;
                    }
                    triggered_now = true;
                }
            }
        }
        world.active_interactable = Some(info);
        if triggered_now {
            let payload = if ev_data.is_empty() { ent_name } else { ev_data };
            if !ev_name.is_empty() {
                world.pending_events.push((ev_name, payload));
            }
            if auto_dlg {
                world.start_dialogue_from_entity(target_id, None);
            }
        }
    } else {
        world.active_interactable = None;
    }

    sync_narrative_ui(world);
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::components::{EntityData, SceneData, UiAnchor, UiElement};
    use crate::controllers::{PlatformerController2D, TopDownController2D};

    #[test]
    fn interactable_dialogue_conditions_effects_and_ui_sync_work() {
        let mut world = EngineWorld::new();
        world
            .globals
            .insert(String::from("has_key"), ScriptValue::Bool(true));

        let mut root_ui = EntityData::new_empty(0, "DlgRoot");
        root_ui.ui = Some(UiElement {
            anchor: UiAnchor::BottomCenter,
            size: [500.0, 140.0],
            visible: false,
            ..Default::default()
        });
        world.spawn_from_data(root_ui);

        let mut spk_ui = EntityData::new_empty(0, "DlgSpeaker");
        spk_ui.ui = Some(UiElement::default());
        world.spawn_from_data(spk_ui);

        let mut txt_ui = EntityData::new_empty(0, "DlgText");
        txt_ui.ui = Some(UiElement::default());
        world.spawn_from_data(txt_ui);

        let mut ch0_ui = EntityData::new_empty(0, "DlgChoice0");
        ch0_ui.ui = Some(UiElement::default());
        world.spawn_from_data(ch0_ui);

        let mut prompt_ui = EntityData::new_empty(0, "InteractPrompt");
        prompt_ui.ui = Some(UiElement {
            visible: false,
            ..Default::default()
        });
        world.spawn_from_data(prompt_ui);

        world.interact_prompt_ui = Some(String::from("InteractPrompt"));
        world.dialogue.ui_binding = DialogueUiBinding {
            root_ui: Some(String::from("DlgRoot")),
            speaker_ui: Some(String::from("DlgSpeaker")),
            text_ui: Some(String::from("DlgText")),
            choice_uis: vec![String::from("DlgChoice0")],
        };

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.tag = String::from("player");
        hero.transform.position = [0.0, 0.0, 0.0];
        hero.topdown2d = Some(TopDownController2D::default());
        world.spawn_from_data(hero);

        let mut npc = EntityData::new_empty(0, "Elder");
        npc.transform.position = [32.0, 0.0, 0.0];
        npc.interactable = Some(Interactable {
            radius: 64.0,
            prompt: String::from("[E] Talk"),
            ..Default::default()
        });
        npc.dialogue = Some(Dialogue {
            start_node: String::from("n1"),
            auto_advance_input: true,
            nodes: vec![
                DialogueNode {
                    id: String::from("n1"),
                    speaker: String::from("Elder"),
                    text: String::from("Welcome!"),
                    choices: vec![
                        DialogueChoice {
                            text: String::from("Blocked"),
                            next: Some(String::from("n2")),
                            conditions: vec![NarrativeCondition::GlobalFlag {
                                key: String::from("has_key"),
                                expected: false,
                            }],
                            effects: vec![],
                        },
                        DialogueChoice {
                            text: String::from("Accept quest"),
                            next: Some(String::from("n2")),
                            conditions: vec![NarrativeCondition::GlobalFlag {
                                key: String::from("has_key"),
                                expected: true,
                            }],
                            effects: vec![
                                NarrativeEffect::StartQuest {
                                    quest_id: String::from("q1"),
                                },
                                NarrativeEffect::SetGlobal {
                                    key: String::from("accepted"),
                                    value: ScriptValue::Bool(true),
                                },
                            ],
                        },
                    ],
                    ..Default::default()
                },
                DialogueNode {
                    id: String::from("n2"),
                    speaker: String::from("Elder"),
                    text: String::from("Good luck."),
                    effects: vec![NarrativeEffect::EmitEvent {
                        name: String::from("elder_blessing"),
                        data: String::from("1"),
                    }],
                    ..Default::default()
                },
            ],
        });
        npc.quest_tracker = Some(QuestTracker {
            quests: vec![QuestDef {
                id: String::from("q1"),
                title: String::from("Find Relic"),
                description: String::new(),
                status: QuestStatus::Inactive,
                steps: vec![QuestStep {
                    id: String::from("collect"),
                    description: String::from("Collect shards"),
                    target: 2,
                    ..Default::default()
                }],
                auto_complete: true,
            }],
        });
        world.spawn_from_data(npc);

        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        assert!(world.active_interactable.is_some());
        assert_eq!(
            world.get_ui_value("InteractPrompt"),
            Some(ScriptValue::String(String::from("[E] Talk")))
        );

        world.input.set_key_down("e", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        world.input.set_key_down("e", false);
        assert!(world.dialogue.active);
        assert_eq!(world.dialogue_snapshot().node_id, "n1");
        assert_eq!(world.dialogue_snapshot().choices.len(), 1);
        assert_eq!(world.dialogue_snapshot().choices[0].1, "Accept quest");

        world.input.set_key_down("d", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        assert_eq!(
            world.get_entity_data(6).unwrap().velocity.unwrap().linear[0],
            0.0
        );
        world.input.set_key_down("d", false);

        world.input.set_key_down("e", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        world.input.set_key_down("e", false);
        assert_eq!(world.dialogue_snapshot().node_id, "n2");
        assert_eq!(world.quests.status("q1"), Some(QuestStatus::Active));
        assert_eq!(world.globals.get("accepted"), Some(&ScriptValue::Bool(true)));
        assert!(
            world
                .pending_events
                .contains(&(String::from("elder_blessing"), String::from("1")))
        );

        world.input.set_key_down("e", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        assert!(!world.dialogue.active);
        assert!(
            world
                .pending_events
                .iter()
                .any(|(n, _)| n == "dialogue_ended")
        );
    }

    #[test]
    fn quest_tracker_steps_auto_complete_and_ron_compat_work() {
        let mut world = EngineWorld::new();
        world.quests.register(QuestDef {
            id: String::from("hunt"),
            title: String::from("Slime Hunt"),
            description: String::new(),
            status: QuestStatus::Inactive,
            steps: vec![
                QuestStep {
                    id: String::from("slimes"),
                    description: String::from("Defeat slimes"),
                    target: 3,
                    ..Default::default()
                },
                QuestStep {
                    id: String::from("bonus"),
                    description: String::from("No damage"),
                    target: 1,
                    optional: true,
                    ..Default::default()
                },
            ],
            auto_complete: true,
        });
        assert!(world.quests.start("hunt", &mut world.pending_events));
        assert!(
            world
                .quests
                .advance_step("hunt", "slimes", 2, &mut world.pending_events)
        );
        assert_eq!(world.quests.status("hunt"), Some(QuestStatus::Active));
        assert!(world.quests.summary_text().contains("2/3"));
        assert!(
            world
                .quests
                .advance_step("hunt", "slimes", 2, &mut world.pending_events)
        );
        assert_eq!(world.quests.status("hunt"), Some(QuestStatus::Completed));
        assert!(
            world
                .pending_events
                .contains(&(String::from("quest_completed"), String::from("hunt")))
        );

        let legacy_ron = r#"(
    name: "Legacy",
    view_mode: Mode2D,
    ambient_color: (0.2, 0.2, 0.2),
    light_dir: (0.0, -1.0, 0.0),
    entities: [
        (
            id: 1,
            name: "OldNode",
            tag: "default",
            active: true,
            transform: (position: (0.0, 0.0, 0.0), rotation_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0)),
            sprite: None,
            mesh: None,
            velocity: None,
            collider2d: None,
            camera: None,
            script: None,
        ),
    ],
)"#;
        let legacy: SceneData = ron::from_str(legacy_ron).unwrap();
        assert_eq!(legacy.entities.len(), 1);
        assert!(legacy.entities[0].platformer2d.is_none());

        let mut full = EntityData::new_empty(0, "All");
        full.platformer2d = Some(PlatformerController2D::default());
        full.topdown2d = Some(TopDownController2D::default());
        full.interactable = Some(Interactable::default());
        full.dialogue = Some(Dialogue::default());
        full.quest_tracker = Some(world.quests.clone());
        let id = world.spawn_from_data(full);
        let round =
            ron::from_str::<SceneData>(&ron::to_string(&world.to_scene_data()).unwrap()).unwrap();
        let restored = round.entities.into_iter().find(|e| e.id == id).unwrap();
        assert!(restored.platformer2d.is_some());
        assert!(restored.topdown2d.is_some());
        assert!(restored.interactable.is_some());
        assert!(restored.dialogue.is_some());
        assert!(restored.quest_tracker.is_some());
    }
}
