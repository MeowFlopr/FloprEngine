use crate::bvh::{TriMeshBvh, ray_aabb};
use crate::shapes::{Aabb3D, BodyState3D, ColliderShape3D, RaycastHit3D};
use glam::{Quat, Vec3};

pub fn raycast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[TriMeshBvh],
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
    include_triggers: bool,
) -> Option<RaycastHit3D> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return None;
    }
    let mut best_t = max_dist.max(0.01);
    let mut best: Option<RaycastHit3D> = None;

    for b in bodies {
        if Some(b.id) == ignore_id {
            continue;
        }
        if !include_triggers && b.collider.is_trigger {
            continue;
        }
        if (b.collider.layer & mask) == 0 {
            continue;
        }
        if ray_aabb(origin, d, b.aabb, best_t).is_none() {
            continue;
        }

        let hit = match b.scaled_shape() {
            ColliderShape3D::Sphere { radius } => ray_sphere(origin, d, b.world_center(), radius, best_t),
            ColliderShape3D::Box { half_extents } => {
                ray_obb(origin, d, b.world_center(), b.rot, Vec3::from_array(half_extents), best_t)
            }
            ColliderShape3D::Capsule {
                radius,
                half_height,
            } => ray_capsule(origin, d, b.world_center(), b.rot, radius, half_height, best_t),
            ColliderShape3D::Cylinder {
                radius,
                half_height,
            } => ray_capsule(origin, d, b.world_center(), b.rot, radius, half_height, best_t),
            ColliderShape3D::TriMesh => {
                if let Some(tm) = b.trimesh_idx.and_then(|ti| trimeshes.get(ti)) {
                    let inv_rot = b.rot.conjugate();
                    let inv_scale = Vec3::new(
                        1.0 / b.scale.x.abs().max(0.01),
                        1.0 / b.scale.y.abs().max(0.01),
                        1.0 / b.scale.z.abs().max(0.01),
                    );
                    let lo = (inv_rot * (origin - b.pos)) * inv_scale;
                    let ld_raw = (inv_rot * d) * inv_scale;
                    let len = ld_raw.length();
                    if len > 1e-6 {
                        tm.raycast(lo, ld_raw / len, best_t * len).map(|(lt, ln)| {
                            let wt = lt / len;
                            let wn = (b.rot * (ln * inv_scale)).normalize_or_zero();
                            (wt, wn)
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        };

        if let Some((t, n)) = hit
            && t < best_t
        {
            best_t = t;
            best = Some(RaycastHit3D {
                entity_id: b.id,
                point: (origin + d * t).to_array(),
                normal: n.to_array(),
                distance: t,
            });
        }
    }
    best
}

pub fn overlap_sphere_3d(
    bodies: &[BodyState3D],
    center: Vec3,
    radius: f32,
    mask: u32,
    include_triggers: bool,
) -> Vec<u64> {
    let probe_aabb = Aabb3D::from_center_half(center, Vec3::splat(radius + 0.05));
    let mut out = Vec::new();
    for b in bodies {
        if !include_triggers && b.collider.is_trigger {
            continue;
        }
        if (b.collider.layer & mask) == 0 || !probe_aabb.intersects(&b.aabb) {
            continue;
        }
        let hit = match b.scaled_shape() {
            ColliderShape3D::Sphere { radius: r2 } => {
                (b.world_center() - center).length_squared() <= (radius + r2).powi(2)
            }
            ColliderShape3D::Box { half_extents } => {
                let local = b.rot.conjugate() * (center - b.world_center());
                let half = Vec3::from_array(half_extents);
                let clamped = local.clamp(-half, half);
                (local - clamped).length_squared() <= radius * radius
            }
            _ => probe_aabb.intersects(&b.aabb),
        };
        if hit {
            out.push(b.id);
        }
    }
    out
}

pub fn sphere_cast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[TriMeshBvh],
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
) -> Option<RaycastHit3D> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return None;
    }
    let step = (radius * 0.5).max(0.1);
    let steps = ((max_dist / step).ceil() as usize).clamp(1, 128);
    for i in 0..=steps {
        let t = (i as f32 * step).min(max_dist);
        let p = origin + d * t;
        let hits = overlap_sphere_3d(bodies, p, radius, mask, false);
        for id in hits {
            if Some(id) == ignore_id {
                continue;
            }
            if let Some(hit) = raycast_3d(bodies, trimeshes, origin, d, max_dist, mask, ignore_id, false) {
                return Some(hit);
            }
            return Some(RaycastHit3D {
                entity_id: id,
                point: p.to_array(),
                normal: (-d).to_array(),
                distance: t,
            });
        }
    }
    None
}

fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32, max_t: f32) -> Option<(f32, Vec3)> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.dot(oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t >= 0.0 && t <= max_t {
        let pt = origin + dir * t;
        Some((t, (pt - center).normalize_or_zero()))
    } else {
        None
    }
}

fn ray_obb(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    rot: Quat,
    half: Vec3,
    max_t: f32,
) -> Option<(f32, Vec3)> {
    let inv = rot.conjugate();
    let lo = inv * (origin - center);
    let ld = inv * dir;
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    let mut hit_normal = Vec3::Y;

    for axis in 0..3 {
        let o = lo[axis];
        let d = ld[axis];
        if d.abs() < 1e-8 {
            if o < -half[axis] || o > half[axis] {
                return None;
            }
        } else {
            let inv_d = 1.0 / d;
            let mut t1 = (-half[axis] - o) * inv_d;
            let mut t2 = (half[axis] - o) * inv_d;
            let mut n_sign = -1.0_f32;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
                n_sign = 1.0;
            }
            if t1 > tmin {
                tmin = t1;
                hit_normal = Vec3::ZERO;
                hit_normal[axis] = n_sign;
            }
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some((tmin, (rot * hit_normal).normalize_or_zero()))
}

fn ray_capsule(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    rot: Quat,
    radius: f32,
    half_height: f32,
    max_t: f32,
) -> Option<(f32, Vec3)> {
    let mut best: Option<(f32, Vec3)> = None;
    let axis = rot * Vec3::Y;
    for t_sample in [-1.0_f32, 0.0, 1.0] {
        let c = center + axis * (half_height * t_sample);
        if let Some((t, n)) = ray_sphere(origin, dir, c, radius, max_t)
            && best.is_none_or(|(bt, _)| t < bt)
        {
            best = Some((t, n));
        }
    }
    best
}
