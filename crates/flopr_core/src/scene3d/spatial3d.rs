use crate::components::{EntityMeta, Mesh3D, MeshKind, Transform};
use crate::scene3d::gltf_io::parse_gltf_bytes;
use crate::scene3d::primitives3d::build_primitive;
use crate::scene3d::skeleton::{NodePoseRest3D, evaluate_node_matrices};
use crate::world::EngineWorld;
use flopr_physics3d::{BodyType3D, Collider3D, ColliderShape3D, RigidBody3D};
use glam::{Mat4, Vec3};
use std::collections::HashSet;

pub fn primitive_local_aabb(kind: MeshKind) -> ([f32; 3], [f32; 3]) {
    let m = build_primitive(kind);
    (m.aabb_min, m.aabb_max)
}

pub fn transform_aabb_world(
    world_mat: Mat4,
    local_min: [f32; 3],
    local_max: [f32; 3],
) -> ([f32; 3], [f32; 3]) {
    let xs = [local_min[0], local_max[0]];
    let ys = [local_min[1], local_max[1]];
    let zs = [local_min[2], local_max[2]];
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &x in &xs {
        for &y in &ys {
            for &z in &zs {
                let p = world_mat.transform_point3(Vec3::new(x, y, z));
                bmin = bmin.min(p);
                bmax = bmax.max(p);
            }
        }
    }
    if !bmin.is_finite() || !bmax.is_finite() {
        return ([0.0; 3], [0.0; 3]);
    }
    (bmin.to_array(), bmax.to_array())
}

pub fn asset_local_aabb(
    world: &EngineWorld,
    asset_path: &str,
    submesh: u32,
) -> Option<([f32; 3], [f32; 3])> {
    let bytes = world.read_project_bytes(asset_path).ok()?;
    let asset = parse_gltf_bytes(&bytes, None).ok()?;
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    if !asset.nodes.is_empty() {
        let rest: Vec<NodePoseRest3D> = asset
            .nodes
            .iter()
            .map(|n| NodePoseRest3D {
                parent: n.parent,
                translation: n.translation,
                rotation: n.rotation,
                scale: n.scale,
            })
            .collect();
        let mats = evaluate_node_matrices(&rest, &[], None);
        for (idx, nd) in asset.nodes.iter().enumerate() {
            if let Some(mi) = nd.mesh_index
                && let Some(mesh) = asset.meshes.get(mi)
            {
                let m = mats.get(idx).copied().unwrap_or(Mat4::IDENTITY);
                for prim in &mesh.primitives {
                    if prim.mesh.vertices.is_empty() {
                        continue;
                    }
                    let (wmin, wmax) =
                        transform_aabb_world(m, prim.mesh.aabb_min, prim.mesh.aabb_max);
                    bmin = bmin.min(Vec3::from_array(wmin));
                    bmax = bmax.max(Vec3::from_array(wmax));
                }
            }
        }
    }

    if !bmin.is_finite() {
        if let Some(mesh) = asset
            .meshes
            .get(submesh as usize)
            .or_else(|| asset.meshes.first())
        {
            for prim in &mesh.primitives {
                if prim.mesh.vertices.is_empty() {
                    continue;
                }
                bmin = bmin.min(Vec3::from_array(prim.mesh.aabb_min));
                bmax = bmax.max(Vec3::from_array(prim.mesh.aabb_max));
            }
        }
    }

    if !bmin.is_finite() || !bmax.is_finite() {
        None
    } else {
        Some((bmin.to_array(), bmax.to_array()))
    }
}

pub fn entity_mesh_local_aabb(world: &EngineWorld, mesh: &Mesh3D) -> ([f32; 3], [f32; 3]) {
    if mesh.kind == MeshKind::Asset {
        mesh.asset_path
            .as_deref()
            .and_then(|ap| asset_local_aabb(world, ap, mesh.submesh))
            .unwrap_or(([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]))
    } else {
        primitive_local_aabb(mesh.kind)
    }
}

pub fn collider3d_local_aabb(
    col: &Collider3D,
    mesh_opt: Option<&Mesh3D>,
    world: &EngineWorld,
) -> ([f32; 3], [f32; 3]) {
    let (lmin, lmax) = match &col.shape {
        ColliderShape3D::Box { half_extents } => (
            [
                -half_extents[0].abs(),
                -half_extents[1].abs(),
                -half_extents[2].abs(),
            ],
            [
                half_extents[0].abs(),
                half_extents[1].abs(),
                half_extents[2].abs(),
            ],
        ),
        ColliderShape3D::Sphere { radius } => {
            let r = radius.abs();
            ([-r, -r, -r], [r, r, r])
        }
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => {
            let r = radius.abs();
            let hy = r + half_height.abs();
            ([-r, -hy, -r], [r, hy, r])
        }
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => {
            let r = radius.abs();
            let hy = half_height.abs();
            ([-r, -hy, -r], [r, hy, r])
        }
        ColliderShape3D::TriMesh => mesh_opt
            .map(|m| entity_mesh_local_aabb(world, m))
            .unwrap_or(([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5])),
        ColliderShape3D::ConvexHull(_) | ColliderShape3D::Compound(_) => {
            let aabb = flopr_physics3d::shapes::shape_world_aabb(
                &col.shape,
                glam::Vec3::ZERO,
                glam::Quat::IDENTITY,
                0,
            );
            (aabb.min.to_array(), aabb.max.to_array())
        }
    };
    let off = col.offset;
    (
        [lmin[0] + off[0], lmin[1] + off[1], lmin[2] + off[2]],
        [lmax[0] + off[0], lmax[1] + off[1], lmax[2] + off[2]],
    )
}

pub fn fit_collider3d_to_aabb(
    local_min: [f32; 3],
    local_max: [f32; 3],
    shape_kind: &str,
    mut base: Collider3D,
) -> Collider3D {
    let lmin = Vec3::from_array(local_min);
    let lmax = Vec3::from_array(local_max);
    let center = (lmin + lmax) * 0.5;
    let half = ((lmax - lmin) * 0.5).max(Vec3::splat(0.02));
    match shape_kind.trim().to_ascii_lowercase().as_str() {
        "sphere" => {
            base.shape = ColliderShape3D::Sphere {
                radius: half.max_element().max(0.02),
            };
            base.offset = center.to_array();
        }
        "cylinder" => {
            base.shape = ColliderShape3D::Cylinder {
                radius: half.x.max(half.z).max(0.02),
                half_height: half.y.max(0.02),
            };
            base.offset = center.to_array();
        }
        "capsule" => {
            let r = half.x.max(half.z).max(0.02);
            base.shape = ColliderShape3D::Capsule {
                radius: r,
                half_height: (half.y - r).max(0.02),
            };
            base.offset = center.to_array();
        }
        "trimesh" => {
            base.shape = ColliderShape3D::TriMesh;
            base.offset = [0.0, 0.0, 0.0];
        }
        _ => {
            base.shape = ColliderShape3D::Box {
                half_extents: half.to_array(),
            };
            base.offset = center.to_array();
        }
    }
    base
}

impl EngineWorld {
    pub fn entity_world_aabb_3d(&self, id: u64) -> Option<([f32; 3], [f32; 3])> {
        let &ent = self.id_to_entity.get(&id)?;
        let (lmin, lmax) = if let Ok(mesh) = self.ecs.get::<&Mesh3D>(ent) {
            entity_mesh_local_aabb(self, &mesh)
        } else if let Ok(ter) = self.ecs.get::<&crate::scene3d::Terrain3D>(ent) {
            ter.local_aabb()
        } else if let Ok(col) = self.ecs.get::<&Collider3D>(ent) {
            collider3d_local_aabb(&col, None, self)
        } else {
            return None;
        };
        Some(transform_aabb_world(self.world_matrix(id), lmin, lmax))
    }

    pub fn fit_entity_collider3d_to_mesh(
        &mut self,
        id: u64,
        shape_kind: Option<&str>,
    ) -> Option<Collider3D> {
        let &ent = self.id_to_entity.get(&id)?;
        let mesh = (*self.ecs.get::<&Mesh3D>(ent).ok()?).clone();
        let (lmin, lmax) = entity_mesh_local_aabb(self, &mesh);
        let existing = self.ecs.get::<&Collider3D>(ent).ok().map(|c| (*c).clone());
        let kind_owned;
        let kind = match shape_kind {
            Some(k) => k,
            None => {
                kind_owned = match existing.as_ref().map(|c| &c.shape) {
                    Some(ColliderShape3D::Sphere { .. }) => "sphere",
                    Some(ColliderShape3D::Cylinder { .. }) => "cylinder",
                    Some(ColliderShape3D::Capsule { .. }) => "capsule",
                    Some(ColliderShape3D::TriMesh) => "trimesh",
                    _ => "box",
                };
                kind_owned
            }
        };
        let default_base = || {
            let has_non_static_rb = self
                .ecs
                .get::<&RigidBody3D>(ent)
                .ok()
                .is_some_and(|rb| rb.body_type != BodyType3D::Static);
            Collider3D {
                is_static: !has_non_static_rb,
                ..Collider3D::default()
            }
        };
        let fitted = fit_collider3d_to_aabb(
            lmin,
            lmax,
            kind,
            existing.unwrap_or_else(default_base),
        );
        let _ = self.ecs.insert_one(ent, fitted.clone());
        Some(fitted)
    }

    pub fn collect_subtree_ids(&self, root_id: u64) -> HashSet<u64> {
        let mut out = HashSet::new();
        let mut stack = vec![root_id];
        while let Some(cur) = stack.pop() {
            if out.insert(cur) {
                for ch in self.children_of(Some(cur)) {
                    stack.push(ch);
                }
            }
        }
        out
    }

    pub fn snap_entity_to_surface_3d(&mut self, id: u64, surface_offset: f32) -> Option<f32> {
        let &ent = self.id_to_entity.get(&id)?;
        let (wmin, wmax) = self
            .entity_world_aabb_3d(id)
            .unwrap_or_else(|| {
                let wt = self.world_transform(id);
                (wt.position, wt.position)
            });
        let cx = (wmin[0] + wmax[0]) * 0.5;
        let cz = (wmin[2] + wmax[2]) * 0.5;
        let start_y = wmax[1] + 0.05;
        let ignore = self.collect_subtree_ids(id);
        let surface_y = self
            .raycast_static_surface_3d(cx, start_y, cz, &ignore)
            .unwrap_or(0.0);
        let target_min_y = surface_y + surface_offset;
        let delta_y = target_min_y - wmin[1];
        let wt = self.world_transform(id);
        let new_world_y = wt.position[1] + delta_y;
        let new_local_pos = if let Ok(meta) = self.ecs.get::<&EntityMeta>(ent)
            && let Some(pid) = meta.parent
        {
            let target_wpos = Vec3::new(wt.position[0], new_world_y, wt.position[2]);
            self.world_matrix(pid)
                .inverse()
                .transform_point3(target_wpos)
                .to_array()
        } else {
            let local_tr = self
                .ecs
                .get::<&Transform>(ent)
                .map(|t| *t)
                .unwrap_or_default();
            [local_tr.position[0], new_world_y, local_tr.position[2]]
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
            tr.position = new_local_pos;
        }
        Some(new_world_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::EntityData;
    use flopr_physics3d::ColliderShape3D;

    #[test]
    fn primitive_aabb_fit_collider_and_surface_snap_work() {
        let mut world = EngineWorld::new();

        let mut platform = EntityData::new_empty(0, "Platform");
        platform.transform.position = [0.0, 2.0, 0.0];
        platform.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        platform.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [4.0, 0.5, 4.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(platform);

        let mut prop = EntityData::new_empty(0, "Barrel");
        prop.transform.position = [1.0, 8.0, 0.5];
        prop.transform.scale = [1.0, 2.0, 1.0];
        prop.mesh = Some(Mesh3D {
            kind: MeshKind::Cylinder,
            ..Default::default()
        });
        world.spawn_from_data(prop);
        let prop_id = world.find_id_by_name("Barrel").unwrap();

        let fitted = world
            .fit_entity_collider3d_to_mesh(prop_id, Some("cylinder"))
            .expect("fit collider");
        assert!(matches!(fitted.shape, ColliderShape3D::Cylinder { .. }));

        let new_y = world
            .snap_entity_to_surface_3d(prop_id, 0.0)
            .expect("snap to platform");
        assert!((new_y - 3.5).abs() < 1e-3, "new_y={new_y}");
        let (wmin, _) = world.entity_world_aabb_3d(prop_id).unwrap();
        assert!((wmin[1] - 2.5).abs() < 1e-3, "bottom_y={}", wmin[1]);

        let mut ground_prop = EntityData::new_empty(0, "Rock");
        ground_prop.transform.position = [20.0, 5.0, 20.0];
        ground_prop.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        let rock_id = world.spawn_from_data(ground_prop);
        world.snap_entity_to_surface_3d(rock_id, 0.1).unwrap();
        let (rmin, _) = world.entity_world_aabb_3d(rock_id).unwrap();
        assert!((rmin[1] - 0.1).abs() < 1e-3);
    }

    #[test]
    fn snap_parented_child_uses_parent_inverse_and_ignores_children() {
        let mut world = EngineWorld::new();

        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, 1.0, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut group = EntityData::new_empty(0, "Room");
        group.transform.position = [0.0, 4.0, 0.0];
        let gid = world.spawn_from_data(group);

        let mut box_ent = EntityData::new_empty(0, "Crate");
        box_ent.parent = Some(gid);
        box_ent.transform.position = [0.0, 5.0, 0.0];
        box_ent.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        box_ent.collider3d = Some(Collider3D {
            is_static: true,
            ..Default::default()
        });
        let bid = world.spawn_from_data(box_ent);

        let new_wy = world.snap_entity_to_surface_3d(bid, 0.0).unwrap();
        assert!((new_wy - 2.0).abs() < 1e-3);
        let d = world.get_entity_data(bid).unwrap();
        assert!((d.transform.position[1] - (-2.0)).abs() < 1e-3);
    }

    #[test]
    fn fit_collider_defaults_static_unless_dynamic_rigidbody() {
        let mut world = EngineWorld::new();

        let mut static_mesh = EntityData::new_empty(0, "Crate");
        static_mesh.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        let sid = world.spawn_from_data(static_mesh);
        let static_col = world.fit_entity_collider3d_to_mesh(sid, Some("box")).unwrap();
        assert!(static_col.is_static);

        let mut dyn_mesh = EntityData::new_empty(0, "Ball");
        dyn_mesh.mesh = Some(Mesh3D {
            kind: MeshKind::Sphere,
            ..Default::default()
        });
        dyn_mesh.rigidbody3d = Some(RigidBody3D {
            body_type: BodyType3D::Dynamic,
            ..Default::default()
        });
        let did = world.spawn_from_data(dyn_mesh);
        let dyn_col = world.fit_entity_collider3d_to_mesh(did, Some("sphere")).unwrap();
        assert!(!dyn_col.is_static);
    }
}
