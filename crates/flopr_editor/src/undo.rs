use flopr_core::{
    DialogueUiBinding, EngineWorld, EntityData, Environment3D, PostProcessSettings, SceneData,
    ViewMode,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq)]
struct SceneHeader {
    name: String,
    view_mode: ViewMode,
    ambient_color: [f32; 3],
    light_dir: [f32; 3],
    light2d_ambient: Option<[f32; 4]>,
    post_process: PostProcessSettings,
    env3d: Environment3D,
    dialogue_ui: Option<DialogueUiBinding>,
    interact_prompt_ui: Option<String>,
}

impl SceneHeader {
    fn from_scene(scene: &SceneData) -> Self {
        Self {
            name: scene.name.clone(),
            view_mode: scene.view_mode,
            ambient_color: scene.ambient_color,
            light_dir: scene.light_dir,
            light2d_ambient: scene.light2d_ambient,
            post_process: scene.post_process,
            env3d: scene.env3d.clone(),
            dialogue_ui: scene.dialogue_ui.clone(),
            interact_prompt_ui: scene.interact_prompt_ui.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SceneDiff {
    prev_header: SceneHeader,
    next_header: SceneHeader,
    entity_changes: Vec<(Option<EntityData>, Option<EntityData>)>,
}

impl SceneDiff {
    fn compute(before: &SceneData, after: &SceneData) -> Self {
        let mut before_map: BTreeMap<u64, &EntityData> = BTreeMap::new();
        for e in &before.entities {
            before_map.insert(e.id, e);
        }
        let mut after_map: BTreeMap<u64, &EntityData> = BTreeMap::new();
        for e in &after.entities {
            after_map.insert(e.id, e);
        }

        let mut entity_changes = Vec::new();
        for (&id, &b) in &before_map {
            match after_map.get(&id) {
                Some(&a) => {
                    if a != b {
                        entity_changes.push((Some(b.clone()), Some(a.clone())));
                    }
                }
                None => {
                    entity_changes.push((Some(b.clone()), None));
                }
            }
        }
        for (&id, &a) in &after_map {
            if !before_map.contains_key(&id) {
                entity_changes.push((None, Some(a.clone())));
            }
        }

        Self {
            prev_header: SceneHeader::from_scene(before),
            next_header: SceneHeader::from_scene(after),
            entity_changes,
        }
    }

    fn apply_to_scene(&self, scene: &mut SceneData, reverse: bool) {
        let header = if reverse {
            &self.prev_header
        } else {
            &self.next_header
        };
        scene.name = header.name.clone();
        scene.view_mode = header.view_mode;
        scene.ambient_color = header.ambient_color;
        scene.light_dir = header.light_dir;
        scene.light2d_ambient = header.light2d_ambient;
        scene.post_process = header.post_process;
        scene.env3d.clone_from(&header.env3d);
        scene.dialogue_ui.clone_from(&header.dialogue_ui);
        scene.interact_prompt_ui.clone_from(&header.interact_prompt_ui);

        let mut map: BTreeMap<u64, EntityData> = scene
            .entities
            .drain(..)
            .map(|e| (e.id, e))
            .collect();
        for (before, after) in &self.entity_changes {
            let (old_opt, new_opt) = if reverse {
                (after, before)
            } else {
                (before, after)
            };
            match (old_opt, new_opt) {
                (_, Some(target)) => {
                    map.insert(target.id, target.clone());
                }
                (Some(old), None) => {
                    map.remove(&old.id);
                }
                (None, None) => {}
            }
        }
        scene.entities = map.into_values().collect();
    }

    fn apply_to_world(&self, world: &mut EngineWorld, reverse: bool) {
        let header = if reverse {
            &self.prev_header
        } else {
            &self.next_header
        };
        world.scene_name = header.name.clone();
        world.view_mode = header.view_mode;
        world.ambient_color = header.ambient_color;
        world.light_dir = header.light_dir;
        world.light2d_ambient = header.light2d_ambient;
        world.post_process = header.post_process;
        world.env3d.clone_from(&header.env3d);
        world.dialogue.ui_binding = header.dialogue_ui.clone().unwrap_or_default();
        world.interact_prompt_ui.clone_from(&header.interact_prompt_ui);

        let mut to_remove = Vec::new();
        for (before, after) in &self.entity_changes {
            let (old_opt, new_opt) = if reverse {
                (after, before)
            } else {
                (before, after)
            };
            match (old_opt, new_opt) {
                (Some(_), Some(target)) => {
                    if world.update_entity_data(target.clone()).is_err() {
                        world.spawn_from_data(target.clone());
                    }
                }
                (None, Some(target)) => {
                    world.spawn_from_data(target.clone());
                }
                (Some(old), None) => {
                    to_remove.push(old.id);
                }
                (None, None) => {}
            }
        }

        let mut removed_set: HashMap<u64, ()> = HashMap::new();
        for id in to_remove {
            if !removed_set.contains_key(&id) {
                let _ = world.despawn(id);
                removed_set.insert(id, ());
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct UndoHistory {
    checkpoint: Option<SceneData>,
    undo_stack: Vec<SceneDiff>,
    redo_stack: Vec<SceneDiff>,
}

impl UndoHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.checkpoint = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        self.checkpoint.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn push_before_edit(&mut self, world: &EngineWorld) {
        self.commit_before_edit(world.to_scene_data());
    }

    pub(crate) fn commit_before_edit(&mut self, snap: SceneData) {
        if let Some(prev) = self.checkpoint.take() {
            self.undo_stack.push(SceneDiff::compute(&prev, &snap));
            if self.undo_stack.len() > 50 {
                self.undo_stack.remove(0);
            }
        }
        self.checkpoint = Some(snap);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, world: &mut EngineWorld) -> bool {
        let Some(cp) = self.checkpoint.as_mut() else {
            return false;
        };
        let current = world.to_scene_data();
        let redo_diff = SceneDiff::compute(cp, &current);
        redo_diff.apply_to_world(world, true);
        self.redo_stack.push(redo_diff);

        if let Some(prev_diff) = self.undo_stack.pop() {
            prev_diff.apply_to_scene(cp, true);
        } else {
            self.checkpoint = None;
        }
        true
    }

    pub fn redo(&mut self, world: &mut EngineWorld) -> bool {
        let Some(redo_diff) = self.redo_stack.pop() else {
            return false;
        };
        let before = world.to_scene_data();
        if let Some(prev_cp) = self.checkpoint.take() {
            self.undo_stack.push(SceneDiff::compute(&prev_cp, &before));
            if self.undo_stack.len() > 50 {
                self.undo_stack.remove(0);
            }
        }
        self.checkpoint = Some(before);
        redo_diff.apply_to_world(world, false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::Sprite2D;

    #[test]
    fn history_preserves_lighting_post_process_and_ui_across_multiple_edits() {
        let mut world = EngineWorld::new();
        let initial = world.to_scene_data();
        let mut history = UndoHistory::new();
        history.push_before_edit(&world);
        world.light2d_ambient = Some([0.1, 0.2, 0.3, 0.4]);
        world.post_process.bloom_intensity = 0.4;
        world.env3d.sun_intensity = 7.5;
        world.dialogue.ui_binding.root_ui = Some("DialogueRoot".into());
        world.interact_prompt_ui = Some("ActionHint".into());
        let edited = world.to_scene_data();
        history.push_before_edit(&world);
        world.post_process.bloom_intensity = 0.9;
        world.env3d.sun_intensity = 3.0;
        world.dialogue.ui_binding = DialogueUiBinding::default();
        let final_state = world.to_scene_data();
        assert!(history.undo(&mut world));
        assert_eq!(world.to_scene_data(), edited);
        assert!(history.undo(&mut world));
        assert_eq!(world.to_scene_data(), initial);
        assert!(history.redo(&mut world));
        assert_eq!(world.to_scene_data(), edited);
        assert!(history.redo(&mut world));
        assert_eq!(world.to_scene_data(), final_state);
    }

    #[test]
    fn diff_undo_redo_applies_only_changed_entities() {
        let mut world = EngineWorld::new();
        let id1 = world.spawn_from_data(EntityData::new_empty(0, "StaticOne"));
        let mut actor = EntityData::new_empty(0, "Actor");
        actor.sprite = Some(Sprite2D::default());
        let id2 = world.spawn_from_data(actor);

        let mut hist = UndoHistory::new();
        assert!(!hist.can_undo());
        assert!(!hist.can_redo());

        hist.push_before_edit(&world);
        world.set_entity_position_2d(id2, [100.0, 50.0]);
        assert!(hist.can_undo());

        hist.push_before_edit(&world);
        let id3 = world.spawn_from_data(EntityData::new_empty(0, "TempSpawn"));

        assert_eq!(hist.undo_stack.len(), 1);
        assert_eq!(hist.undo_stack[0].entity_changes.len(), 1);

        assert!(hist.undo(&mut world));
        assert!(world.get_entity_data(id3).is_none());
        assert!(world.get_entity_data(id1).is_some());
        assert!((world.get_entity_data(id2).unwrap().transform.position[0] - 100.0).abs() < 0.01);
        assert!(hist.can_redo());

        assert!(hist.undo(&mut world));
        assert!((world.get_entity_data(id2).unwrap().transform.position[0] - 0.0).abs() < 0.01);
        assert!(!hist.can_undo());
        assert!(hist.can_redo());

        assert!(hist.redo(&mut world));
        assert!((world.get_entity_data(id2).unwrap().transform.position[0] - 100.0).abs() < 0.01);
        assert!(hist.can_undo());

        assert!(hist.redo(&mut world));
        assert!(world.get_entity_data(id3).is_some());
        assert!(!hist.can_redo());
    }

    #[test]
    fn material3d_scene_history_and_save_preserve_slots() {
        use flopr_core::{Material3D, MaterialMergeMode3D, MaterialSlotOverride3D, apply_surface_preset};
        fn materials(scene: SceneData) -> BTreeMap<u64, Option<Material3D>> {
            scene.entities.into_iter().map(|e| (e.id, e.material3d)).collect()
        }
        let mut world = EngineWorld::new();
        if let Some(path) = std::env::var_os("FLOPR_TEST_MATERIAL_SCENE") {
            let raw = std::fs::read_to_string(&path).unwrap();
            world.load_scene_file(path).unwrap();
            assert_eq!(materials(ron::from_str(&raw).unwrap()), materials(world.to_scene_data()));
        } else {
            let mut entity = EntityData::new_empty(0, "Surface");
            let mut mat = Material3D::default();
            apply_surface_preset(&mut mat, "ceramic_tile_dry", None, Some(93), None).unwrap();
            entity.material3d = Some(mat);
            world.spawn_from_data(entity);
        }
        let original = materials(world.to_scene_data());
        let ids: Vec<_> = original.iter().filter_map(|(&id, m)| {
            m.as_ref()?.surface_preset.as_ref().map(|_| id)
        }).collect();
        eprintln!("{} entities, {} surface assignments", original.len(), ids.len());
        let mut history = UndoHistory::new();
        history.push_before_edit(&world);
        let mut entity = world.get_entity_data(ids[0]).unwrap();
        let mut slot = Material3D {
            merge_mode: MaterialMergeMode3D::Override, ..Default::default()
        };
        apply_surface_preset(&mut slot, "concrete", Some(0.), Some(0), None).unwrap();
        entity.material3d.as_mut().unwrap().slot_overrides.push(MaterialSlotOverride3D {
            slot_index: Some(0), slot_name: None, mode: slot.merge_mode, material: slot,
        });
        world.update_entity_data(entity).unwrap();
        let edited = materials(world.to_scene_data());
        assert_ne!(edited, original);
        let path = std::env::temp_dir().join(format!("flopr_undo_material_{}.ron", std::process::id()));
        for (redo, expected) in [(false, &original), (true, &edited)] {
            assert!(if redo { history.redo(&mut world) } else { history.undo(&mut world) });
            assert_eq!(&materials(world.to_scene_data()), expected);
            world.save_scene_file(Some(&path)).unwrap();
            let mut reopened = EngineWorld::new();
            reopened.load_scene_file(&path).unwrap();
            assert_eq!(&materials(reopened.to_scene_data()), expected);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn material3d_undo_redo_and_reset_roundtrip() {
        use flopr_core::{Material3D, MaterialField3D, MaterialMergeMode3D};
        use std::collections::BTreeSet;

        let mut world = EngineWorld::new();
        let ent = EntityData::new_empty(0, "AssetProp");
        let id = world.spawn_from_data(ent);
        let mut hist = UndoHistory::new();

        hist.push_before_edit(&world);
        let mut d1 = world.get_entity_data(id).unwrap();
        d1.material3d = Some(Material3D {
            merge_mode: MaterialMergeMode3D::Tint,
            base_color: [0.99, 1.0, 1.0, 1.0],
            set_fields: BTreeSet::from([MaterialField3D::BaseColor]),
            ..Default::default()
        });
        world.update_entity_data(d1).unwrap();

        hist.push_before_edit(&world);
        let mut d2 = world.get_entity_data(id).unwrap();
        d2.material3d = None;
        world.update_entity_data(d2).unwrap();
        assert!(world.get_entity_data(id).unwrap().material3d.is_none());

        assert!(hist.undo(&mut world));
        assert_eq!(
            world
                .get_entity_data(id)
                .unwrap()
                .material3d
                .unwrap()
                .merge_mode,
            MaterialMergeMode3D::Tint
        );
        assert!(hist.undo(&mut world));
        assert!(world.get_entity_data(id).unwrap().material3d.is_none());

        assert!(hist.redo(&mut world));
        assert!(world.get_entity_data(id).unwrap().material3d.is_some());
    }
}
