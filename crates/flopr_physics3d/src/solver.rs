use crate::broadphase::broadphase_pairs;
use crate::narrowphase::{collide_convex_pair, collide_shape_vs_trimesh};
use crate::shapes::{
    Aabb3D, BodyState3D, ColliderShape3D, CollisionEvent3D, Contact3D, TriggerEvent3D, layers_match,
};
use crate::bvh::TriMeshBvh;
use glam::Vec3;

pub struct StepResult3D {
    pub collisions: Vec<CollisionEvent3D>,
    pub triggers: Vec<TriggerEvent3D>,
}

pub fn step_physics_3d(
    bodies: &mut [BodyState3D],
    trimeshes: &[TriMeshBvh],
    gravity: Vec3,
    dt: f32,
) -> StepResult3D {
    if dt <= 1e-6 || bodies.is_empty() {
        return StepResult3D {
            collisions: Vec::new(),
            triggers: Vec::new(),
        };
    }

    for b in bodies.iter_mut() {
        b.is_grounded = false;
        if b.is_dynamic {
            b.vel += gravity * (b.gravity_scale * dt);
            if b.damping > 0.0 {
                let damp = (1.0 - b.damping * dt).clamp(0.0, 1.0);
                b.vel *= damp;
            }
            if b.max_speed > 0.0 {
                let spd = b.vel.length();
                if spd > b.max_speed {
                    b.vel *= b.max_speed / spd;
                }
            }
        }
    }

    // Substep all bodies whenever any CCD-enabled dynamic body would move more than 45% of its smallest half-extent.
    let mut max_steps = 1u32;
    for b in bodies.iter() {
        if b.is_dynamic && b.collider.ccd {
            let disp = b.vel.length() * dt;
            let limit = b.min_extent() * 0.45;
            if disp > limit {
                let needed = (disp / limit).ceil() as u32;
                max_steps = max_steps.max(needed.min(128));
            }
        }
    }

    let sub_dt = dt / max_steps as f32;
    let mut collisions = Vec::new();
    let mut triggers = Vec::new();

    for step_idx in 0..max_steps {
        for b in bodies.iter_mut() {
            let integrate = if max_steps > 1 && step_idx > 0 {
                b.is_dynamic && b.collider.ccd
            } else {
                b.is_dynamic || b.is_kinematic
            };
            if integrate {
                b.pos += b.vel * sub_dt;
                let ang = b.ang_vel * sub_dt;
                if ang.length_squared() > 1e-9 {
                    let locked_ang = Vec3::new(
                        if b.lock_rotation[0] { 0.0 } else { ang.x },
                        if b.lock_rotation[1] { 0.0 } else { ang.y },
                        if b.lock_rotation[2] { 0.0 } else { ang.z },
                    );
                    if locked_ang.length_squared() > 1e-9 {
                        let angle = locked_ang.length();
                        let axis = locked_ang / angle;
                        b.rot = (glam::Quat::from_axis_angle(axis, angle) * b.rot).normalize();
                    }
                }
            }
            let tb = b
                .trimesh_idx
                .and_then(|ti| trimeshes.get(ti))
                .map(|tm| tm.bounds);
            b.recompute_aabb(tb);
        }

        let aabbs: Vec<Aabb3D> = bodies.iter().map(|b| b.aabb).collect();
        let pairs = broadphase_pairs(&aabbs);

        let mut active_contacts: Vec<(usize, usize, Contact3D)> = Vec::new();
        for (ia, ib) in pairs {
            if !layers_match(&bodies[ia].collider, &bodies[ib].collider) {
                continue;
            }
            if !bodies[ia].is_dynamic && !bodies[ib].is_dynamic {
                continue;
            }
            let contact = detect_pair(&bodies[ia], &bodies[ib], trimeshes);
            let Some(c) = contact else {
                continue;
            };
            if bodies[ia].collider.is_trigger || bodies[ib].collider.is_trigger {
                triggers.push(TriggerEvent3D {
                    entity_a: bodies[ia].id,
                    entity_b: bodies[ib].id,
                });
                continue;
            }
            collisions.push(CollisionEvent3D {
                entity_a: bodies[ia].id,
                entity_b: bodies[ib].id,
                normal: c.normal.to_array(),
                depth: c.depth,
            });
            active_contacts.push((ia, ib, c));
        }

        for _iter in 0..4 {
            for &(ia, ib, c) in &active_contacts {
                resolve_contact_pair(bodies, ia, ib, c);
            }
        }
        for &(ia, ib, c) in &active_contacts {
            positional_correction(bodies, ia, ib, c);
        }
    }

    StepResult3D {
        collisions,
        triggers,
    }
}

fn detect_pair(a: &BodyState3D, b: &BodyState3D, trimeshes: &[TriMeshBvh]) -> Option<Contact3D> {
    if a.collider.shape == ColliderShape3D::TriMesh && b.collider.shape == ColliderShape3D::TriMesh {
        return None;
    }
    if a.collider.shape == ColliderShape3D::TriMesh {
        let tm = trimeshes.get(a.trimesh_idx?)?;
        let c = collide_shape_vs_trimesh(
            b.scaled_shape(),
            b.world_center(),
            b.rot,
            b.aabb,
            tm,
            a.pos,
            a.rot,
            a.scale,
        )?;
        return Some(Contact3D {
            normal: -c.normal,
            depth: c.depth,
            point: c.point,
        });
    }
    if b.collider.shape == ColliderShape3D::TriMesh {
        let tm = trimeshes.get(b.trimesh_idx?)?;
        return collide_shape_vs_trimesh(
            a.scaled_shape(),
            a.world_center(),
            a.rot,
            a.aabb,
            tm,
            b.pos,
            b.rot,
            b.scale,
        );
    }
    collide_convex_pair(
        a.scaled_shape(),
        a.world_center(),
        a.rot,
        b.scaled_shape(),
        b.world_center(),
        b.rot,
    )
}

fn resolve_contact_pair(bodies: &mut [BodyState3D], ia: usize, ib: usize, c: Contact3D) {
    let inv_ma = if bodies[ia].is_dynamic {
        bodies[ia].inv_mass
    } else {
        0.0
    };
    let inv_mb = if bodies[ib].is_dynamic {
        bodies[ib].inv_mass
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    if inv_sum <= 1e-7 {
        return;
    }

    let n = c.normal.normalize_or_zero();
    if bodies[ia].is_dynamic && n.y < -0.55 {
        bodies[ia].is_grounded = true;
    }
    if bodies[ib].is_dynamic && n.y > 0.55 {
        bodies[ib].is_grounded = true;
    }

    let rel_vel = bodies[ib].vel - bodies[ia].vel;
    let vel_along_n = rel_vel.dot(n);
    if vel_along_n > 0.0 {
        return;
    }

    let e = bodies[ia].collider.restitution.max(bodies[ib].collider.restitution).clamp(0.0, 1.0);
    let j = -(1.0 + e) * vel_along_n / inv_sum;
    let impulse = n * j;

    if bodies[ia].is_dynamic {
        bodies[ia].vel -= impulse * inv_ma;
    }
    if bodies[ib].is_dynamic {
        bodies[ib].vel += impulse * inv_mb;
    }

    let rel_after = bodies[ib].vel - bodies[ia].vel;
    let tangent = rel_after - n * rel_after.dot(n);
    let t_len = tangent.length();
    if t_len > 1e-5 {
        let t_dir = tangent / t_len;
        let mu = (bodies[ia].collider.friction * bodies[ib].collider.friction).sqrt();
        let jt = (-rel_after.dot(t_dir) / inv_sum).clamp(-j * mu, j * mu);
        let f_imp = t_dir * jt;
        if bodies[ia].is_dynamic {
            bodies[ia].vel -= f_imp * inv_ma;
        }
        if bodies[ib].is_dynamic {
            bodies[ib].vel += f_imp * inv_mb;
        }
    }
}

fn positional_correction(bodies: &mut [BodyState3D], ia: usize, ib: usize, c: Contact3D) {
    let inv_ma = if bodies[ia].is_dynamic {
        bodies[ia].inv_mass
    } else {
        0.0
    };
    let inv_mb = if bodies[ib].is_dynamic {
        bodies[ib].inv_mass
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    if inv_sum <= 1e-7 {
        return;
    }
    let slop = 0.002;
    let percent = 0.82;
    let corr_mag = ((c.depth - slop).max(0.0) / inv_sum) * percent;
    let corr = c.normal.normalize_or_zero() * corr_mag;
    if bodies[ia].is_dynamic {
        bodies[ia].pos -= corr * inv_ma;
    }
    if bodies[ib].is_dynamic {
        bodies[ib].pos += corr * inv_mb;
    }
}
