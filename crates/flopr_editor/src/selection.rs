use crate::EditorApp;
use flopr_core::{EngineWorld, EntityMeta};
use std::collections::{BTreeSet, HashSet};

fn selected_roots(world: &EngineWorld, selected: &BTreeSet<u64>) -> Vec<u64> {
    let mut ancestors = HashSet::new();
    selected
        .iter()
        .copied()
        .filter(|&id| {
            if !world.id_to_entity.contains_key(&id) {
                return false;
            }
            ancestors.clear();
            let mut current = id;
            while let Some(parent) = world
                .id_to_entity
                .get(&current)
                .and_then(|entity| world.ecs.get::<&EntityMeta>(*entity).ok())
                .and_then(|meta| meta.parent)
                .filter(|id| world.id_to_entity.contains_key(id))
            {
                if selected.contains(&parent) || !ancestors.insert(parent) {
                    return false;
                }
                current = parent;
            }
            true
        })
        .collect()
}

fn retain_selection(world: &EngineWorld, ids: &mut BTreeSet<u64>, primary: &mut Option<u64>) {
    ids.retain(|id| world.id_to_entity.contains_key(id));
    if let Some(id) = primary.filter(|id| world.id_to_entity.contains_key(id)) {
        ids.insert(id);
    } else {
        *primary = ids.first().copied();
    }
}

impl EditorApp {
    pub(crate) fn retain_live_selection(&mut self) {
        retain_selection(
            &self.runtime.world,
            &mut self.selected_ids,
            &mut self.selected_id,
        );
    }

    pub(crate) fn selected_roots(&mut self) -> Vec<u64> {
        self.retain_live_selection();
        selected_roots(&self.runtime.world, &self.selected_ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::EntityData;

    #[test]
    fn nested_selection_duplicates_each_subtree_only_once() {
        let mut world = EngineWorld::new();
        for (id, parent) in [(1, None), (2, Some(1)), (3, Some(2)), (4, None)] {
            let mut item = EntityData::new_empty(id, "Item");
            item.parent = parent;
            world.spawn_from_data(item);
        }
        let selection = BTreeSet::from([1, 3, 4, 99]);
        let roots = selected_roots(&world, &selection);
        assert_eq!(roots, [1, 4]);
        for id in roots {
            world.duplicate_entity(id, [0.; 3]).unwrap();
        }
        assert_eq!(world.id_to_entity.len(), 8);
        let mut ids = selection;
        let mut primary = Some(3);
        world.despawn(1).unwrap();
        retain_selection(&world, &mut ids, &mut primary);
        assert_eq!(ids, BTreeSet::from([4]));
        assert_eq!(primary, Some(4));
        world.despawn(4).unwrap();
        retain_selection(&world, &mut ids, &mut primary);
        assert!(ids.is_empty() && primary.is_none());
    }
}
