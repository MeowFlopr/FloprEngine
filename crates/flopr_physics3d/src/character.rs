use crate::bvh::TriMeshBvh;
use crate::narrowphase::{collide_convex_pair, collide_shape_vs_trimesh};
use crate::shapes::{
    Aabb3D, BodyState3D, CharacterController3D, ColliderShape3D, Contact3D, layers_match,
};
use glam::{Quat, Vec3, Vec3Swizzles};

fn capsule_contact_at(
    pos: Vec3,
    radius: f32,
    half_height: f32,
    self_id: u64,
    self_layer: u32,
    self_mask: u32,
    bodies: &[BodyState3D],
    trimeshes: &[TriMeshBvh],
) -> Vec<(u64, Contact3D)> {
    let shape = ColliderShape3D::Capsule {
        radius,
        half_height,
    };
    let aabb = Aabb3D::from_center_half(
        pos,
        Vec3::new(radius, half_height + radius, radius) + Vec3::splat(0.05),
    );
    let mut hits = Vec::new();
    for b in bodies {
        if b.id == self_id || b.collider.is_trigger {
            continue;
        }
        if (self_layer & b.collider.mask) == 0 || (b.collider.layer & self_mask) == 0 {
            continue;
        }
        if !aabb.intersects(&b.aabb) {
            continue;
        }
        let contact = if b.collider.shape == ColliderShape3D::TriMesh {
            b.trimesh_idx.and_then(|ti| trimeshes.get(ti)).and_then(|tm| {
                collide_shape_vs_trimesh(shape, pos, Quat::IDENTITY, aabb, tm, b.pos, b.rot, b.scale)
            })
        } else {
            collide_convex_pair(
                shape,
                pos,
                Quat::IDENTITY,
                b.scaled_shape(),
                b.world_center(),
                b.rot,
            )
        };
        if let Some(c) = contact {
            hits.push((b.id, c));
        }
    }
    let _ = layers_match;
    hits
}

/// Sweeps a capsule character controller with horizontal slide, stair step-up, and vertical settle.
///
/// NOTE: `Contact3D.normal` points from the capsule toward the obstacle, so `-c.normal` pushes out.
pub fn move_and_slide_3d(
    start_pos: Vec3,
    velocity: Vec3,
    ctrl: &mut CharacterController3D,
    self_id: u64,
    layer: u32,
    mask: u32,
    bodies: &[BodyState3D],
    trimeshes: &[TriMeshBvh],
    dt: f32,
) -> (Vec3, Vec3) {
    if !ctrl.enabled || dt <= 1e-6 {
        return (start_pos, velocity);
    }

    let r = ctrl.radius.max(0.05) + ctrl.skin_width.max(0.0);
    let hh = ctrl.half_height.max(0.05);
    let min_ground_ny = ctrl.max_slope_deg.clamp(1.0, 89.0).to_radians().cos();

    let mut pos = start_pos;
    let mut vel = velocity;
    let was_grounded = ctrl.is_grounded;
    ctrl.is_grounded = false;
    ctrl.ground_normal = [0.0, 1.0, 0.0];

    let horiz_len = Vec3::new(vel.x, 0.0, vel.z).length() * dt;
    let vert_len = (vel.y * dt).abs();
    let max_step = (r * 0.45).max(0.05);
    let substeps = ((horiz_len.max(vert_len) / max_step).ceil() as u32).clamp(1, 16);
    let sub_dt = dt / substeps as f32;
    let mut any_grounded = false;

    for _ in 0..substeps {
        let step_was_grounded = was_grounded || any_grounded;
        ctrl.is_grounded = false;

        let horiz_disp = Vec3::new(vel.x, 0.0, vel.z) * sub_dt;
        let mut vert_disp = Vec3::new(0.0, vel.y, 0.0) * sub_dt;

        let mut target = pos + horiz_disp;
        let mut blocked_horiz = false;
        for _ in 0..4 {
            let contacts =
                capsule_contact_at(target, r, hh, self_id, layer, mask, bodies, trimeshes);
            if contacts.is_empty() {
                break;
            }
            let mut moved = false;
            for &(_, c) in &contacts {
                let push_dir = -c.normal.normalize_or_zero();
                if push_dir.y >= min_ground_ny && vel.y <= 0.05 {
                    ctrl.is_grounded = true;
                    ctrl.ground_normal = push_dir.to_array();
                } else if push_dir.y < min_ground_ny {
                    blocked_horiz = true;
                }
                if c.depth > 1e-4 {
                    target += push_dir * c.depth;
                    moved = true;
                }
                let vn = vel.dot(push_dir);
                if vn < 0.0 {
                    vel -= push_dir * vn;
                }
            }
            if !moved {
                break;
            }
        }

        if blocked_horiz
            && step_was_grounded
            && ctrl.step_height > 0.01
            && horiz_disp.length_squared() > 1e-7
        {
            let raised = pos + Vec3::Y * ctrl.step_height;
            let head_hits =
                capsule_contact_at(raised, r, hh, self_id, layer, mask, bodies, trimeshes);
            if head_hits.is_empty() {
                let mut stepped = raised + horiz_disp;
                for _ in 0..3 {
                    let sc = capsule_contact_at(
                        stepped, r, hh, self_id, layer, mask, bodies, trimeshes,
                    );
                    if sc.is_empty() {
                        break;
                    }
                    for &(_, c) in &sc {
                        stepped += (-c.normal.normalize_or_zero()) * c.depth;
                    }
                }
                let mut grounded_step = stepped;
                let mut landed = false;
                let drop_step = (ctrl.step_height + 0.05) * 0.25;
                for _ in 0..4 {
                    let probe = grounded_step - Vec3::Y * drop_step;
                    let down_hits =
                        capsule_contact_at(probe, r, hh, self_id, layer, mask, bodies, trimeshes);
                    if down_hits.is_empty() {
                        grounded_step = probe;
                        continue;
                    }
                    let mut settled = probe;
                    let mut hit_ground = false;
                    for (_, c) in down_hits {
                        let push_dir = -c.normal.normalize_or_zero();
                        settled += push_dir * c.depth;
                        if push_dir.y >= min_ground_ny && vel.y <= 0.05 {
                            hit_ground = true;
                            ctrl.is_grounded = true;
                            ctrl.ground_normal = push_dir.to_array();
                        }
                    }
                    grounded_step = settled;
                    landed = hit_ground || grounded_step.y > pos.y + 1e-4;
                    break;
                }
                if landed
                    && (grounded_step.xz() - pos.xz()).length_squared()
                        > (target.xz() - pos.xz()).length_squared()
                {
                    target = grounded_step;
                    vel = Vec3::new(velocity.x, vel.y.max(0.0), velocity.z);
                    vert_disp = Vec3::new(0.0, vel.y, 0.0) * sub_dt;
                }
            }
        }

        if vel.y > 0.05 {
            ctrl.is_grounded = false;
        }
        pos = target + vert_disp;
        for _ in 0..4 {
            let contacts = capsule_contact_at(pos, r, hh, self_id, layer, mask, bodies, trimeshes);
            if contacts.is_empty() {
                break;
            }
            let mut moved = false;
            for &(_, c) in &contacts {
                let push_dir = -c.normal.normalize_or_zero();
                if push_dir.y >= min_ground_ny {
                    ctrl.is_grounded = true;
                    ctrl.ground_normal = push_dir.to_array();
                }
                if c.depth > 1e-4 {
                    pos += push_dir * c.depth;
                    moved = true;
                }
                let vn = vel.dot(push_dir);
                if vn < 0.0 {
                    vel -= push_dir * vn;
                }
            }
            if !moved {
                break;
            }
        }
        any_grounded |= ctrl.is_grounded;
    }

    if !ctrl.is_grounded && (was_grounded || any_grounded) && vel.y <= 0.05 && ctrl.ground_snap > 0.005 {
        let snap_probe = pos - Vec3::Y * ctrl.ground_snap;
        let contacts = capsule_contact_at(snap_probe, r, hh, self_id, layer, mask, bodies, trimeshes);
        for (_, c) in contacts {
            let push_dir = -c.normal.normalize_or_zero();
            if push_dir.y >= min_ground_ny {
                pos = snap_probe + push_dir * c.depth;
                vel.y = 0.0;
                ctrl.is_grounded = true;
                ctrl.ground_normal = push_dir.to_array();
                break;
            }
        }
    }

    (pos, vel)
}
