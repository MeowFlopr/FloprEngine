//! Bridges ECS 3D components (`Transform`, `Collider3D`, `RigidBody3D`, `Mesh3D`) to `flopr_physics3d`.
//!
//! Keeps rotation sync aligned with `Transform::matrix` (`glam::EulerRot::XYZ` in degrees).

use crate::components::{EntityMeta, Mesh3D, MeshKind, Transform, Velocity};
use crate::scene3d::gltf_io::{GltfSceneAsset, parse_gltf_bytes};
use crate::scene3d::mesh_data::MeshData3D;
use crate::scene3d::nav3d::{Nav3DConfig, find_path_3d_raw, is_walkable_3d_raw};
use crate::scene3d::primitives3d::build_primitive;
use crate::scene3d::terrain3d::{Terrain3D, build_terrain_mesh};
use crate::world::EngineWorld;
use flopr_physics3d::{
    Aabb3D, BodyState3D, BodyType3D, CharacterController3D, Collider3D, ColliderShape3D,
    CollisionEvent3D, Joint3D, JointConstraint3D, Physics3DSolverScratch, RaycastHit3D,
    RigidBody3D, TriMeshBvh, TriggerEvent3D, move_and_slide_3d_with_pushes,
    overlap_sphere_with_meshes_3d, raycast_3d, step_physics_3d_with_joints,
};
use glam::{Mat3, Mat4, Quat, Vec3};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path};
use std::sync::Arc;

type ColliderEntry = (u64, Transform, Collider3D, Option<RigidBody3D>, Option<Velocity>, Option<Mesh3D>);
type BodySyncState = (Vec3, Quat, Vec3, Vec3, bool, bool);

#[derive(Default)]
pub struct Physics3DScratch {
    pub bodies: Vec<BodyState3D>,
    pub trimeshes: Vec<Arc<TriMeshBvh>>,
    pub(crate) entries: Vec<ColliderEntry>,
    pub(crate) terrain_entries: Vec<(u64, Transform, Terrain3D)>,
    pub(crate) pos_rot_by_id: HashMap<u64, BodySyncState>,
    pub(crate) sleep_timers: HashMap<u64, f32>,
    pub(crate) joint_ref_rots: HashMap<(u64, u64), Quat>,
    pub(crate) joints: Vec<JointConstraint3D>,
    pub(crate) collisions: Vec<CollisionEvent3D>,
    pub(crate) triggers: Vec<TriggerEvent3D>,
    pub(crate) cur_cols: BTreeSet<(u64, u64)>,
    pub(crate) cur_trigs: BTreeSet<(u64, u64)>,
    pub(crate) solver: Physics3DSolverScratch,
}

impl Physics3DScratch {
    pub fn clear_collect(&mut self) {
        self.bodies.clear();
        self.trimeshes.clear();
        self.entries.clear();
        self.terrain_entries.clear();
    }
}

fn entity_rot_quat(tr: &Transform) -> Quat {
    Quat::from_euler(
        glam::EulerRot::XYZ,
        tr.rotation_deg[0].to_radians(),
        tr.rotation_deg[1].to_radians(),
        tr.rotation_deg[2].to_radians(),
    )
}

fn append_triangles(tris: &mut Vec<[Vec3; 3]>, md: &MeshData3D, transform: Mat4) {
    for tri in md.indices.chunks_exact(3) {
        let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if ids.iter().all(|&id| id < md.vertices.len()) {
            tris.push(ids.map(|i| transform.transform_point3(Vec3::from_array(md.vertices[i].position))));
        }
    }
}

fn mesh_data_to_bvh(md: &MeshData3D) -> TriMeshBvh {
    let mut tris = Vec::with_capacity(md.indices.len() / 3);
    append_triangles(&mut tris, md, Mat4::IDENTITY);
    TriMeshBvh::build(tris)
}

fn static_scene_bvh(asset: &GltfSceneAsset, submesh: u32) -> TriMeshBvh {
    // Match renderer selection: zero draws the scene, positive indices select a mesh.
    let selected = (submesh > 0)
        .then(|| (submesh as usize).min(asset.meshes.len().saturating_sub(1)));
    let globals = asset.evaluate_nodes(None);
    let mut tris = Vec::new();
    let mut append = |index: usize, transform: Mat4| {
        if selected.is_none_or(|i| i == index) {
            for primitive in &asset.meshes[index].primitives {
                append_triangles(&mut tris, &primitive.mesh, transform);
            }
        }
    };
    let mut has_draws = false;
    for (node, matrix) in asset.nodes.iter().zip(globals) {
        if let Some(index) = node.mesh_index.filter(|&i| i < asset.meshes.len()) {
            has_draws = true;
            append(index, matrix);
        }
    }
    if !has_draws {
        for index in 0..asset.meshes.len() {
            append(index, Mat4::IDENTITY);
        }
    }
    TriMeshBvh::build(tris)
}

fn asset_bvh(world: &EngineWorld, mesh: &Mesh3D, static_scene: bool) -> Option<TriMeshBvh> {
    let path = mesh.asset_path.as_deref()?.trim();
    if let Some(proc_key) = path.strip_prefix("proc:") {
        return world.get_proc_mesh_3d(proc_key).map(mesh_data_to_bvh);
    }
    let bytes = world.read_project_bytes(path).ok()?;
    if static_scene {
        let parent = Path::new(path).parent()?;
        let resolver = |uri: &str| {
            let uri = Path::new(uri);
            if !uri.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
                return None;
            }
            let rel = parent.join(uri).to_string_lossy().replace('\\', "/");
            world.read_project_bytes(&rel).ok()
        };
        let asset = parse_gltf_bytes(&bytes, Some(&resolver)).ok()?;
        return Some(static_scene_bvh(&asset, mesh.submesh));
    }
    // Preserve the single-primitive collider convention for moving bodies.
    let asset = parse_gltf_bytes(&bytes, None).ok()?;
    let entry = asset.meshes.get(mesh.submesh as usize).or_else(|| asset.meshes.first())?;
    Some(mesh_data_to_bvh(&entry.primitives.first()?.mesh))
}

/// Build one coherent, read-only snapshot for raycasts and movement queries. Mesh indices
/// in the returned bodies refer to the accompanying BVHs shared via `Arc` with the physics cache.
pub fn collect_world_3d_bodies(world: &mut EngineWorld) -> (Vec<BodyState3D>, Vec<Arc<TriMeshBvh>>) {
    let mut bodies = Vec::new();
    let mut trimeshes = Vec::new();
    let mut entries = Vec::new();
    let mut terrain_entries = Vec::new();
    collect_world_3d_bodies_into(world, &mut bodies, &mut trimeshes, &mut entries, &mut terrain_entries);
    (bodies, trimeshes)
}

pub(crate) fn collect_world_3d_bodies_into(
    world: &mut EngineWorld,
    bodies: &mut Vec<BodyState3D>,
    trimeshes: &mut Vec<Arc<TriMeshBvh>>,
    entries: &mut Vec<ColliderEntry>,
    terrain_entries: &mut Vec<(u64, Transform, Terrain3D)>,
) {
    trimeshes.clear();
    bodies.clear();
    entries.clear();
    terrain_entries.clear();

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
            col.clone(),
            rb.copied(),
            vel.copied(),
            mesh.filter(|_| col.shape == ColliderShape3D::TriMesh).cloned(),
        ));
    }

    for (id, wt, col, rb_opt, vel_opt, mesh_opt) in entries.drain(..) {
        let mut trimesh_idx = None;
        let mut trimesh_bounds = None;
        if col.shape == ColliderShape3D::TriMesh
            && let Some(m) = mesh_opt
        {
            let static_scene = rb_opt.is_none_or(|rb| rb.body_type != BodyType3D::Kinematic)
                && (col.is_static || rb_opt.is_some_and(|rb| rb.body_type == BodyType3D::Static));
            let key = if m.kind == MeshKind::Asset {
                let path = m.asset_path.as_deref().unwrap_or("");
                format!("asset:{static_scene}:{path}:{}", m.submesh)
            } else {
                format!("prim:{:?}", m.kind)
            };
            let bvh = if let Some(cached) = world.trimesh_bvh_cache.get(&key) {
                Arc::clone(cached)
            } else {
                let built = Arc::new(if m.kind == MeshKind::Asset {
                    asset_bvh(world, &m, static_scene)
                        .unwrap_or_else(|| mesh_data_to_bvh(&build_primitive(MeshKind::Cube)))
                } else {
                    mesh_data_to_bvh(&build_primitive(m.kind))
                });
                world.trimesh_bvh_cache.insert(key, Arc::clone(&built));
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
            inv_inertia_local: Vec3::ZERO,
            inv_inertia_world: Mat3::ZERO,
            gravity_scale: rb.gravity_scale,
            damping: rb.linear_damping,
            angular_damping: rb.angular_damping,
            max_speed: rb.max_speed,
            lock_rotation: rb.lock_rotation,
            allow_sleep: rb.allow_sleep,
            is_sleeping: rb.is_sleeping && is_dynamic,
            sleep_timer: 0.0,
            is_dynamic,
            is_kinematic,
            is_grounded: rb.is_grounded,
            trimesh_idx,
            aabb: Aabb3D::from_center_half(pos, Vec3::splat(0.5)),
        };
        body.refresh_inertia();
        body.recompute_aabb(trimesh_bounds);
        bodies.push(body);
    }

    for (meta, ter) in world.ecs.query::<(&EntityMeta, &Terrain3D)>().iter() {
        if !ter.collider || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        if bodies.iter().any(|b| b.id == meta.id) {
            continue;
        }
        terrain_entries.push((meta.id, world.world_transform(meta.id), ter.clone()));
    }
    for (id, wt, ter) in terrain_entries.drain(..) {
        let key = format!("terrain:{:016x}", ter.cache_key());
        let bvh = if let Some(cached) = world.trimesh_bvh_cache.get(&key) {
            Arc::clone(cached)
        } else {
            let md = build_terrain_mesh(&ter);
            let built = Arc::new(mesh_data_to_bvh(&md));
            world.trimesh_bvh_cache.insert(key, Arc::clone(&built));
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
            inv_inertia_local: Vec3::ZERO,
            inv_inertia_world: Mat3::ZERO,
            gravity_scale: 1.0,
            damping: 0.0,
            angular_damping: 0.0,
            max_speed: 0.0,
            lock_rotation: [false; 3],
            allow_sleep: false,
            is_sleeping: false,
            sleep_timer: 0.0,
            is_dynamic: false,
            is_kinematic: false,
            is_grounded: false,
            trimesh_idx: Some(idx),
            aabb: Aabb3D::from_center_half(pos, Vec3::splat(0.5)),
        };
        body.recompute_aabb(Some(bounds));
        bodies.push(body);
    }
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

        let mut scratch = std::mem::take(&mut self.physics3d_scratch);
        scratch.clear_collect();
        collect_world_3d_bodies_into(
            self,
            &mut scratch.bodies,
            &mut scratch.trimeshes,
            &mut scratch.entries,
            &mut scratch.terrain_entries,
        );
        for b in &mut scratch.bodies {
            if b.is_dynamic {
                b.sleep_timer = scratch.sleep_timers.get(&b.id).copied().unwrap_or(0.0);
            }
        }

        let mut id_to_body_idx: HashMap<u64, usize> = HashMap::with_capacity(scratch.bodies.len());
        for (idx, b) in scratch.bodies.iter().enumerate() {
            id_to_body_idx.insert(b.id, idx);
        }
        let mut name_to_id: HashMap<String, u64> = HashMap::new();
        let mut raw_joints: Vec<(u64, Joint3D)> = Vec::new();
        for (meta, j) in self.ecs.query::<(&EntityMeta, &Joint3D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            raw_joints.push((meta.id, j.clone()));
        }
        if !raw_joints.is_empty() {
            for meta in self.ecs.query::<&EntityMeta>().iter() {
                if self.is_entity_active_in_hierarchy(meta.id) {
                    name_to_id.insert(meta.name.clone(), meta.id);
                }
            }
        }
        scratch.joints.clear();
        let mut active_joint_keys = BTreeSet::new();
        for (id_a, j) in raw_joints {
            let target_str = j.target_entity.trim();
            if target_str.is_empty() {
                continue;
            }
            let target_id = target_str
                .parse::<u64>()
                .ok()
                .filter(|id| id_to_body_idx.contains_key(id))
                .or_else(|| name_to_id.get(target_str).copied());
            let (Some(&idx_a), Some(id_b)) = (id_to_body_idx.get(&id_a), target_id) else {
                continue;
            };
            let Some(&idx_b) = id_to_body_idx.get(&id_b) else {
                continue;
            };
            if idx_a == idx_b {
                continue;
            }
            let key = (id_a, id_b);
            active_joint_keys.insert(key);
            let ref_rel_rot = *scratch.joint_ref_rots.entry(key).or_insert_with(|| {
                (scratch.bodies[idx_a].rot.conjugate() * scratch.bodies[idx_b].rot).normalize()
            });
            scratch.joints.push(JointConstraint3D {
                body_a: idx_a,
                body_b: idx_b,
                anchor_a: Vec3::from_array(j.anchor_a),
                anchor_b: Vec3::from_array(j.anchor_b),
                kind: j.kind,
                collide_connected: j.collide_connected,
                ref_rel_rot,
            });
        }
        scratch.joint_ref_rots.retain(|k, _| active_joint_keys.contains(k));

        let gravity = Vec3::from_array(self.gravity_3d);
        step_physics_3d_with_joints(
            &mut scratch.bodies,
            &scratch.trimeshes,
            &scratch.joints,
            gravity,
            dt,
            &mut scratch.solver,
            &mut scratch.collisions,
            &mut scratch.triggers,
        );

        scratch.pos_rot_by_id.clear();
        scratch.sleep_timers.clear();
        for b in &scratch.bodies {
            if b.is_dynamic {
                scratch.sleep_timers.insert(b.id, b.sleep_timer);
            }
            if b.is_dynamic || b.is_kinematic {
                scratch
                    .pos_rot_by_id
                    .insert(b.id, (b.pos, b.rot, b.vel, b.ang_vel, b.is_grounded, b.is_sleeping));
            }
        }

        let rad_to_deg = 180.0 / std::f32::consts::PI;
        for (&id, &(pos, rot, vel, ang_vel, grounded, sleeping)) in &scratch.pos_rot_by_id {
            if let Some(&ent) = self.id_to_entity.get(&id) {
                let parent_id = self.ecs.get::<&EntityMeta>(ent).ok().and_then(|m| m.parent);
                let (local_pos, local_rot) = if let Some(pid) = parent_id {
                    let p_wt = self.world_transform(pid);
                    let p_rot = entity_rot_quat(&p_wt);
                    (
                        self.world_matrix(pid).inverse().transform_point3(pos),
                        (p_rot.conjugate() * rot).normalize(),
                    )
                } else {
                    (pos, rot)
                };
                if let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent) {
                    tr.position = local_pos.to_array();
                    let (rx, ry, rz) = local_rot.to_euler(glam::EulerRot::XYZ);
                    tr.rotation_deg = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];
                }
                if let Ok(mut v) = self.ecs.get::<&mut Velocity>(ent) {
                    v.linear = vel.to_array();
                    v.angular_deg = (ang_vel * rad_to_deg).to_array();
                }
                if let Ok(mut rb) = self.ecs.get::<&mut RigidBody3D>(ent) {
                    rb.is_grounded = grounded;
                    rb.is_sleeping = sleeping;
                }
            }
        }

        scratch.cur_cols.clear();
        for ev in &scratch.collisions {
            let key = if ev.entity_a < ev.entity_b {
                (ev.entity_a, ev.entity_b)
            } else {
                (ev.entity_b, ev.entity_a)
            };
            scratch.cur_cols.insert(key);
            if !self.prev_collisions_3d.contains(&key) {
                self.collision_enter_events_3d.push(*ev);
            }
        }
        for &prev in &self.prev_collisions_3d {
            if !scratch.cur_cols.contains(&prev) {
                self.collision_exit_events_3d.push(prev);
            }
        }
        std::mem::swap(&mut self.prev_collisions_3d, &mut scratch.cur_cols);
        std::mem::swap(&mut self.collision_events_3d, &mut scratch.collisions);

        scratch.cur_trigs.clear();
        for ev in &scratch.triggers {
            let key = if ev.entity_a < ev.entity_b {
                (ev.entity_a, ev.entity_b)
            } else {
                (ev.entity_b, ev.entity_a)
            };
            scratch.cur_trigs.insert(key);
            if !self.prev_triggers_3d.contains(&key) {
                self.trigger_enter_events_3d.push(*ev);
            }
        }
        for &prev in &self.prev_triggers_3d {
            if !scratch.cur_trigs.contains(&prev) {
                self.trigger_exit_events_3d.push(prev);
            }
        }
        std::mem::swap(&mut self.prev_triggers_3d, &mut scratch.cur_trigs);
        std::mem::swap(&mut self.trigger_events_3d, &mut scratch.triggers);
        self.physics3d_scratch = scratch;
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
        let mut pushes = Vec::new();
        let (new_pos, new_vel) = move_and_slide_3d_with_pushes(
            Vec3::from_array(wt.position),
            Vec3::from_array(vel),
            &mut ctrl,
            id,
            layer,
            mask,
            &bodies,
            &trimeshes,
            dt,
            &mut pushes,
        );
        for push in pushes {
            if let Some(&p_ent) = self.id_to_entity.get(&push.entity_id) {
                let inv_mass = self
                    .ecs
                    .get::<&RigidBody3D>(p_ent)
                    .ok()
                    .map(|rb| 1.0 / rb.mass.max(0.05))
                    .unwrap_or(1.0);
                let delta_v = push.impulse * inv_mass;
                if let Ok(mut rb) = self.ecs.get::<&mut RigidBody3D>(p_ent) {
                    rb.is_sleeping = false;
                }
                if let Ok(mut v) = self.ecs.get::<&mut Velocity>(p_ent) {
                    v.linear[0] += delta_v.x;
                    v.linear[1] += delta_v.y;
                    v.linear[2] += delta_v.z;
                } else {
                    let _ = self.ecs.insert_one(
                        p_ent,
                        Velocity {
                            linear: delta_v.to_array(),
                            angular_deg: [0.0, 0.0, 0.0],
                        },
                    );
                }
                self.physics3d_scratch.sleep_timers.remove(&push.entity_id);
            }
        }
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
        let (bodies, trimeshes) = collect_world_3d_bodies(self);
        overlap_sphere_with_meshes_3d(
            &bodies,
            &trimeshes,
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

    pub fn get_character_size_3d(&self, id: u64) -> Option<(f32, f32)> {
        let ent = *self.id_to_entity.get(&id)?;
        let ctrl = self.ecs.get::<&CharacterController3D>(ent).ok()?;
        Some((ctrl.half_height, ctrl.radius))
    }

    pub fn can_character_resize_3d(
        &mut self,
        id: u64,
        target_half_height: f32,
        target_radius: f32,
    ) -> bool {
        let Some(&ent) = self.id_to_entity.get(&id) else {
            return false;
        };
        let Ok(ctrl) = self.ecs.get::<&CharacterController3D>(ent).map(|c| *c) else {
            return false;
        };
        let new_hh = target_half_height.max(0.05);
        let new_r = target_radius.max(0.05);
        if new_hh <= ctrl.half_height && new_r <= ctrl.radius {
            return true;
        }
        let wt = self.world_transform(id);
        let mask = self
            .ecs
            .get::<&Collider3D>(ent)
            .map(|c| c.mask)
            .unwrap_or(u32::MAX);
        let old_bottom = wt.position[1] - (ctrl.half_height + ctrl.radius);
        let new_center_y = old_bottom + new_hh + new_r;
        let probe_r = (new_r - 0.005).max(0.02);
        let (bodies, trimeshes) = collect_world_3d_bodies(self);
        let check_y = [
            new_center_y + new_hh,
            new_center_y + new_hh * 0.5,
            new_center_y,
        ];
        for py in check_y {
            let hits = overlap_sphere_with_meshes_3d(
                &bodies,
                &trimeshes,
                Vec3::new(wt.position[0], py, wt.position[2]),
                probe_r,
                mask,
                false,
            );
            if hits.into_iter().any(|hid| hid != id) {
                return false;
            }
        }
        true
    }

    pub fn set_character_size_3d(
        &mut self,
        id: u64,
        half_height: Option<f32>,
        radius: Option<f32>,
    ) -> bool {
        let Some(&ent) = self.id_to_entity.get(&id) else {
            return false;
        };
        let Ok((old_hh, old_r)) = self
            .ecs
            .get::<&CharacterController3D>(ent)
            .map(|c| (c.half_height, c.radius))
        else {
            return false;
        };
        let new_hh = half_height.unwrap_or(old_hh).max(0.05);
        let new_r = radius.unwrap_or(old_r).max(0.05);
        let delta_y = (new_hh + new_r) - (old_hh + old_r);
        if let Ok(mut ctrl) = self.ecs.get::<&mut CharacterController3D>(ent) {
            ctrl.half_height = new_hh;
            ctrl.radius = new_r;
        }
        if delta_y.abs() > 1e-6
            && let Ok(mut tr) = self.ecs.get::<&mut Transform>(ent)
        {
            tr.position[1] += delta_y;
        }
        true
    }

    pub fn collect_nav3d_inputs(&self) -> (Vec<BodyState3D>, Vec<(Transform, Terrain3D)>) {
        let mut bodies = Vec::new();
        for (meta, col, rb) in self
            .ecs
            .query::<(&EntityMeta, &Collider3D, Option<&RigidBody3D>)>()
            .iter()
        {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let is_dynamic =
                !col.is_static && rb.is_none_or(|r| r.body_type == BodyType3D::Dynamic);
            if is_dynamic || col.is_trigger {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let pos = Vec3::from_array(wt.position);
            let mut b = BodyState3D {
                id: meta.id,
                pos,
                rot: entity_rot_quat(&wt),
                scale: Vec3::from_array(wt.scale),
                vel: Vec3::ZERO,
                ang_vel: Vec3::ZERO,
                collider: col.clone(),
                inv_mass: 0.0,
                inv_inertia_local: Vec3::ZERO,
                inv_inertia_world: Mat3::ZERO,
                gravity_scale: 0.0,
                damping: 0.0,
                angular_damping: 0.0,
                max_speed: 0.0,
                lock_rotation: [true; 3],
                allow_sleep: false,
                is_sleeping: false,
                sleep_timer: 0.0,
                is_dynamic: false,
                is_kinematic: false,
                is_grounded: true,
                trimesh_idx: None,
                aabb: Aabb3D::from_center_half(pos, Vec3::splat(0.5)),
            };
            b.recompute_aabb(None);
            bodies.push(b);
        }
        let mut terrains = Vec::new();
        for (meta, ter) in self.ecs.query::<(&EntityMeta, &Terrain3D)>().iter() {
            if ter.collider && self.is_entity_active_in_hierarchy(meta.id) {
                terrains.push((self.world_transform(meta.id), ter.clone()));
            }
        }
        (bodies, terrains)
    }

    pub fn find_path_3d(
        &self,
        start: [f32; 3],
        goal: [f32; 3],
        config: Nav3DConfig,
    ) -> Option<Vec<[f32; 3]>> {
        let (bodies, terrains) = self.collect_nav3d_inputs();
        find_path_3d_raw(&bodies, &terrains, start, goal, config)
    }

    pub fn is_walkable_3d(&self, pos: [f32; 3], config: Nav3DConfig) -> Option<f32> {
        let (bodies, terrains) = self.collect_nav3d_inputs();
        is_walkable_3d_raw(&bodies, &terrains, pos, config)
    }
}

pub type CollisionEvent3DRef = CollisionEvent3D;
pub type TriggerEvent3DRef = TriggerEvent3D;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene3d::{GltfMeshEntry, GltfNode, GltfPrimitive, build_cube};

    #[test]
    fn static_gltf_bvh_matches_node_instances_primitives_and_submesh_selection() {
        let node = |x, parent, mesh_index| GltfNode {
            name: String::new(),
            parent,
            translation: [x, 0.0, 0.0],
            rotation: Quat::IDENTITY.to_array(),
            scale: [1.0; 3],
            mesh_index,
            skin_index: None,
        };
        let cube = |x| {
            let mut mesh = build_cube();
            for vertex in &mut mesh.vertices {
                vertex.position[0] += x;
            }
            GltfPrimitive { mesh, material_index: None }
        };
        let asset = GltfSceneAsset {
            nodes: vec![
                node(2.0, None, Some(0)),
                node(5.0, Some(0), Some(1)),
                node(-5.0, None, Some(1)),
            ],
            meshes: vec![
                GltfMeshEntry { name: "A".into(), primitives: vec![cube(0.0), cube(2.0)] },
                GltfMeshEntry { name: "B".into(), primitives: vec![cube(0.0)] },
            ],
            ..Default::default()
        };
        let hit = |bvh: &TriMeshBvh, x| {
            bvh.raycast(Vec3::new(x, 0.0, 4.0), Vec3::NEG_Z, 10.0).is_some()
        };
        let scene = static_scene_bvh(&asset, 0);
        assert!(!hit(&scene, 0.0));
        for x in [2.0, 4.0, 7.0, -5.0] {
            assert!(hit(&scene, x), "missing instance at {x}");
        }
        for index in [1, 999] {
            let selected = static_scene_bvh(&asset, index);
            assert!(!hit(&selected, 2.0));
            assert!(!hit(&selected, 4.0));
            assert!(hit(&selected, 7.0));
            assert!(hit(&selected, -5.0));
        }
    }

    #[test]
    fn collect_world_3d_bodies_shares_cached_trimesh_bvh_arc() {
        let mut world = EngineWorld::new();
        let mut data = crate::components::EntityData::new_empty(0, "MeshCol");
        data.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        data.collider3d = Some(Collider3D {
            shape: ColliderShape3D::TriMesh,
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(data);

        let (_, first) = collect_world_3d_bodies(&mut world);
        let (_, second) = collect_world_3d_bodies(&mut world);
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert!(Arc::ptr_eq(&first[0], &second[0]));
    }

    #[test]
    fn legacy_entity_data_ron_without_joint3d_deserializes() {
        let mut world = EngineWorld::new();
        let mut data = crate::components::EntityData::new_empty(0, "LegacyBox");
        data.collider3d = Some(Collider3D::default());
        data.rigidbody3d = Some(RigidBody3D::default());
        data.character3d = Some(CharacterController3D::default());
        let id = world.spawn_from_data(data);
        let ent = world.get_entity_data(id).unwrap();
        let full_ron = ron::to_string(&ent).unwrap();
        let legacy_ron = full_ron
            .replace("allow_sleep:true,", "")
            .replace("push_force:4.0,", "");
        let decoded: crate::components::EntityData =
            ron::from_str(&legacy_ron).expect("legacy EntityData RON must deserialize");
        assert!(decoded.joint3d.is_none());
        assert!(decoded.rigidbody3d.unwrap().allow_sleep);
        assert!((decoded.character3d.unwrap().push_force - 4.0).abs() < 1e-4);
    }

    #[test]
    fn bridge_syncs_child_rotation_and_resolves_joint3d_by_name() {
        let mut world = EngineWorld::new();
        let mut parent = crate::components::EntityData::new_empty(0, "Parent");
        parent.transform.rotation_deg = [0.0, 90.0, 0.0];
        let parent_id = world.spawn_from_data(parent);

        let mut post = crate::components::EntityData::new_empty(0, "HingePost");
        post.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [0.1, 1.0, 0.1],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(post);

        let mut door = crate::components::EntityData::new_empty(0, "HingeDoor");
        door.parent = Some(parent_id);
        door.transform.position = [0.0, 0.0, 0.6];
        door.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [0.5, 0.9, 0.05],
            },
            ..Default::default()
        });
        door.rigidbody3d = Some(RigidBody3D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        door.velocity = Some(Velocity::default());
        door.joint3d = Some(Joint3D {
            target_entity: "HingePost".to_string(),
            anchor_a: [-0.5, 0.0, 0.0],
            anchor_b: [0.1, 0.0, 0.0],
            kind: flopr_physics3d::JointKind3D::Hinge {
                axis: Vec3::Y,
                min_deg: -45.0,
                max_deg: 45.0,
                motor_vel: 3.0,
                max_torque: 10.0,
            },
            collide_connected: false,
        });
        let door_id = world.spawn_from_data(door);

        for _ in 0..30 {
            world.step_physics_3d(1.0 / 60.0);
        }
        let d = world.get_entity_data(door_id).unwrap();
        assert!(
            d.velocity.unwrap().angular_deg[1].abs() > 5.0 || d.transform.rotation_deg[1].abs() > 1.0,
            "expected child hinge door to rotate and sync local rot/ang_vel: rot={:?} ang={:?}",
            d.transform.rotation_deg,
            d.velocity.unwrap().angular_deg
        );
    }

    #[test]
    fn bridge_character_pushes_dynamic_crate() {
        let mut world = EngineWorld::new();
        let mut floor = crate::components::EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, -0.5, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut crate_e = crate::components::EntityData::new_empty(0, "Crate");
        crate_e.transform.position = [0.9, 0.5, 0.0];
        crate_e.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [0.4, 0.5, 0.4],
            },
            ..Default::default()
        });
        crate_e.rigidbody3d = Some(RigidBody3D {
            mass: 2.0,
            ..Default::default()
        });
        let crate_id = world.spawn_from_data(crate_e);

        let mut player = crate::components::EntityData::new_empty(0, "Player");
        player.transform.position = [0.0, 0.85, 0.0];
        player.character3d = Some(CharacterController3D {
            radius: 0.3,
            half_height: 0.5,
            push_force: 8.0,
            ..Default::default()
        });
        let pid = world.spawn_from_data(player);

        world.move_character_3d(pid, [4.0, -1.0, 0.0], 0.1);
        let crate_vel = world.get_entity_data(crate_id).unwrap().velocity.unwrap();
        assert!(crate_vel.linear[0] > 0.0, "expected crate pushed +X, got {:?}", crate_vel.linear);
    }
}
