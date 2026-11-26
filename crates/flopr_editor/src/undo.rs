use flopr_core::{EngineWorld, EntityData, SceneData, ViewMode};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq)]
struct SceneHeader {
    name: String,
    view_mode: ViewMode,
    ambient_color: [f32; 3],
    light_dir: [f32; 3],
}

impl SceneHeader {
    fn from_scene(scene: &SceneData) -> Self {
        Self {
            name: scene.name.clone(),
            view_mode: scene.view_mode,
            ambient_color: scene.ambient_color,
            light_dir: scene.light_dir,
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
        let snap = world.to_scene_data();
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
        self.redo_stack.push(redo_diff.clone());
        redo_diff.apply_to_world(world, true);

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
}
