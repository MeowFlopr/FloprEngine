use crate::bvh::{TriMeshBvh, closest_point_on_triangle};
use crate::gjk_epa::gjk_epa;
use crate::shapes::{ColliderShape3D, Contact3D};
use glam::{Quat, Vec3};

pub fn collide_convex_pair(
    sa: ColliderShape3D,
    pa: Vec3,
    ra: Quat,
    sb: ColliderShape3D,
    pb: Vec3,
    rb: Quat,
) -> Option<Contact3D> {
    match (sa, sb) {
        (ColliderShape3D::Sphere { radius: r1 }, ColliderShape3D::Sphere { radius: r2 }) => {
            sphere_sphere(pa, r1, pb, r2)
        }
        (ColliderShape3D::Sphere { radius }, ColliderShape3D::Box { half_extents }) => {
            sphere_box(pa, radius, pb, rb, Vec3::from_array(half_extents))
        }
        (ColliderShape3D::Box { half_extents }, ColliderShape3D::Sphere { radius }) => {
            sphere_box(pb, radius, pa, ra, Vec3::from_array(half_extents)).map(flip_contact)
        }
        (
            ColliderShape3D::Sphere { radius: rs },
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
        ) => sphere_capsule(pa, rs, pb, rb, rc, half_height),
        (
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
            ColliderShape3D::Sphere { radius: rs },
        ) => sphere_capsule(pb, rs, pa, ra, rc, half_height).map(flip_contact),
        (
            ColliderShape3D::Capsule {
                radius: r1,
                half_height: hh1,
            },
            ColliderShape3D::Capsule {
                radius: r2,
                half_height: hh2,
            },
        ) => capsule_capsule(pa, ra, r1, hh1, pb, rb, r2, hh2),
        (
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
            ColliderShape3D::Box { half_extents },
        ) => capsule_box(
            pa,
            ra,
            rc,
            half_height,
            pb,
            rb,
            Vec3::from_array(half_extents),
        ),
        (
            ColliderShape3D::Box { half_extents },
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
        ) => capsule_box(
            pb,
            rb,
            rc,
            half_height,
            pa,
            ra,
            Vec3::from_array(half_extents),
        )
        .map(flip_contact),
        (ColliderShape3D::TriMesh, _) | (_, ColliderShape3D::TriMesh) => None,
        _ => gjk_epa(sa, pa, ra, sb, pb, rb),
    }
}

fn flip_contact(c: Contact3D) -> Contact3D {
    Contact3D {
        normal: -c.normal,
        depth: c.depth,
        point: c.point,
    }
}

fn sphere_sphere(pa: Vec3, r1: f32, pb: Vec3, r2: f32) -> Option<Contact3D> {
    let delta = pb - pa;
    let dist_sq = delta.length_squared();
    let r_sum = r1 + r2;
    if dist_sq >= r_sum * r_sum {
        return None;
    }
    let dist = dist_sq.sqrt();
    let normal = if dist > 1e-5 { delta / dist } else { Vec3::Y };
    Some(Contact3D {
        normal,
        depth: r_sum - dist,
        point: pa + normal * r1,
    })
}

fn sphere_box(
    sp: Vec3,
    radius: f32,
    bp: Vec3,
    br: Quat,
    half: Vec3,
) -> Option<Contact3D> {
    let local = br.conjugate() * (sp - bp);
    let clamped = local.clamp(-half, half);
    let diff = local - clamped;
    let dist_sq = diff.length_squared();
    if dist_sq > radius * radius {
        return None;
    }
    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        let local_n = -diff / dist;
        let world_n = (br * local_n).normalize_or_zero();
        let world_pt = bp + br * clamped;
        Some(Contact3D {
            normal: world_n,
            depth: radius - dist,
            point: world_pt,
        })
    } else {
        let dx = half.x - local.x.abs();
        let dy = half.y - local.y.abs();
        let dz = half.z - local.z.abs();
        let (local_n, depth) = if dx <= dy && dx <= dz {
            (
                Vec3::new(if local.x >= 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0),
                dx + radius,
            )
        } else if dy <= dz {
            (
                Vec3::new(0.0, if local.y >= 0.0 { -1.0 } else { 1.0 }, 0.0),
                dy + radius,
            )
        } else {
            (
                Vec3::new(0.0, 0.0, if local.z >= 0.0 { -1.0 } else { 1.0 }),
                dz + radius,
            )
        };
        let world_n = (br * local_n).normalize_or_zero();
        Some(Contact3D {
            normal: world_n,
            depth,
            point: sp,
        })
    }
}

fn closest_pt_on_seg(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-7 {
        return a;
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    a + ab * t
}

fn closest_pts_seg_seg(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= 1e-6 && e <= 1e-6 {
        (0.0, 0.0)
    } else if a <= 1e-6 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-6 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom.abs() > 1e-6 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p1 + d1 * s, p2 + d2 * t)
}

fn sphere_capsule(
    sp: Vec3,
    rs: f32,
    cp: Vec3,
    cr: Quat,
    rc: f32,
    hh: f32,
) -> Option<Contact3D> {
    let axis = cr * Vec3::Y * hh;
    let closest = closest_pt_on_seg(sp, cp - axis, cp + axis);
    sphere_sphere(sp, rs, closest, rc)
}

fn capsule_box(
    cp: Vec3,
    cr: Quat,
    radius: f32,
    half_height: f32,
    bp: Vec3,
    br: Quat,
    half: Vec3,
) -> Option<Contact3D> {
    let axis = cr * Vec3::Y * half_height;
    let p0 = cp - axis;
    let p1 = cp + axis;
    let inv_br = br.conjugate();
    let lp0 = inv_br * (p0 - bp);
    let lp1 = inv_br * (p1 - bp);
    let ld = lp1 - lp0;

    let mut ts = [0.0_f32; 16];
    let mut len = 0usize;
    for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
        ts[len] = t;
        len += 1;
    }
    for k in 0..3 {
        let dk = ld[k];
        if dk.abs() > 1e-6 {
            for target in [-half[k], half[k]] {
                let t = ((target - lp0[k]) / dk).clamp(0.0, 1.0);
                if len < ts.len() {
                    ts[len] = t;
                    len += 1;
                }
            }
        }
    }

    let dist_sq_at = |t: f32| -> f32 {
        let lp = lp0 + ld * t;
        let clamped = lp.clamp(-half, half);
        (lp - clamped).length_squared()
    };
    let mut a = 0.0_f32;
    let mut b = 1.0_f32;
    for _ in 0..10 {
        let m1 = a + (b - a) * (1.0 / 3.0);
        let m2 = b - (b - a) * (1.0 / 3.0);
        if dist_sq_at(m1) <= dist_sq_at(m2) {
            b = m2;
        } else {
            a = m1;
        }
    }
    if len < ts.len() {
        ts[len] = (a + b) * 0.5;
        len += 1;
    }

    let mut best: Option<Contact3D> = None;
    for &t in &ts[..len] {
        let sample = p0.lerp(p1, t);
        if let Some(c) = sphere_box(sample, radius, bp, br, half)
            && best.is_none_or(|prev| c.depth > prev.depth)
        {
            best = Some(c);
        }
    }
    best
}

fn capsule_capsule(
    pa: Vec3,
    ra: Quat,
    r1: f32,
    hh1: f32,
    pb: Vec3,
    rb: Quat,
    r2: f32,
    hh2: f32,
) -> Option<Contact3D> {
    let ax_a = ra * Vec3::Y * hh1;
    let ax_b = rb * Vec3::Y * hh2;
    let (ca, cb) = closest_pts_seg_seg(pa - ax_a, pa + ax_a, pb - ax_b, pb + ax_b);
    sphere_sphere(ca, r1, cb, r2)
}

pub fn collide_shape_vs_trimesh(
    shape: ColliderShape3D,
    pos: Vec3,
    rot: Quat,
    shape_aabb: crate::shapes::Aabb3D,
    mesh: &TriMeshBvh,
    mesh_pos: Vec3,
    mesh_rot: Quat,
    mesh_scale: Vec3,
) -> Option<Contact3D> {
    let inv_rot = mesh_rot.conjugate();
    let inv_scale = Vec3::new(
        1.0 / mesh_scale.x.abs().max(0.01),
        1.0 / mesh_scale.y.abs().max(0.01),
        1.0 / mesh_scale.z.abs().max(0.01),
    );
    let local_center = (inv_rot * (shape_aabb.center() - mesh_pos)) * inv_scale;
    let local_half = (shape_aabb.size() * 0.5) * inv_scale.abs() + Vec3::splat(0.15);
    let query_aabb = crate::shapes::Aabb3D::from_center_half(local_center, local_half);

    let mut tri_indices = Vec::new();
    mesh.query_aabb(query_aabb, &mut tri_indices);
    if tri_indices.is_empty() {
        return None;
    }

    let mut deepest: Option<Contact3D> = None;
    for ti in tri_indices {
        let tri = mesh.triangles[ti];
        let w0 = mesh_pos + mesh_rot * (tri[0] * mesh_scale);
        let w1 = mesh_pos + mesh_rot * (tri[1] * mesh_scale);
        let w2 = mesh_pos + mesh_rot * (tri[2] * mesh_scale);
        let contact = match shape {
            ColliderShape3D::Sphere { radius } => sphere_triangle(pos, radius, w0, w1, w2),
            ColliderShape3D::Capsule {
                radius,
                half_height,
            } => capsule_triangle(pos, rot, radius, half_height, w0, w1, w2),
            ColliderShape3D::Box { half_extents } => {
                box_triangle(pos, rot, Vec3::from_array(half_extents), w0, w1, w2)
            }
            ColliderShape3D::Cylinder {
                radius,
                half_height,
            } => capsule_triangle(pos, rot, radius, half_height, w0, w1, w2),
            ColliderShape3D::TriMesh => None,
        };
        if let Some(c) = contact
            && deepest.is_none_or(|d| c.depth > d.depth)
        {
            deepest = Some(c);
        }
    }
    deepest
}

fn sphere_triangle(sp: Vec3, radius: f32, a: Vec3, b: Vec3, c: Vec3) -> Option<Contact3D> {
    let closest = closest_point_on_triangle(sp, a, b, c);
    let diff = sp - closest;
    let dist_sq = diff.length_squared();
    if dist_sq > radius * radius {
        return None;
    }
    let tri_n = (b - a).cross(c - a).normalize_or_zero();
    let signed = (sp - a).dot(tri_n);
    let face_proj = sp - tri_n * signed;
    let on_face = (closest - face_proj).length_squared() <= 1e-4;
    if tri_n.length_squared() > 1e-5
        && signed < 0.0
        && (on_face || (tri_n.y > 0.7 && diff.dot(tri_n) < 0.0))
    {
        let depth = (radius - signed).max(0.0);
        return Some(Contact3D {
            normal: -tri_n,
            depth,
            point: closest,
        });
    }
    let dist = dist_sq.sqrt();
    let push_dir = if dist > 1e-5 {
        diff / dist
    } else if tri_n.length_squared() > 1e-5 {
        tri_n
    } else {
        Vec3::Y
    };
    Some(Contact3D {
        normal: -push_dir,
        depth: radius - dist,
        point: closest,
    })
}

fn capsule_triangle(
    cp: Vec3,
    cr: Quat,
    radius: f32,
    half_height: f32,
    a: Vec3,
    b: Vec3,
    c: Vec3,
) -> Option<Contact3D> {
    let axis = cr * Vec3::Y * half_height;
    let p0 = cp - axis;
    let p1 = cp + axis;
    let tri_n = (b - a).cross(c - a).normalize_or_zero();
    let mut best: Option<Contact3D> = None;

    for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
        let sample = p0.lerp(p1, t);
        if let Some(c) = sphere_triangle(sample, radius, a, b, c)
            && best.is_none_or(|b| c.depth > b.depth)
        {
            best = Some(c);
        }
    }
    if tri_n.length_squared() > 1e-5 {
        let denom = (p1 - p0).dot(tri_n);
        if denom.abs() > 1e-6 {
            let t_plane = ((a - p0).dot(tri_n) / denom).clamp(0.0, 1.0);
            let sample = p0.lerp(p1, t_plane);
            if let Some(c) = sphere_triangle(sample, radius, a, b, c)
                && best.is_none_or(|b| c.depth > b.depth)
            {
                best = Some(c);
            }
        }
        for v in [a, b, c] {
            let seg_pt = closest_pt_on_seg(v, p0, p1);
            let diff = seg_pt - v;
            let dsq = diff.length_squared();
            if dsq <= radius * radius {
                let d = dsq.sqrt();
                let (n, depth) = if tri_n.y > 0.7 && diff.dot(tri_n) < 0.0 {
                    let signed_v = (seg_pt - a).dot(tri_n);
                    (-tri_n, (radius - signed_v).max(0.0).min(radius * 2.0))
                } else {
                    (if d > 1e-5 { -diff / d } else { -tri_n }, radius - d)
                };
                if best.is_none_or(|prev| depth > prev.depth) {
                    best = Some(Contact3D {
                        normal: n,
                        depth,
                        point: v,
                    });
                }
            }
        }
    }
    best
}

fn box_triangle(
    bp: Vec3,
    br: Quat,
    half: Vec3,
    a: Vec3,
    b: Vec3,
    c: Vec3,
) -> Option<Contact3D> {
    let inv = br.conjugate();
    let la = inv * (a - bp);
    let lb = inv * (b - bp);
    let lc = inv * (c - bp);
    let tri_n = (lb - la).cross(lc - la).normalize_or_zero();
    if tri_n.length_squared() < 1e-6 {
        return None;
    }

    let min_t = la.min(lb).min(lc);
    let max_t = la.max(lb).max(lc);
    if min_t.x > half.x
        || max_t.x < -half.x
        || min_t.y > half.y
        || max_t.y < -half.y
        || min_t.z > half.z
        || max_t.z < -half.z
    {
        return None;
    }

    let r_proj = half.x * tri_n.x.abs() + half.y * tri_n.y.abs() + half.z * tri_n.z.abs();
    let dist = tri_n.dot(la);
    if dist.abs() > r_proj {
        return None;
    }
    let push_dir = if dist <= 0.0 { tri_n } else { -tri_n };
    let depth = (r_proj - dist.abs()).max(1e-4);
    let world_n = (br * -push_dir).normalize_or_zero();
    let tri_center = (a + b + c) / 3.0;
    Some(Contact3D {
        normal: world_n,
        depth,
        point: tri_center,
    })
}
