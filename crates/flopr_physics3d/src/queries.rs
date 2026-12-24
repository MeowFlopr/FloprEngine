use crate::bvh::{TriMeshBvh, ray_aabb, ray_tri};
use crate::convex_hull::build_convex_hull;
use crate::narrowphase::collide_convex_pair;
use crate::shapes::{
    Aabb3D, BodyState3D, ColliderShape3D, MAX_COMPOUND_DEPTH, RaycastHit3D,
};
use glam::{Quat, Vec3};
use std::sync::Arc;

#[allow(clippy::too_many_arguments)]
pub fn raycast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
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

        let shape = b.scaled_shape();
        let hit = raycast_body_shape(b, &shape, trimeshes, origin, d, best_t, 0);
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

#[allow(clippy::too_many_arguments)]
pub fn raycast_all_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
    include_triggers: bool,
) -> Vec<RaycastHit3D> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return Vec::new();
    }
    let limit = max_dist.max(0.01);
    let mut hits = Vec::new();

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
        if ray_aabb(origin, d, b.aabb, limit).is_none() {
            continue;
        }
        let shape = b.scaled_shape();
        if let Some((t, n)) = raycast_body_shape(b, &shape, trimeshes, origin, d, limit, 0) {
            hits.push(RaycastHit3D {
                entity_id: b.id,
                point: (origin + d * t).to_array(),
                normal: n.to_array(),
                distance: t,
            });
        }
    }
    hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    hits
}

fn raycast_body_shape(
    b: &BodyState3D,
    shape: &ColliderShape3D,
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    d: Vec3,
    max_t: f32,
    depth: usize,
) -> Option<(f32, Vec3)> {
    raycast_shape_at(
        shape,
        b.world_center(),
        b.rot,
        b.pos,
        b.scale,
        b.trimesh_idx,
        trimeshes,
        origin,
        d,
        max_t,
        depth,
    )
}

#[allow(clippy::too_many_arguments)]
fn raycast_shape_at(
    shape: &ColliderShape3D,
    center: Vec3,
    rot: Quat,
    body_pos: Vec3,
    body_scale: Vec3,
    trimesh_idx: Option<usize>,
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    d: Vec3,
    max_t: f32,
    depth: usize,
) -> Option<(f32, Vec3)> {
    if depth >= MAX_COMPOUND_DEPTH {
        return None;
    }
    match shape {
        ColliderShape3D::Sphere { radius } => ray_sphere(origin, d, center, *radius, max_t),
        ColliderShape3D::Box { half_extents } => {
            ray_obb(origin, d, center, rot, Vec3::from_array(*half_extents), max_t)
        }
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => ray_capsule(origin, d, center, rot, *radius, *half_height, max_t),
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => ray_cylinder(origin, d, center, rot, *radius, *half_height, max_t),
        ColliderShape3D::ConvexHull(pts) => ray_convex_hull(origin, d, center, rot, pts, max_t),
        ColliderShape3D::Compound(children) => {
            let mut best_t = max_t;
            let mut best: Option<(f32, Vec3)> = None;
            for sub in children {
                let cp = center + rot * sub.local_pos;
                let cr = (rot * sub.local_rot).normalize();
                if let Some((t, n)) = raycast_shape_at(
                    &sub.shape,
                    cp,
                    cr,
                    cp,
                    Vec3::ONE,
                    None,
                    trimeshes,
                    origin,
                    d,
                    best_t,
                    depth + 1,
                ) && t < best_t
                {
                    best_t = t;
                    best = Some((t, n));
                }
            }
            best
        }
        ColliderShape3D::TriMesh => {
            if let Some(tm) = trimesh_idx.and_then(|ti| trimeshes.get(ti)) {
                let inv_rot = rot.conjugate();
                let inv_scale = Vec3::new(
                    1.0 / body_scale.x.abs().max(0.01),
                    1.0 / body_scale.y.abs().max(0.01),
                    1.0 / body_scale.z.abs().max(0.01),
                );
                let lo = (inv_rot * (origin - body_pos)) * inv_scale;
                let ld_raw = (inv_rot * d) * inv_scale;
                let len = ld_raw.length();
                if len > 1e-6 {
                    tm.raycast(lo, ld_raw / len, max_t * len).map(|(lt, ln)| {
                        let wt = lt / len;
                        let wn = (rot * (ln * inv_scale)).normalize_or_zero();
                        (wt, wn)
                    })
                } else {
                    None
                }
            } else {
                None
            }
        }
    }
}

pub fn overlap_sphere_3d(
    bodies: &[BodyState3D],
    center: Vec3,
    radius: f32,
    mask: u32,
    include_triggers: bool,
) -> Vec<u64> {
    overlap_sphere_with_meshes_3d(bodies, &[], center, radius, mask, include_triggers)
}

/// Refine mesh broad-phase hits against exact shape geometry, not just bounding boxes.
pub fn overlap_sphere_with_meshes_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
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
        let shape = b.scaled_shape();
        if sphere_overlaps_shape(
            center,
            radius,
            probe_aabb,
            &shape,
            b.world_center(),
            b.rot,
            b.pos,
            b.scale,
            b.trimesh_idx,
            trimeshes,
            0,
        ) {
            out.push(b.id);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn sphere_overlaps_shape(
    center: Vec3,
    radius: f32,
    probe_aabb: Aabb3D,
    shape: &ColliderShape3D,
    shape_center: Vec3,
    shape_rot: Quat,
    body_pos: Vec3,
    body_scale: Vec3,
    trimesh_idx: Option<usize>,
    trimeshes: &[Arc<TriMeshBvh>],
    depth: usize,
) -> bool {
    if depth >= MAX_COMPOUND_DEPTH {
        return false;
    }
    match shape {
        ColliderShape3D::Sphere { radius: r2 } => {
            (shape_center - center).length_squared() <= (radius + *r2).powi(2)
        }
        ColliderShape3D::Box { half_extents } => {
            let local = shape_rot.conjugate() * (center - shape_center);
            let half = Vec3::from_array(*half_extents);
            let clamped = local.clamp(-half, half);
            (local - clamped).length_squared() <= radius * radius
        }
        ColliderShape3D::Capsule {
            radius: rc,
            half_height,
        } => {
            let axis = shape_rot * Vec3::Y * *half_height;
            let a = shape_center - axis;
            let b = shape_center + axis;
            let ab = b - a;
            let len_sq = ab.length_squared();
            let closest = if len_sq > 1e-7 {
                a + ab * ((center - a).dot(ab) / len_sq).clamp(0.0, 1.0)
            } else {
                shape_center
            };
            (center - closest).length_squared() <= (radius + *rc).powi(2)
        }
        ColliderShape3D::Cylinder {
            radius: cyl_r,
            half_height: cyl_hh,
        } => {
            let local = shape_rot.conjugate() * (center - shape_center);
            let clamped_y = local.y.clamp(-*cyl_hh, *cyl_hh);
            let radial = Vec3::new(local.x, 0.0, local.z);
            let r_len = radial.length();
            let clamped_xz = if r_len > *cyl_r {
                radial * (*cyl_r / r_len)
            } else {
                radial
            };
            let clamped = Vec3::new(clamped_xz.x, clamped_y, clamped_xz.z);
            (local - clamped).length_squared() <= radius * radius
        }
        ColliderShape3D::ConvexHull(_) => collide_convex_pair(
            &ColliderShape3D::Sphere { radius },
            center,
            Quat::IDENTITY,
            shape,
            shape_center,
            shape_rot,
        )
        .is_some(),
        ColliderShape3D::Compound(children) => children.iter().any(|sub| {
            let cp = shape_center + shape_rot * sub.local_pos;
            let cr = (shape_rot * sub.local_rot).normalize();
            sphere_overlaps_shape(
                center, radius, probe_aabb, &sub.shape, cp, cr, cp, Vec3::ONE, None, trimeshes,
                depth + 1,
            )
        }),
        ColliderShape3D::TriMesh => trimesh_idx
            .and_then(|idx| trimeshes.get(idx))
            .is_none_or(|mesh| {
                crate::narrowphase::collide_shape_vs_trimesh(
                    &ColliderShape3D::Sphere { radius },
                    center,
                    Quat::IDENTITY,
                    probe_aabb,
                    mesh,
                    body_pos,
                    shape_rot,
                    body_scale,
                )
                .is_some()
            }),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sphere_cast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    dir: Vec3,
    radius: f32,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
) -> Option<RaycastHit3D> {
    let shape = ColliderShape3D::Sphere {
        radius: radius.max(0.01),
    };
    sweep_shape_3d(
        &shape,
        Quat::IDENTITY,
        bodies,
        trimeshes,
        origin,
        dir,
        max_dist,
        mask,
        ignore_id,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn capsule_cast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    rot: Quat,
    radius: f32,
    half_height: f32,
    dir: Vec3,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
) -> Option<RaycastHit3D> {
    let shape = ColliderShape3D::Capsule {
        radius: radius.max(0.01),
        half_height: half_height.max(0.01),
    };
    sweep_shape_3d(&shape, rot, bodies, trimeshes, origin, dir, max_dist, mask, ignore_id)
}

#[allow(clippy::too_many_arguments)]
pub fn box_cast_3d(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    rot: Quat,
    half_extents: Vec3,
    dir: Vec3,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
) -> Option<RaycastHit3D> {
    let shape = ColliderShape3D::Box {
        half_extents: half_extents.abs().max(Vec3::splat(0.01)).to_array(),
    };
    sweep_shape_3d(&shape, rot, bodies, trimeshes, origin, dir, max_dist, mask, ignore_id)
}

/// Conservative sweep with binary refinement for accurate hit distance, point, and normal.
#[allow(clippy::too_many_arguments)]
fn sweep_shape_3d(
    query_shape: &ColliderShape3D,
    query_rot: Quat,
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    mask: u32,
    ignore_id: Option<u64>,
) -> Option<RaycastHit3D> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return None;
    }
    let limit = max_dist.max(0.0);
    let q_ext = crate::shapes::shape_min_extent(query_shape, 0).max(0.02);
    let step = (q_ext * 0.45).max(0.04);
    let steps = ((limit / step).ceil() as usize).clamp(1, 256);

    let first_hit_at = |t: f32| -> Option<(u64, crate::shapes::Contact3D)> {
        let p = origin + d * t;
        let q_aabb = crate::shapes::shape_world_aabb(query_shape, p, query_rot, 0).expand(0.02);
        let mut best: Option<(u64, crate::shapes::Contact3D)> = None;
        for b in bodies {
            if Some(b.id) == ignore_id || b.collider.is_trigger {
                continue;
            }
            if (b.collider.layer & mask) == 0 || !q_aabb.intersects(&b.aabb) {
                continue;
            }
            let contact = if b.collider.shape == ColliderShape3D::TriMesh {
                b.trimesh_idx.and_then(|ti| trimeshes.get(ti)).and_then(|tm| {
                    crate::narrowphase::collide_shape_vs_trimesh(
                        query_shape,
                        p,
                        query_rot,
                        q_aabb,
                        tm,
                        b.pos,
                        b.rot,
                        b.scale,
                    )
                })
            } else {
                let b_shape = b.scaled_shape();
                collide_convex_pair(
                    query_shape,
                    p,
                    query_rot,
                    &b_shape,
                    b.world_center(),
                    b.rot,
                )
            };
            if let Some(c) = contact
                && best.is_none_or(|(_, prev)| c.depth > prev.depth)
            {
                best = Some((b.id, c));
            }
        }
        best
    };

    let mut prev_t = 0.0_f32;
    for i in 0..=steps {
        let t = (i as f32 * step).min(limit);
        if let Some((id, mut contact)) = first_hit_at(t) {
            let mut hit_t = t;
            let mut hit_id = id;
            if i > 0 {
                let mut lo = prev_t;
                let mut hi = t;
                for _ in 0..8 {
                    let mid = (lo + hi) * 0.5;
                    if let Some((mid_id, mid_c)) = first_hit_at(mid) {
                        hi = mid;
                        hit_t = mid;
                        hit_id = mid_id;
                        contact = mid_c;
                    } else {
                        lo = mid;
                    }
                }
            }
            // `contact.normal` points from query shape toward obstacle; return outward surface normal.
            let outward_n = (-contact.normal).normalize_or_zero();
            return Some(RaycastHit3D {
                entity_id: hit_id,
                point: contact.point.to_array(),
                normal: if outward_n.length_squared() > 1e-6 {
                    outward_n.to_array()
                } else {
                    (-d).to_array()
                },
                distance: hit_t,
            });
        }
        prev_t = t;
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

/// Exact analytical ray intersection with a finite Y-aligned cylinder and flat end-caps.
fn ray_cylinder(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    rot: Quat,
    radius: f32,
    half_height: f32,
    max_t: f32,
) -> Option<(f32, Vec3)> {
    let inv = rot.conjugate();
    let lo = inv * (origin - center);
    let ld = inv * dir;
    let r2 = radius * radius;
    let mut best_t = max_t;
    let mut best_n: Option<Vec3> = None;

    let a = ld.x * ld.x + ld.z * ld.z;
    if a > 1e-8 {
        let b = 2.0 * (lo.x * ld.x + lo.z * ld.z);
        let c = lo.x * lo.x + lo.z * lo.z - r2;
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sd = disc.sqrt();
            let inv_2a = 0.5 / a;
            for t in [(-b - sd) * inv_2a, (-b + sd) * inv_2a] {
                if t >= 0.0 && t < best_t {
                    let y = lo.y + ld.y * t;
                    if y >= -half_height && y <= half_height {
                        let px = lo.x + ld.x * t;
                        let pz = lo.z + ld.z * t;
                        let n = Vec3::new(px, 0.0, pz).normalize_or_zero();
                        best_t = t;
                        best_n = Some(n);
                        break;
                    }
                }
            }
        }
    }

    if ld.y.abs() > 1e-8 {
        for (cap_y, cap_n) in [(half_height, Vec3::Y), (-half_height, Vec3::NEG_Y)] {
            let t = (cap_y - lo.y) / ld.y;
            if t >= 0.0 && t < best_t {
                let px = lo.x + ld.x * t;
                let pz = lo.z + ld.z * t;
                if px * px + pz * pz <= r2 {
                    best_t = t;
                    best_n = Some(cap_n);
                }
            }
        }
    }

    best_n.map(|ln| (best_t, (rot * ln).normalize_or_zero()))
}

/// Exact analytical ray intersection with a finite Y-aligned capsule (barrel + two hemispheres).
fn ray_capsule(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    rot: Quat,
    radius: f32,
    half_height: f32,
    max_t: f32,
) -> Option<(f32, Vec3)> {
    let inv = rot.conjugate();
    let lo = inv * (origin - center);
    let ld = inv * dir;
    let r2 = radius * radius;
    let mut best_t = max_t;
    let mut best_n: Option<Vec3> = None;

    let a = ld.x * ld.x + ld.z * ld.z;
    if a > 1e-8 {
        let b = 2.0 * (lo.x * ld.x + lo.z * ld.z);
        let c = lo.x * lo.x + lo.z * lo.z - r2;
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sd = disc.sqrt();
            let inv_2a = 0.5 / a;
            for t in [(-b - sd) * inv_2a, (-b + sd) * inv_2a] {
                if t >= 0.0 && t < best_t {
                    let y = lo.y + ld.y * t;
                    if y >= -half_height && y <= half_height {
                        let px = lo.x + ld.x * t;
                        let pz = lo.z + ld.z * t;
                        best_t = t;
                        best_n = Some(Vec3::new(px, 0.0, pz).normalize_or_zero());
                        break;
                    }
                }
            }
        }
    }

    for cap_y in [half_height, -half_height] {
        let cap_c = Vec3::new(0.0, cap_y, 0.0);
        if let Some((t, n)) = ray_sphere(lo, ld, cap_c, radius, best_t)
            && t < best_t
        {
            best_t = t;
            best_n = Some(n);
        }
    }

    best_n.map(|ln| (best_t, (rot * ln).normalize_or_zero()))
}

fn ray_convex_hull(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    rot: Quat,
    pts: &[Vec3],
    max_t: f32,
) -> Option<(f32, Vec3)> {
    if pts.len() < 4 {
        return None;
    }
    let hull = build_convex_hull(pts);
    let inv = rot.conjugate();
    let lo = inv * (origin - center);
    let ld = inv * dir;
    let mut best_t = max_t;
    let mut best_n: Option<Vec3> = None;
    for f in &hull.faces {
        let v0 = hull.vertices[f[0]];
        let v1 = hull.vertices[f[1]];
        let v2 = hull.vertices[f[2]];
        if let Some(t) = ray_tri(lo, ld, v0, v1, v2)
            && t < best_t
        {
            let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
            best_t = t;
            best_n = Some(n);
        }
    }
    best_n.map(|ln| (best_t, (rot * ln).normalize_or_zero()))
}
