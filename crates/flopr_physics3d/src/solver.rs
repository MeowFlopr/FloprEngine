use crate::broadphase::{BroadphaseScratch, broadphase_pairs_for_dynamic};
use crate::bvh::TriMeshBvh;
use crate::joints::{
    JointConstraint3D, PreparedJoint, prepare_joints, solve_joint_position, solve_joint_velocity,
    wake_connected_pairs,
};
use crate::narrowphase::{
    collide_convex_pair_multi, collide_shape_vs_trimesh_multi, reduce_to_four_contacts,
};
use crate::shapes::{
    Aabb3D, BodyState3D, ColliderShape3D, CollisionEvent3D, Contact3D, TriggerEvent3D, layers_match,
};
use glam::{Mat3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const PGS_ITERATIONS: usize = 8;
const SLEEP_LIN_THRESH: f32 = 0.08;
const SLEEP_ANG_THRESH: f32 = 0.12;
const SLEEP_TIME_THRESH: f32 = 0.6;
const WAKE_SPEED_THRESH: f32 = 0.32;
const MANIFOLD_MATCH_DIST_SQ: f32 = 0.06 * 0.06;
const WARM_START_FACTOR: f32 = 0.98;

#[derive(Debug, Clone, Copy)]
pub struct ManifoldPoint {
    pub local_a: Vec3,
    pub local_b: Vec3,
    pub world_point: Vec3,
    pub depth: f32,
    pub normal_impulse: f32,
    pub t1_impulse: f32,
    pub t2_impulse: f32,
}

#[derive(Debug, Clone)]
pub struct ContactManifold {
    pub ia: usize,
    pub ib: usize,
    pub id_a: u64,
    pub id_b: u64,
    pub normal: Vec3,
    pub t1: Vec3,
    pub t2: Vec3,
    pub points: Vec<ManifoldPoint>,
    pub last_step: u64,
}

#[derive(Default)]
pub struct Physics3DSolverScratch {
    aabbs: Vec<Aabb3D>,
    is_dynamic: Vec<bool>,
    pairs: Vec<(usize, usize)>,
    raw_contacts: Vec<Contact3D>,
    reduced_contacts: Vec<Contact3D>,
    active_manifolds: Vec<(u64, u64)>,
    manifold_cache: HashMap<(u64, u64), ContactManifold>,
    non_collide_pairs: HashSet<(u64, u64)>,
    prepared_joints: Vec<PreparedJoint>,
    broadphase: BroadphaseScratch,
    step_counter: u64,
}

impl Physics3DSolverScratch {
    pub fn reset_cache(&mut self) {
        self.manifold_cache.clear();
        self.step_counter = 0;
    }

    pub fn manifold_count(&self) -> usize {
        self.manifold_cache.len()
    }
}

pub struct StepResult3D {
    pub collisions: Vec<CollisionEvent3D>,
    pub triggers: Vec<TriggerEvent3D>,
}

pub fn step_physics_3d(
    bodies: &mut [BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    gravity: Vec3,
    dt: f32,
) -> StepResult3D {
    let mut scratch = Physics3DSolverScratch::default();
    let mut collisions = Vec::new();
    let mut triggers = Vec::new();
    step_physics_3d_with_scratch(
        bodies,
        trimeshes,
        gravity,
        dt,
        &mut scratch,
        &mut collisions,
        &mut triggers,
    );
    StepResult3D {
        collisions,
        triggers,
    }
}

pub fn step_physics_3d_with_scratch(
    bodies: &mut [BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    gravity: Vec3,
    dt: f32,
    scratch: &mut Physics3DSolverScratch,
    out_collisions: &mut Vec<CollisionEvent3D>,
    out_triggers: &mut Vec<TriggerEvent3D>,
) {
    step_physics_3d_with_joints(
        bodies,
        trimeshes,
        &[],
        gravity,
        dt,
        scratch,
        out_collisions,
        out_triggers,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn step_physics_3d_with_joints(
    bodies: &mut [BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    joints: &[JointConstraint3D],
    gravity: Vec3,
    dt: f32,
    scratch: &mut Physics3DSolverScratch,
    out_collisions: &mut Vec<CollisionEvent3D>,
    out_triggers: &mut Vec<TriggerEvent3D>,
) {
    out_collisions.clear();
    out_triggers.clear();
    if dt <= 1e-6 || bodies.is_empty() {
        return;
    }

    scratch.non_collide_pairs.clear();
    for j in joints {
        if !j.collide_connected && j.body_a < bodies.len() && j.body_b < bodies.len() {
            let ka = bodies[j.body_a].id;
            let kb = bodies[j.body_b].id;
            scratch.non_collide_pairs.insert(sorted_pair(ka, kb));
        }
    }

    // Wake any body that received an external velocity impulse before stepping.
    for b in bodies.iter_mut() {
        if b.is_dynamic {
            if b.is_sleeping
                && (b.vel.length_squared() >= SLEEP_LIN_THRESH * SLEEP_LIN_THRESH
                    || b.ang_vel.length_squared() >= SLEEP_ANG_THRESH * SLEEP_ANG_THRESH)
            {
                b.wake();
            }
            if !b.is_sleeping {
                b.is_grounded = false;
                b.vel += gravity * (b.gravity_scale * dt);
                if b.damping > 0.0 {
                    b.vel *= (-b.damping * dt).exp();
                }
                if b.max_speed > 0.0 {
                    let spd = b.vel.length();
                    if spd > b.max_speed {
                        b.vel *= b.max_speed / spd;
                    }
                }
            }
            b.refresh_world_inertia();
        } else {
            b.is_grounded = false;
            b.is_sleeping = false;
            b.sleep_timer = 0.0;
        }
    }

    wake_connected_pairs(bodies, joints);

    let mut max_steps = 1u32;
    for b in bodies.iter() {
        if b.is_dynamic && !b.is_sleeping && b.collider.ccd {
            let disp = b.vel.length() * dt;
            let limit = b.min_extent() * 0.45;
            if disp > limit {
                let needed = (disp / limit).ceil() as u32;
                max_steps = max_steps.max(needed.min(128));
            }
        }
    }

    let sub_dt = dt / max_steps as f32;

    for step_idx in 0..max_steps {
        scratch.step_counter = scratch.step_counter.wrapping_add(1);
        let cur_step = scratch.step_counter;

        scratch.aabbs.clear();
        scratch.is_dynamic.clear();
        for b in bodies.iter_mut() {
            let integrate = if b.is_sleeping {
                false
            } else if max_steps > 1 && step_idx > 0 {
                b.is_dynamic && b.collider.ccd
            } else {
                b.is_dynamic || b.is_kinematic
            };
            if integrate {
                if b.is_dynamic && b.angular_damping > 0.0 {
                    b.ang_vel *= (-b.angular_damping * sub_dt).exp();
                }
                b.pos += b.vel * sub_dt;
                let ang = Vec3::new(
                    if b.lock_rotation[0] { 0.0 } else { b.ang_vel.x },
                    if b.lock_rotation[1] { 0.0 } else { b.ang_vel.y },
                    if b.lock_rotation[2] { 0.0 } else { b.ang_vel.z },
                ) * sub_dt;
                if ang.length_squared() > 1e-10 {
                    let angle = ang.length();
                    let axis = ang / angle;
                    b.rot = (glam::Quat::from_axis_angle(axis, angle) * b.rot).normalize();
                    b.refresh_world_inertia();
                }
            }
            let tb = b
                .trimesh_idx
                .and_then(|ti| trimeshes.get(ti))
                .map(|tm| tm.bounds);
            b.recompute_aabb(tb);
            scratch.aabbs.push(b.aabb);
            scratch.is_dynamic.push(b.is_dynamic);
        }

        broadphase_pairs_for_dynamic(
            &scratch.aabbs,
            &scratch.is_dynamic,
            &mut scratch.broadphase,
            &mut scratch.pairs,
        );

        scratch.active_manifolds.clear();
        let mut wake_ids: Vec<u64> = Vec::new();
        for &(ia, ib) in &scratch.pairs {
            if !layers_match(&bodies[ia].collider, &bodies[ib].collider) {
                continue;
            }
            if !bodies[ia].is_dynamic && !bodies[ib].is_dynamic {
                continue;
            }
            let key = sorted_pair(bodies[ia].id, bodies[ib].id);
            if scratch.non_collide_pairs.contains(&key) {
                continue;
            }
            if (bodies[ia].is_sleeping || !bodies[ia].is_dynamic)
                && (bodies[ib].is_sleeping || !bodies[ib].is_dynamic)
            {
                if let Some(m) = scratch.manifold_cache.get_mut(&key) {
                    m.last_step = cur_step;
                }
                continue;
            }

            scratch.raw_contacts.clear();
            detect_pair_multi(
                &bodies[ia],
                &bodies[ib],
                trimeshes,
                &mut scratch.raw_contacts,
            );
            if scratch.raw_contacts.is_empty() {
                continue;
            }
            if bodies[ia].collider.is_trigger || bodies[ib].collider.is_trigger {
                out_triggers.push(TriggerEvent3D {
                    entity_a: bodies[ia].id,
                    entity_b: bodies[ib].id,
                });
                continue;
            }

            // Wake sleeping body only when struck by an actively moving body.
            let rel_speed = (bodies[ib].vel - bodies[ia].vel).length()
                + bodies[ib].ang_vel.length() * 0.25
                + bodies[ia].ang_vel.length() * 0.25;
            if rel_speed > WAKE_SPEED_THRESH {
                if bodies[ia].is_sleeping {
                    wake_ids.push(bodies[ia].id);
                }
                if bodies[ib].is_sleeping {
                    wake_ids.push(bodies[ib].id);
                }
            }

            let deepest = scratch
                .raw_contacts
                .iter()
                .max_by(|a, b| a.depth.total_cmp(&b.depth))
                .copied()
                .unwrap();
            let normal = deepest.normal.normalize_or_zero();
            if normal.length_squared() < 1e-6 {
                continue;
            }

            out_collisions.push(CollisionEvent3D {
                entity_a: bodies[ia].id,
                entity_b: bodies[ib].id,
                normal: normal.to_array(),
                depth: deepest.depth,
            });

            scratch.reduced_contacts.clear();
            reduce_to_four_contacts(&scratch.raw_contacts, normal, &mut scratch.reduced_contacts);
            let (t1, t2) = tangent_basis(normal);

            let prev = scratch.manifold_cache.get(&key);
            let mut new_points = Vec::with_capacity(scratch.reduced_contacts.len());
            let (id_a, id_b) = (bodies[ia].id, bodies[ib].id);
            let (pos_a, rot_a, pos_b, rot_b) =
                (bodies[ia].pos, bodies[ia].rot, bodies[ib].pos, bodies[ib].rot);
            let inv_ra = rot_a.conjugate();
            let inv_rb = rot_b.conjugate();
            let flip_key = id_a > id_b;

            for c in &scratch.reduced_contacts {
                let local_a = inv_ra * (c.point - pos_a);
                let local_b = inv_rb * (c.point - pos_b);
                let mut mp = ManifoldPoint {
                    local_a: if flip_key { local_b } else { local_a },
                    local_b: if flip_key { local_a } else { local_b },
                    world_point: c.point,
                    depth: c.depth,
                    normal_impulse: 0.0,
                    t1_impulse: 0.0,
                    t2_impulse: 0.0,
                };
                if let Some(pm) = prev {
                    let check_n = if flip_key { -normal } else { normal };
                    if pm.normal.dot(check_n) > 0.85 {
                        for old in &pm.points {
                            if (old.world_point - mp.world_point).length_squared()
                                <= MANIFOLD_MATCH_DIST_SQ
                            {
                                mp.normal_impulse = old.normal_impulse;
                                mp.t1_impulse = old.t1_impulse;
                                mp.t2_impulse = old.t2_impulse;
                                break;
                            }
                        }
                    }
                }
                new_points.push(mp);
            }

            let manifold = ContactManifold {
                ia,
                ib,
                id_a: if flip_key { id_b } else { id_a },
                id_b: if flip_key { id_a } else { id_b },
                normal: if flip_key { -normal } else { normal },
                t1,
                t2,
                points: new_points,
                last_step: cur_step,
            };
            scratch.manifold_cache.insert(key, manifold);
            scratch.active_manifolds.push(key);
        }

        if !wake_ids.is_empty() {
            propagate_wake(bodies, &wake_ids, &scratch.manifold_cache);
        }

        // Warm-start contact impulses and mark grounded state.
        for &key in &scratch.active_manifolds {
            let Some(m) = scratch.manifold_cache.get_mut(&key) else {
                continue;
            };
            let (ia, ib, n) = if bodies[m.ia].id == m.id_a {
                (m.ia, m.ib, m.normal)
            } else {
                (m.ib, m.ia, -m.normal)
            };
            if bodies[ia].is_dynamic && n.y < -0.55 {
                bodies[ia].is_grounded = true;
            }
            if bodies[ib].is_dynamic && n.y > 0.55 {
                bodies[ib].is_grounded = true;
            }
            if bodies[ia].is_sleeping && bodies[ib].is_sleeping {
                continue;
            }
            for mp in &mut m.points {
                if mp.normal_impulse <= 0.0
                    && mp.t1_impulse.abs() <= 1e-6
                    && mp.t2_impulse.abs() <= 1e-6
                {
                    continue;
                }
                mp.normal_impulse *= WARM_START_FACTOR;
                mp.t1_impulse *= WARM_START_FACTOR;
                mp.t2_impulse *= WARM_START_FACTOR;
                let imp = n * mp.normal_impulse + m.t1 * mp.t1_impulse + m.t2 * mp.t2_impulse;
                apply_impulse_at(bodies, ia, ib, mp.world_point, imp);
            }
        }

        prepare_joints(bodies, joints, &mut scratch.prepared_joints);

        for _iter in 0..PGS_ITERATIONS {
            for &key in &scratch.active_manifolds {
                if let Some(m) = scratch.manifold_cache.get_mut(&key) {
                    resolve_manifold_velocity(bodies, m);
                }
            }
            for j in &scratch.prepared_joints {
                solve_joint_velocity(bodies, j, sub_dt);
            }
        }

        for &key in &scratch.active_manifolds {
            if let Some(m) = scratch.manifold_cache.get(&key) {
                positional_correction_manifold(bodies, m);
            }
        }
        for j in &scratch.prepared_joints {
            solve_joint_position(bodies, j);
        }

        scratch.manifold_cache.retain(|_, m| m.last_step == cur_step);
    }

    for b in bodies.iter_mut() {
        if !b.is_dynamic || !b.allow_sleep {
            b.sleep_timer = 0.0;
            continue;
        }
        if b.is_sleeping {
            continue;
        }
        if b.vel.length() < SLEEP_LIN_THRESH && b.ang_vel.length() < SLEEP_ANG_THRESH {
            b.sleep_timer += dt;
            if b.sleep_timer > SLEEP_TIME_THRESH {
                b.is_sleeping = true;
                b.vel = Vec3::ZERO;
                b.ang_vel = Vec3::ZERO;
            }
        } else {
            b.sleep_timer = 0.0;
        }
    }
}

fn sorted_pair(a: u64, b: u64) -> (u64, u64) {
    if a < b { (a, b) } else { (b, a) }
}

fn tangent_basis(n: Vec3) -> (Vec3, Vec3) {
    let t1 = n.any_orthonormal_vector();
    let t2 = n.cross(t1).normalize_or_zero();
    (t1, t2)
}

fn propagate_wake(
    bodies: &mut [BodyState3D],
    seeds: &[u64],
    cache: &HashMap<(u64, u64), ContactManifold>,
) {
    let mut to_wake: HashSet<u64> = seeds.iter().copied().collect();
    let mut queue: Vec<u64> = seeds.to_vec();
    while let Some(id) = queue.pop() {
        for &(a, b) in cache.keys() {
            let neighbor = if a == id {
                Some(b)
            } else if b == id {
                Some(a)
            } else {
                None
            };
            if let Some(nid) = neighbor
                && to_wake.insert(nid)
            {
                queue.push(nid);
            }
        }
    }
    for b in bodies.iter_mut() {
        if b.is_dynamic && to_wake.contains(&b.id) {
            b.wake();
        }
    }
}

fn detect_pair_multi(
    a: &BodyState3D,
    b: &BodyState3D,
    trimeshes: &[Arc<TriMeshBvh>],
    out: &mut Vec<Contact3D>,
) {
    if a.collider.shape == ColliderShape3D::TriMesh && b.collider.shape == ColliderShape3D::TriMesh {
        return;
    }
    let sa = a.scaled_shape();
    let sb = b.scaled_shape();
    if a.collider.shape == ColliderShape3D::TriMesh {
        let Some(tm) = a.trimesh_idx.and_then(|ti| trimeshes.get(ti)) else {
            return;
        };
        let start = out.len();
        collide_shape_vs_trimesh_multi(
            &sb,
            b.world_center(),
            b.rot,
            b.aabb,
            tm,
            a.pos,
            a.rot,
            a.scale,
            0,
            out,
        );
        for c in &mut out[start..] {
            c.normal = -c.normal;
        }
        return;
    }
    if b.collider.shape == ColliderShape3D::TriMesh {
        let Some(tm) = b.trimesh_idx.and_then(|ti| trimeshes.get(ti)) else {
            return;
        };
        collide_shape_vs_trimesh_multi(
            &sa,
            a.world_center(),
            a.rot,
            a.aabb,
            tm,
            b.pos,
            b.rot,
            b.scale,
            0,
            out,
        );
        return;
    }
    collide_convex_pair_multi(
        &sa,
        a.world_center(),
        a.rot,
        &sb,
        b.world_center(),
        b.rot,
        0,
        out,
    );
}

fn effective_mass(
    inv_ma: f32,
    inv_ia: Mat3,
    ra: Vec3,
    inv_mb: f32,
    inv_ib: Mat3,
    rb: Vec3,
    dir: Vec3,
) -> f32 {
    let ra_n = ra.cross(dir);
    let rb_n = rb.cross(dir);
    inv_ma + inv_mb + dir.dot((inv_ia * ra_n).cross(ra) + (inv_ib * rb_n).cross(rb))
}

fn apply_impulse_at(
    bodies: &mut [BodyState3D],
    ia: usize,
    ib: usize,
    world_point: Vec3,
    impulse: Vec3,
) {
    if bodies[ia].is_dynamic && !bodies[ia].is_sleeping {
        let ra = world_point - bodies[ia].pos;
        bodies[ia].vel -= impulse * bodies[ia].inv_mass;
        bodies[ia].ang_vel -= bodies[ia].inv_inertia_world * ra.cross(impulse);
    }
    if bodies[ib].is_dynamic && !bodies[ib].is_sleeping {
        let rb = world_point - bodies[ib].pos;
        bodies[ib].vel += impulse * bodies[ib].inv_mass;
        bodies[ib].ang_vel += bodies[ib].inv_inertia_world * rb.cross(impulse);
    }
}

fn resolve_manifold_velocity(bodies: &mut [BodyState3D], m: &mut ContactManifold) {
    let (ia, ib, n) = if bodies[m.ia].id == m.id_a {
        (m.ia, m.ib, m.normal)
    } else {
        (m.ib, m.ia, -m.normal)
    };
    if bodies[ia].is_sleeping && bodies[ib].is_sleeping {
        return;
    }

    let inv_ma = if bodies[ia].is_dynamic && !bodies[ia].is_sleeping {
        bodies[ia].inv_mass
    } else {
        0.0
    };
    let inv_mb = if bodies[ib].is_dynamic && !bodies[ib].is_sleeping {
        bodies[ib].inv_mass
    } else {
        0.0
    };
    if inv_ma + inv_mb <= 1e-7 {
        return;
    }
    let inv_ia = if bodies[ia].is_dynamic && !bodies[ia].is_sleeping {
        bodies[ia].inv_inertia_world
    } else {
        Mat3::ZERO
    };
    let inv_ib = if bodies[ib].is_dynamic && !bodies[ib].is_sleeping {
        bodies[ib].inv_inertia_world
    } else {
        Mat3::ZERO
    };
    let e_base = bodies[ia]
        .collider
        .restitution
        .max(bodies[ib].collider.restitution)
        .clamp(0.0, 1.0);
    let mu = (bodies[ia].collider.friction * bodies[ib].collider.friction).sqrt();
    let t1 = m.t1;
    let t2 = m.t2;

    for mp in &mut m.points {
        let ra = mp.world_point - bodies[ia].pos;
        let rb = mp.world_point - bodies[ib].pos;

        let va = bodies[ia].vel + bodies[ia].ang_vel.cross(ra);
        let vb = bodies[ib].vel + bodies[ib].ang_vel.cross(rb);
        let rel_vel = vb - va;
        let vel_along_n = rel_vel.dot(n);

        let k_n = effective_mass(inv_ma, inv_ia, ra, inv_mb, inv_ib, rb, n);
        if k_n > 1e-7 {
            let e = if vel_along_n < -0.5 { e_base } else { 0.0 };
            let dj_raw = -(vel_along_n * (1.0 + e)) / k_n;
            let new_jn = (mp.normal_impulse + dj_raw).max(0.0);
            let dj = new_jn - mp.normal_impulse;
            mp.normal_impulse = new_jn;
            if dj.abs() > 1e-9 {
                apply_impulse_at(bodies, ia, ib, mp.world_point, n * dj);
            }
        }

        let max_f = mu * mp.normal_impulse;
        if max_f > 0.0 {
            for (tangent, acc_imp) in [(t1, &mut mp.t1_impulse), (t2, &mut mp.t2_impulse)] {
                let va_t = bodies[ia].vel + bodies[ia].ang_vel.cross(ra);
                let vb_t = bodies[ib].vel + bodies[ib].ang_vel.cross(rb);
                let vt = (vb_t - va_t).dot(tangent);
                let k_t = effective_mass(inv_ma, inv_ia, ra, inv_mb, inv_ib, rb, tangent);
                if k_t > 1e-7 {
                    let djt_raw = -vt / k_t;
                    let new_jt = (*acc_imp + djt_raw).clamp(-max_f, max_f);
                    let djt = new_jt - *acc_imp;
                    *acc_imp = new_jt;
                    if djt.abs() > 1e-9 {
                        apply_impulse_at(bodies, ia, ib, mp.world_point, tangent * djt);
                    }
                }
            }
        }
    }
}

fn positional_correction_manifold(bodies: &mut [BodyState3D], m: &ContactManifold) {
    let (ia, ib, n) = if bodies[m.ia].id == m.id_a {
        (m.ia, m.ib, m.normal)
    } else {
        (m.ib, m.ia, -m.normal)
    };
    if bodies[ia].is_sleeping && bodies[ib].is_sleeping {
        return;
    }
    let inv_ma = if bodies[ia].is_dynamic && !bodies[ia].is_sleeping {
        bodies[ia].inv_mass
    } else {
        0.0
    };
    let inv_mb = if bodies[ib].is_dynamic && !bodies[ib].is_sleeping {
        bodies[ib].inv_mass
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    if inv_sum <= 1e-7 {
        return;
    }
    let max_depth = m
        .points
        .iter()
        .map(|p| p.depth)
        .fold(0.0_f32, f32::max);
    let slop = 0.002;
    let percent = 0.45;
    let corr_mag = ((max_depth - slop).max(0.0) / inv_sum) * percent;
    if corr_mag <= 1e-7 {
        return;
    }
    let corr = n * corr_mag;
    if inv_ma > 0.0 {
        bodies[ia].pos -= corr * inv_ma;
    }
    if inv_mb > 0.0 {
        bodies[ib].pos += corr * inv_mb;
    }
}
