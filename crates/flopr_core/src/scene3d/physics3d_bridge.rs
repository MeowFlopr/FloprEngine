//! Bridges ECS 3D components (`Transform`, `Collider3D`, `RigidBody3D`, `Mesh3D`) to `flopr_physics3d`.
//!
//! Keeps rotation sync aligned with `Transform::matrix` (`glam::EulerRot::XYZ` in degrees).

use crate::components::{EntityMeta, Mesh3D, MeshKind, Transform, Velocity};
use crate::scene3d::gltf_io::parse_gltf_bytes;
use crate::scene3d::mesh_data::MeshData3D;
use crate::scene3d::primitives3d::build_primitive;
use crate::scene3d::terrain3d::{Terrain3D, build_terrain_mesh};
use crate::world::EngineWorld;
use flopr_physics3d::{
    Aabb3D, BodyState3D, BodyType3D, CharacterController3D, Collider3D, ColliderShape3D,
    CollisionEvent3D, RaycastHit3D, RigidBody3D, TriMeshBvh, TriggerEvent3D, move_and_slide_3d,
    overlap_sphere_3d, raycast_3d, step_physics_3d,
};
use glam::{Quat, Vec3};
use std::collections::{BTreeSet, HashMap};

fn entity_rot_quat(tr: &Transform) -> Quat {
    Quat::from_euler(
        glam::EulerRot::XYZ,
        tr.rotation_deg[0].to_radians(),
        tr.rotation_deg[1].to_radians(),
        tr.rotation_deg[2].to_radians(),
    )
}

fn mesh_data_to_bvh(md: &MeshData3D) -> TriMeshBvh {
    let mut tris = Vec::with_capacity(md.indices.len() / 3);
    for tri in md.indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 < md.vertices.len() && i1 < md.vertices.len() && i2 < md.vertices.len() {
            tris.push([
                Vec3::from_array(md.vertices[i0].position),
                Vec3::from_array(md.vertices[i1].position),
                Vec3::from_array(md.vertices[i2].position),
            ]);
        }
    }
    TriMeshBvh::build(tris)
}

fn collect_world_3d_bodies(world: &mut EngineWorld) -> (Vec<BodyState3D>, Vec<TriMeshBvh>) {
    let mut trimeshes: Vec<TriMeshBvh> = Vec::new();
    let mut bodies = Vec::new();

    let mut entries: Vec<(u64, Transform, Collider3D, Option<RigidBody3D>, Option<Velocity>, Option<Mesh3D>)> =
        Vec::new();
    for (meta, col, rb, vel, mesh) in world
        .ecs
        .query::<(
            &EntityMeta,
            &Collider3D,
            Option<&RigidBody3D>,
            Option<&Velocity>,
            Option<&Mesh3D>,
        )>()
        .iter()
    {
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        entries.push((
            meta.id,
            world.world_transform(meta.id),
            *col,
            rb.copied(),
            vel.copied(),
            mesh.cloned(),
        ));
    }

    for (id, wt, col, rb_opt, vel_opt, mesh_opt) in entries {
        let mut trimesh_idx = None;
        let mut trimesh_bounds = None;
        if col.shape == ColliderShape3D::TriMesh
            && let Some(m) = mesh_opt
        {
            let key = if m.kind == MeshKind::Asset {
                format!("asset:{}:{}", m.asset_path.as_deref().unwrap_or(""), m.submesh)
            } else {
                format!("prim:{:?}", m.kind)
            };
            let bvh = if let Some(cached) = world.trimesh_bvh_cache.get(&key) {
                cached.clone()
            } else {
                let md = if m.kind == MeshKind::Asset {
                    m.asset_path
                        .as_deref()
                        .and_then(|p| world.read_project_bytes(p).ok())
                        .and_then(|b: Vec<u8>| parse_gltf_bytes(&b, None).ok())
                        .and_then(|a| {
                            a.meshes
                                .get(m.submesh as usize)
                                .or_else(|| a.meshes.first())
                                .and_then(|me| me.primitives.first())
                                .map(|p| p.mesh.clone())
                        })
                        .unwrap_or_else(|| build_primitive(MeshKind::Cube))
                } else {
                    build_primitive(m.kind)
                };
                let built = mesh_data_to_bvh(&md);
                world.trimesh_bvh_cache.insert(key, built.clone());
                built
            };
            trimesh_bounds = Some(bvh.bounds);
            trimesh_idx = Some(trimeshes.len());
            trimeshes.push(bvh);
        }

        let is_dynamic = !col.is_static
            && rb_opt.is_none_or(|rb| rb.body_type == BodyType3D::Dynamic);
        let is_kinematic = rb_opt.is_some_and(|rb| rb.body_type == BodyType3D::Kinematic);
        let rb = rb_opt.unwrap_or_default();
        let vel = vel_opt.unwrap_or_default();
        let inv_mass = if is_dynamic {
            1.0 / rb.mass.max(0.01)
        } else {
            0.0
        };
        let pos = Vec3::from_array(wt.position);
        let rot = entity_rot_quat(&wt);
        let scale = Vec3::from_array(wt.scale);

        let mut body = BodyState3D {
            id,
            pos,
            rot,
            scale,
            vel: Vec3::from_array(vel.linear),
            ang_vel: Vec3::from_array(vel.angular_deg) * (std::f32::consts::PI / 180.0),
            collider: col,
            inv_mass,
            gravity_scale: rb.gravity_scale,
            damping: rb.linear_damping,
            max_speed: rb.max_speed,
            lock_rotation: rb.lock_rotation,
            is_dynamic,
            is_kinematic,
            is_grounded: false,
            trimesh_idx,
            aabb: Aabb3D::from_center_half(pos, Vec3::splat(0.5)),
        };
        body.recompute_aabb(trimesh_bounds);
        bodies.push(body);
    }

    let mut terrain_entries: Vec<(u64, Transform, Terrain3D)> = Vec::new();
    for (meta, ter) in world.ecs.query::<(&EntityMeta, &Terrain3D)>().iter() {
        if !ter.collider || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        if bodies.iter().any(|b| b.id == meta.id) {
            continue;
        }
        terrain_entries.push((meta.id, world.world_transform(meta.id), ter.clone()));
    }
    for (id, wt, ter) in terrain_entries {
        let key = format!("terrain:{:016x}", ter.cache_key());
        let bvh = if let Some(cached) = world.trimesh_bvh_cache.get(&key) {
            cached.clone()
        } else {
            let md = build_terrain_mesh(&ter);
            let built = mesh_data_to_bvh(&md);
            world.trimesh_bvh_cache.insert(key, built.clone());
            built
        };
        let bounds = bvh.bounds;
        let idx = trimeshes.len();
        trimeshes.push(bvh);
        let pos = Vec3::from_array(wt.position);
        let rot = entity_rot_quat(&wt);
        let scale = Vec3::from_array(wt.scale);
        let col = Collider3D {
            shape: ColliderShape3D::TriMesh,
            is_static: true,
            ..Default::default()
        };
        let mut body = BodyState3D {
            id,
            pos,
            rot,
            scale,
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            collider: col,
            inv_mass: 0.0,
            gravity_scale: 1.0,
            damping: 0.0,
            max_speed: 0.0,
            lock_rotation: [false; 3],
            is_dynamic: false,
            is_kinematic: false,
            is_grounded: false,
            trimesh_idx: Some(idx),
            aabb: Aabb3D::from_center_half(pos, Vec3::splat(0.5)),
        };
        body.recompute_aabb(Some(bounds));
        bodies.push(body);
    }

    (bodies, trimeshes)
}

impl EngineWorld {
    pub fn step_physics_3d(&mut self, dt: f32) {
        self.collision_events_3d.clear();
        self.collision_enter_events_3d.clear();
        self.collision_exit_events_3d.clear();
        self.trigger_events_3d.clear();
        self.trigger_enter_events_3d.clear();
        self.trigger_exit_events_3d.clear();

        let has_active_sim = self
            .ecs
            .query::<(&EntityMeta, &Collider3D, Option<&RigidBody3D>)>()
            .iter()
            .any(|(meta, col, rb)| {
                self.is_entity_active_in_hierarchy(meta.id)
                    && ((!col.is_static
                        && rb.is_none_or(|r| r.body_type == BodyType3D::Dynamic))
                        || rb.is_some_and(|r| r.body_type == BodyType3D::Kinematic))
            });
        if !has_active_sim {
            for prev in std::mem::take(&mut self.prev_collisions_3d) {
                self.collision_exit_events_3d.push(prev);
            }
            for prev in std::mem::take(&mut self.prev_triggers_3d) {
                self.trigger_exit_events_3d.push(prev);
            }
            return;
        }

        let (mut bodies, trimeshes) = collect_world_3d_bodies(self);
        let gravity = Vec3::from_array(self.gravity_3d);
        let res = step_physics_3d(&mut bodies, &trimeshes, gravity, dt);

        let mut pos_rot_by_id: HashMap<u64, (Vec3, Quat, Vec3, bool)> =
            HashMap::with_capacity(bodies.len());
        for b in &bodies {
            if b.is_dynamic || b.is_kinematic {
                pos_rot_by_id.insert(b.id, (b.pos, b.rot, b.vel, b.is_grounded));
            }
        }

        for (id, (pos, rot, vel, grounded)) in pos_rot_by_id {
            if let Some(&ent) = self.id_to_entity.get(&id) {
                let parent_id = self.ecs.get::<&EntityMeta>(ent).ok().and_then(|m| m.parent);
                let local_pos = if let Some(pid) = parent_id {
                    self.world_matrix(pid).inverse().transform_point3(pos)
                } else {
                    pos
                };
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.position = local_pos.to_array();
                    if parent_id.is_none() {
                        let (rx, ry, rz) = rot.to_euler(glam::EulerRot::XYZ);
                        tr.rotation_deg = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];
                    }
                }
                if let Ok(mut v) = self.ecs.get::<&mut Velocity>(ent) {
                    v.linear = vel.to_array();
                }
                if let Ok(mut rb) = self.ecs.get::<&mut RigidBody3D>(ent) {
                    rb.is_grounded = grounded;
                }
            }
        }

        let mut cur_cols = BTreeSet::new();
        for ev in &res.collisions {
            let key = if ev.entity_a < ev.entity_b {
                (ev.entity_a, ev.entity_b)
            } else {
                (ev.entity_b, ev.entity_a)
            };
            cur_cols.insert(key);
            if !self.prev_collisions_3d.contains(&key) {
                self.collision_enter_events_3d.push(*ev);
            }
        }
        for &prev in &self.prev_collisions_3d {
            if !cur_cols.contains(&prev) {
                self.collision_exit_events_3d.push(prev);
            }
        }
        self.prev_collisions_3d = cur_cols;
        self.collision_events_3d = res.collisions;

        let mut cur_trigs = BTreeSet::new();
        for ev in &res.triggers {
            let key = if ev.entity_a < ev.entity_b {
                (ev.entity_a, ev.entity_b)
            } else {
                (ev.entity_b, ev.entity_a)
            };
            cur_trigs.insert(key);
            if !self.prev_triggers_3d.contains(&key) {
                self.trigger_enter_events_3d.push(*ev);
            }
        }
        for &prev in &self.prev_triggers_3d {
            if !cur_trigs.contains(&prev) {
                self.trigger_exit_events_3d.push(prev);
            }
        }
        self.prev_triggers_3d = cur_trigs;
        self.trigger_events_3d = res.triggers;
    }

    pub fn move_character_3d(&mut self, id: u64, vel: [f32; 3], dt: f32) -> [f32; 3] {
        let Some(&ent) = self.id_to_entity.get(&id) else {
            return vel;
        };
        let Ok(mut ctrl) = self.ecs.get::<&mut CharacterController3D>(ent).map(|c| *c) else {
            return vel;
        };
        let wt = self.world_transform(id);
        let (layer, mask) = self
            .ecs
            .get::<&Collider3D>(ent)
            .map(|c| (c.layer, c.mask))
            .unwrap_or((1, u32::MAX));
        let (bodies, trimeshes) = collect_world_3d_bodies(self);
        let (new_pos, new_vel) = move_and_slide_3d(
            Vec3::from_array(wt.position),
            Vec3::from_array(vel),
            &mut ctrl,
            id,
            layer,
            mask,
            &bodies,
            &trimeshes,
            dt,
        );
        let parent_id = self.ecs.get::<&EntityMeta>(ent).ok().and_then(|m| m.parent);
        let local_pos = if let Some(pid) = parent_id {
            self.world_matrix(pid).inverse().transform_point3(new_pos)
        } else {
            new_pos
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
            tr.position = local_pos.to_array();
        }
        if let Ok(mut c_ref) = self.ecs.get::<&mut CharacterController3D>(ent) {
            *c_ref = ctrl;
        }
        new_vel.to_array()
    }

    pub fn raycast_3d_world(
        &mut self,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
        mask: u32,
        ignore_id: Option<u64>,
        include_triggers: bool,
    ) -> Option<RaycastHit3D> {
        let (bodies, trimeshes) = collect_world_3d_bodies(self);
        raycast_3d(
            &bodies,
            &trimeshes,
            Vec3::from_array(origin),
            Vec3::from_array(dir),
            max_dist,
            mask,
            ignore_id,
            include_triggers,
        )
    }

    pub fn overlap_sphere_3d_world(
        &mut self,
        center: [f32; 3],
        radius: f32,
        mask: u32,
        include_triggers: bool,
    ) -> Vec<u64> {
        let (bodies, _) = collect_world_3d_bodies(self);
        overlap_sphere_3d(
            &bodies,
            Vec3::from_array(center),
            radius,
            mask,
            include_triggers,
        )
    }

    pub fn raycast_static_surface_3d(
        &mut self,
        x: f32,
        start_y: f32,
        z: f32,
        ignore_ids: &std::collections::HashSet<u64>,
    ) -> Option<f32> {
        let (mut bodies, trimeshes) = collect_world_3d_bodies(self);
        bodies.retain(|b| {
            b.collider.is_static && !b.collider.is_trigger && !ignore_ids.contains(&b.id)
        });
        raycast_3d(
            &bodies,
            &trimeshes,
            Vec3::new(x, start_y, z),
            Vec3::NEG_Y,
            1000.0,
            u32::MAX,
            None,
            false,
        )
        .map(|hit| hit.point[1])
    }

    pub fn is_entity_grounded_3d(&self, id: u64) -> bool {
        let Some(&ent) = self.id_to_entity.get(&id) else {
            return false;
        };
        if let Ok(ctrl) = self.ecs.get::<&CharacterController3D>(ent) {
            return ctrl.is_grounded;
        }
        self.ecs
            .get::<&RigidBody3D>(ent)
            .map(|rb| rb.is_grounded)
            .unwrap_or(false)
    }
}

pub type CollisionEvent3DRef = CollisionEvent3D;
pub type TriggerEvent3DRef = TriggerEvent3D;
