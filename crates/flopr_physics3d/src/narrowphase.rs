use crate::bvh::{TriMeshBvh, closest_point_on_triangle};
use crate::gjk_epa::gjk_epa;
use crate::shapes::{ColliderShape3D, Contact3D, MAX_COMPOUND_DEPTH};
use glam::{Mat3, Quat, Vec3};

pub fn collide_convex_pair(
    sa: &ColliderShape3D,
    pa: Vec3,
    ra: Quat,
    sb: &ColliderShape3D,
    pb: Vec3,
    rb: Quat,
) -> Option<Contact3D> {
    let mut contacts = Vec::new();
    collide_convex_pair_multi(sa, pa, ra, sb, pb, rb, 0, &mut contacts);
    contacts
        .into_iter()
        .max_by(|a, b| a.depth.total_cmp(&b.depth))
}

pub fn collide_convex_pair_multi(
    sa: &ColliderShape3D,
    pa: Vec3,
    ra: Quat,
    sb: &ColliderShape3D,
    pb: Vec3,
    rb: Quat,
    depth: usize,
    out: &mut Vec<Contact3D>,
) {
    if depth >= MAX_COMPOUND_DEPTH {
        return;
    }
    match (sa, sb) {
        (ColliderShape3D::Compound(ca), _) => {
            for sub in ca {
                let cp = pa + ra * sub.local_pos;
                let cr = (ra * sub.local_rot).normalize();
                collide_convex_pair_multi(&sub.shape, cp, cr, sb, pb, rb, depth + 1, out);
            }
        }
        (_, ColliderShape3D::Compound(cb)) => {
            for sub in cb {
                let cp = pb + rb * sub.local_pos;
                let cr = (rb * sub.local_rot).normalize();
                collide_convex_pair_multi(sa, pa, ra, &sub.shape, cp, cr, depth + 1, out);
            }
        }
        (ColliderShape3D::Box { half_extents: ha }, ColliderShape3D::Box { half_extents: hb }) => {
            box_box_manifold(
                pa,
                ra,
                Vec3::from_array(*ha),
                pb,
                rb,
                Vec3::from_array(*hb),
                out,
            );
        }
        (ColliderShape3D::Sphere { radius: r1 }, ColliderShape3D::Sphere { radius: r2 }) => {
            if let Some(c) = sphere_sphere(pa, *r1, pb, *r2) {
                out.push(c);
            }
        }
        (ColliderShape3D::Sphere { radius }, ColliderShape3D::Box { half_extents }) => {
            if let Some(c) = sphere_box(pa, *radius, pb, rb, Vec3::from_array(*half_extents)) {
                out.push(c);
            }
        }
        (ColliderShape3D::Box { half_extents }, ColliderShape3D::Sphere { radius }) => {
            if let Some(c) =
                sphere_box(pb, *radius, pa, ra, Vec3::from_array(*half_extents)).map(flip_contact)
            {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Sphere { radius: rs },
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
        ) => {
            if let Some(c) = sphere_capsule(pa, *rs, pb, rb, *rc, *half_height) {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
            ColliderShape3D::Sphere { radius: rs },
        ) => {
            if let Some(c) = sphere_capsule(pb, *rs, pa, ra, *rc, *half_height).map(flip_contact) {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Capsule {
                radius: r1,
                half_height: hh1,
            },
            ColliderShape3D::Capsule {
                radius: r2,
                half_height: hh2,
            },
        ) => {
            if let Some(c) = capsule_capsule(pa, ra, *r1, *hh1, pb, rb, *r2, *hh2) {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
            ColliderShape3D::Box { half_extents },
        ) => {
            if let Some(c) = capsule_box(
                pa,
                ra,
                *rc,
                *half_height,
                pb,
                rb,
                Vec3::from_array(*half_extents),
            ) {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Box { half_extents },
            ColliderShape3D::Capsule {
                radius: rc,
                half_height,
            },
        ) => {
            if let Some(c) = capsule_box(
                pb,
                rb,
                *rc,
                *half_height,
                pa,
                ra,
                Vec3::from_array(*half_extents),
            )
            .map(flip_contact)
            {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Sphere { radius },
            ColliderShape3D::Cylinder {
                radius: cyl_r,
                half_height: cyl_hh,
            },
        ) => {
            if let Some(c) = sphere_cylinder(pa, *radius, pb, rb, *cyl_r, *cyl_hh) {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Cylinder {
                radius: cyl_r,
                half_height: cyl_hh,
            },
            ColliderShape3D::Sphere { radius },
        ) => {
            if let Some(c) =
                sphere_cylinder(pb, *radius, pa, ra, *cyl_r, *cyl_hh).map(flip_contact)
            {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Capsule {
                radius,
                half_height,
            },
            ColliderShape3D::Cylinder {
                radius: cyl_r,
                half_height: cyl_hh,
            },
        ) => {
            if let Some(c) =
                capsule_cylinder(pa, ra, *radius, *half_height, pb, rb, *cyl_r, *cyl_hh)
            {
                out.push(c);
            }
        }
        (
            ColliderShape3D::Cylinder {
                radius: cyl_r,
                half_height: cyl_hh,
            },
            ColliderShape3D::Capsule {
                radius,
                half_height,
            },
        ) => {
            if let Some(c) =
                capsule_cylinder(pb, rb, *radius, *half_height, pa, ra, *cyl_r, *cyl_hh)
                    .map(flip_contact)
            {
                out.push(c);
            }
        }
        (ColliderShape3D::TriMesh, _) | (_, ColliderShape3D::TriMesh) => {}
        _ => {
            if let Some(c) = gjk_epa(sa, pa, ra, sb, pb, rb) {
                out.push(c);
            }
        }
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

fn sphere_cylinder(
    sp: Vec3,
    radius: f32,
    cp: Vec3,
    cr: Quat,
    cyl_r: f32,
    cyl_hh: f32,
) -> Option<Contact3D> {
    let local = cr.conjugate() * (sp - cp);
    let clamped_y = local.y.clamp(-cyl_hh, cyl_hh);
    let radial = Vec3::new(local.x, 0.0, local.z);
    let r_len = radial.length();
    let clamped_xz = if r_len > cyl_r {
        radial * (cyl_r / r_len)
    } else {
        radial
    };
    let clamped = Vec3::new(clamped_xz.x, clamped_y, clamped_xz.z);
    let diff = local - clamped;
    let dist_sq = diff.length_squared();
    if dist_sq > radius * radius {
        return None;
    }
    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        let local_n = -diff / dist;
        let world_n = (cr * local_n).normalize_or_zero();
        let world_pt = cp + cr * clamped;
        Some(Contact3D {
            normal: world_n,
            depth: radius - dist,
            point: world_pt,
        })
    } else {
        let d_side = cyl_r - r_len;
        let d_cap = cyl_hh - local.y.abs();
        let (local_n, depth) = if d_side <= d_cap {
            let n = if r_len > 1e-6 {
                -radial / r_len
            } else {
                Vec3::NEG_X
            };
            (n, d_side + radius)
        } else {
            (
                Vec3::new(0.0, if local.y >= 0.0 { -1.0 } else { 1.0 }, 0.0),
                d_cap + radius,
            )
        };
        let world_n = (cr * local_n).normalize_or_zero();
        Some(Contact3D {
            normal: world_n,
            depth,
            point: sp,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn capsule_cylinder(
    cap_p: Vec3,
    cap_r: Quat,
    radius: f32,
    half_height: f32,
    cyl_p: Vec3,
    cyl_r: Quat,
    cyl_rad: f32,
    cyl_hh: f32,
) -> Option<Contact3D> {
    let axis = cap_r * Vec3::Y * half_height;
    let p0 = cap_p - axis;
    let p1 = cap_p + axis;
    let inv_cr = cyl_r.conjugate();
    let lp0 = inv_cr * (p0 - cyl_p);
    let lp1 = inv_cr * (p1 - cyl_p);
    let ld = lp1 - lp0;

    let mut ts = [0.0_f32; 16];
    let mut len = 0usize;
    let mut push_t = |t: f32| {
        if len < ts.len() {
            ts[len] = t.clamp(0.0, 1.0);
            len += 1;
        }
    };
    for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
        push_t(t);
    }
    if ld.y.abs() > 1e-6 {
        let t_lo = (-cyl_hh - lp0.y) / ld.y;
        let t_hi = (cyl_hh - lp0.y) / ld.y;
        push_t(t_lo);
        push_t(t_hi);
        let a = t_lo.min(t_hi).clamp(0.0, 1.0);
        let b = t_lo.max(t_hi).clamp(0.0, 1.0);
        if b - a > 1e-5 {
            push_t((a + b) * 0.5);
        }
    }
    let ld_xz_sq = ld.x * ld.x + ld.z * ld.z;
    if ld_xz_sq > 1e-6 {
        push_t(-(lp0.x * ld.x + lp0.z * ld.z) / ld_xz_sq);
    }

    let dist_sq_at = |t: f32| -> f32 {
        let lp = lp0 + ld * t;
        let clamped_y = lp.y.clamp(-cyl_hh, cyl_hh);
        let radial = Vec3::new(lp.x, 0.0, lp.z);
        let r_len = radial.length();
        let clamped_xz = if r_len > cyl_rad {
            radial * (cyl_rad / r_len)
        } else {
            radial
        };
        let clamped = Vec3::new(clamped_xz.x, clamped_y, clamped_xz.z);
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
    push_t((a + b) * 0.5);

    let mut best: Option<Contact3D> = None;
    for &t in &ts[..len] {
        let sample = p0.lerp(p1, t);
        if let Some(c) = sphere_cylinder(sample, radius, cyl_p, cyl_r, cyl_rad, cyl_hh)
            && best.is_none_or(|prev| c.depth > prev.depth)
        {
            best = Some(c);
        }
    }
    best
}

pub fn collide_shape_vs_trimesh(
    shape: &ColliderShape3D,
    pos: Vec3,
    rot: Quat,
    shape_aabb: crate::shapes::Aabb3D,
    mesh: &TriMeshBvh,
    mesh_pos: Vec3,
    mesh_rot: Quat,
    mesh_scale: Vec3,
) -> Option<Contact3D> {
    let mut contacts = Vec::new();
    collide_shape_vs_trimesh_multi(
        shape,
        pos,
        rot,
        shape_aabb,
        mesh,
        mesh_pos,
        mesh_rot,
        mesh_scale,
        0,
        &mut contacts,
    );
    contacts
        .into_iter()
        .max_by(|a, b| a.depth.total_cmp(&b.depth))
}

#[allow(clippy::too_many_arguments)]
pub fn collide_shape_vs_trimesh_multi(
    shape: &ColliderShape3D,
    pos: Vec3,
    rot: Quat,
    shape_aabb: crate::shapes::Aabb3D,
    mesh: &TriMeshBvh,
    mesh_pos: Vec3,
    mesh_rot: Quat,
    mesh_scale: Vec3,
    depth: usize,
    out: &mut Vec<Contact3D>,
) {
    if depth >= MAX_COMPOUND_DEPTH {
        return;
    }
    if let ColliderShape3D::Compound(children) = shape {
        for sub in children {
            let cp = pos + rot * sub.local_pos;
            let cr = (rot * sub.local_rot).normalize();
            let c_aabb = crate::shapes::shape_world_aabb(&sub.shape, cp, cr, depth + 1).expand(0.02);
            collide_shape_vs_trimesh_multi(
                &sub.shape, cp, cr, c_aabb, mesh, mesh_pos, mesh_rot, mesh_scale, depth + 1, out,
            );
        }
        return;
    }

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
        return;
    }

    for ti in tri_indices {
        let tri = mesh.triangles[ti];
        let w0 = mesh_pos + mesh_rot * (tri[0] * mesh_scale);
        let w1 = mesh_pos + mesh_rot * (tri[1] * mesh_scale);
        let w2 = mesh_pos + mesh_rot * (tri[2] * mesh_scale);
        let contact = match shape {
            ColliderShape3D::Sphere { radius } => sphere_triangle(pos, *radius, w0, w1, w2),
            ColliderShape3D::Capsule {
                radius,
                half_height,
            } => capsule_triangle(pos, rot, *radius, *half_height, w0, w1, w2),
            ColliderShape3D::Box { half_extents } => {
                box_triangle(pos, rot, Vec3::from_array(*half_extents), w0, w1, w2)
            }
            ColliderShape3D::Cylinder {
                radius,
                half_height,
            } => capsule_triangle(pos, rot, *radius, *half_height, w0, w1, w2),
            ColliderShape3D::ConvexHull(_) => {
                let tri_shape = ColliderShape3D::ConvexHull(vec![w0, w1, w2]);
                gjk_epa(shape, pos, rot, &tri_shape, Vec3::ZERO, Quat::IDENTITY)
            }
            ColliderShape3D::TriMesh | ColliderShape3D::Compound(_) => None,
        };
        if let Some(c) = contact {
            out.push(c);
        }
    }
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

fn box_box_manifold(
    pa: Vec3,
    ra: Quat,
    ha: Vec3,
    pb: Vec3,
    rb: Quat,
    hb: Vec3,
    out: &mut Vec<Contact3D>,
) {
    let ma = Mat3::from_quat(ra);
    let mb = Mat3::from_quat(rb);
    let axes_a = [ma.x_axis, ma.y_axis, ma.z_axis];
    let axes_b = [mb.x_axis, mb.y_axis, mb.z_axis];
    let t = pb - pa;

    let mut min_pen = f32::INFINITY;
    let mut best_axis = Vec3::Y;
    let mut best_idx = 0usize; // 0..3 face A, 3..6 face B, 6..15 edge-edge

    let test_face = |axis: Vec3,
                     idx: usize,
                     min_pen: &mut f32,
                     best_axis: &mut Vec3,
                     best_idx: &mut usize|
     -> bool {
        let ra_proj = ha.x * axis.dot(axes_a[0]).abs()
            + ha.y * axis.dot(axes_a[1]).abs()
            + ha.z * axis.dot(axes_a[2]).abs();
        let rb_proj = hb.x * axis.dot(axes_b[0]).abs()
            + hb.y * axis.dot(axes_b[1]).abs()
            + hb.z * axis.dot(axes_b[2]).abs();
        let dist = t.dot(axis).abs();
        let pen = ra_proj + rb_proj - dist;
        if pen < 0.0 {
            return false;
        }
        if pen < *min_pen {
            *min_pen = pen;
            *best_axis = if t.dot(axis) < 0.0 { -axis } else { axis };
            *best_idx = idx;
        }
        true
    };

    for i in 0..3 {
        if !test_face(axes_a[i], i, &mut min_pen, &mut best_axis, &mut best_idx) {
            return;
        }
    }
    for i in 0..3 {
        if !test_face(axes_b[i], 3 + i, &mut min_pen, &mut best_axis, &mut best_idx) {
            return;
        }
    }

    let face_pen = min_pen;
    for i in 0..3 {
        for j in 0..3 {
            let cross = axes_a[i].cross(axes_b[j]);
            let len_sq = cross.length_squared();
            if len_sq < 1e-6 {
                continue;
            }
            let axis = cross / len_sq.sqrt();
            let ra_proj = ha.x * axis.dot(axes_a[0]).abs()
                + ha.y * axis.dot(axes_a[1]).abs()
                + ha.z * axis.dot(axes_a[2]).abs();
            let rb_proj = hb.x * axis.dot(axes_b[0]).abs()
                + hb.y * axis.dot(axes_b[1]).abs()
                + hb.z * axis.dot(axes_b[2]).abs();
            let dist = t.dot(axis).abs();
            let pen = ra_proj + rb_proj - dist;
            if pen < 0.0 {
                return;
            }
            // Prefer face contacts over near-tie edge-edge axes for stable resting stacks.
            if pen < face_pen * 0.92 - 0.002 && pen < min_pen {
                min_pen = pen;
                best_axis = if t.dot(axis) < 0.0 { -axis } else { axis };
                best_idx = 6 + i * 3 + j;
            }
        }
    }

    if best_idx >= 6 {
        let edge_idx = best_idx - 6;
        let ia = edge_idx / 3;
        let ib = edge_idx % 3;
        let mut p_a = pa;
        let mut p_b = pb;
        for k in 0..3 {
            if k != ia {
                let s = if axes_a[k].dot(best_axis) >= 0.0 { 1.0 } else { -1.0 };
                p_a += axes_a[k] * (ha[k] * s);
            }
            if k != ib {
                let s = if axes_b[k].dot(best_axis) >= 0.0 { -1.0 } else { 1.0 };
                p_b += axes_b[k] * (hb[k] * s);
            }
        }
        let dir_a = axes_a[ia] * ha[ia];
        let dir_b = axes_b[ib] * hb[ib];
        let (ca, cb) = closest_pts_seg_seg(p_a - dir_a, p_a + dir_a, p_b - dir_b, p_b + dir_b);
        out.push(Contact3D {
            normal: best_axis,
            depth: min_pen.max(1e-4),
            point: (ca + cb) * 0.5,
        });
        return;
    }

    let flip = best_idx >= 3;
    let (ref_p, ref_axes, ref_h, inc_p, inc_axes, inc_h, ref_axis_i) = if !flip {
        (pa, axes_a, ha, pb, axes_b, hb, best_idx)
    } else {
        (pb, axes_b, hb, pa, axes_a, ha, best_idx - 3)
    };
    let ref_n = if flip { -best_axis } else { best_axis };
    let ref_face_center = ref_p + ref_n * ref_h[ref_axis_i];
    let ref_plane_d = ref_n.dot(ref_face_center);

    let side_idx_1 = (ref_axis_i + 1) % 3;
    let side_idx_2 = (ref_axis_i + 2) % 3;
    let u_axis = ref_axes[side_idx_1];
    let v_axis = ref_axes[side_idx_2];
    let u_ext = ref_h[side_idx_1];
    let v_ext = ref_h[side_idx_2];

    let mut inc_axis_i = 0usize;
    let mut min_dot = f32::INFINITY;
    let mut inc_sign = 1.0_f32;
    for i in 0..3 {
        let d = inc_axes[i].dot(ref_n);
        if d < min_dot {
            min_dot = d;
            inc_axis_i = i;
            inc_sign = 1.0;
        }
        if -d < min_dot {
            min_dot = -d;
            inc_axis_i = i;
            inc_sign = -1.0;
        }
    }
    let inc_s1 = (inc_axis_i + 1) % 3;
    let inc_s2 = (inc_axis_i + 2) % 3;
    let inc_fc = inc_p + inc_axes[inc_axis_i] * (inc_h[inc_axis_i] * inc_sign);
    let iu = inc_axes[inc_s1] * inc_h[inc_s1];
    let iv = inc_axes[inc_s2] * inc_h[inc_s2];
    let mut poly = vec![
        inc_fc - iu - iv,
        inc_fc + iu - iv,
        inc_fc + iu + iv,
        inc_fc - iu + iv,
    ];

    let planes = [
        (u_axis, ref_face_center.dot(u_axis) + u_ext),
        (-u_axis, -ref_face_center.dot(u_axis) + u_ext),
        (v_axis, ref_face_center.dot(v_axis) + v_ext),
        (-v_axis, -ref_face_center.dot(v_axis) + v_ext),
    ];
    for (pn, pd) in planes {
        poly = clip_polygon_halfspace(&poly, pn, pd);
        if poly.is_empty() {
            break;
        }
    }

    let mut candidates = Vec::with_capacity(poly.len());
    for pt in poly {
        let depth = ref_plane_d - pt.dot(ref_n);
        if depth >= -0.002 {
            candidates.push(Contact3D {
                normal: best_axis,
                depth: depth.max(1e-4),
                point: pt + ref_n * (depth * 0.5),
            });
        }
    }

    if candidates.is_empty() {
        out.push(Contact3D {
            normal: best_axis,
            depth: min_pen.max(1e-4),
            point: (pa + pb) * 0.5,
        });
        return;
    }

    reduce_to_four_contacts(&candidates, best_axis, out);
}

fn clip_polygon_halfspace(poly: &[Vec3], normal: Vec3, plane_d: f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    let n = poly.len();
    if n == 0 {
        return out;
    }
    let mut prev = poly[n - 1];
    let mut prev_d = prev.dot(normal) - plane_d;
    for &curr in poly {
        let curr_d = curr.dot(normal) - plane_d;
        let prev_in = prev_d <= 0.0;
        let curr_in = curr_d <= 0.0;
        if curr_in {
            if !prev_in {
                let denom = prev_d - curr_d;
                if denom.abs() > 1e-6 {
                    out.push(prev.lerp(curr, prev_d / denom));
                }
            }
            out.push(curr);
        } else if prev_in {
            let denom = prev_d - curr_d;
            if denom.abs() > 1e-6 {
                out.push(prev.lerp(curr, prev_d / denom));
            }
        }
        prev = curr;
        prev_d = curr_d;
    }
    out
}

pub fn reduce_to_four_contacts(candidates: &[Contact3D], normal: Vec3, out: &mut Vec<Contact3D>) {
    if candidates.len() <= 4 {
        out.extend_from_slice(candidates);
        return;
    }
    let mut i0 = 0usize;
    for i in 1..candidates.len() {
        if candidates[i].depth > candidates[i0].depth {
            i0 = i;
        }
    }
    let p0 = candidates[i0].point;
    let mut i1 = i0;
    let mut max_d2 = -1.0_f32;
    for (i, c) in candidates.iter().enumerate() {
        let d2 = (c.point - p0).length_squared();
        if d2 > max_d2 {
            max_d2 = d2;
            i1 = i;
        }
    }
    let p1 = candidates[i1].point;
    let mut i2 = i0;
    let mut max_area = -1.0_f32;
    for (i, c) in candidates.iter().enumerate() {
        if i == i0 || i == i1 {
            continue;
        }
        let area = (p1 - p0).cross(c.point - p0).dot(normal).abs();
        if area > max_area {
            max_area = area;
            i2 = i;
        }
    }
    let p2 = candidates[i2].point;
    let mut i3 = i0;
    let mut max_d4 = -1.0_f32;
    for (i, c) in candidates.iter().enumerate() {
        if i == i0 || i == i1 || i == i2 {
            continue;
        }
        let score = (p0 - c.point).length_squared().min((p1 - c.point).length_squared()).min((p2 - c.point).length_squared());
        if score > max_d4 {
            max_d4 = score;
            i3 = i;
        }
    }
    out.push(candidates[i0]);
    if i1 != i0 {
        out.push(candidates[i1]);
    }
    if i2 != i0 && i2 != i1 {
        out.push(candidates[i2]);
    }
    if i3 != i0 && i3 != i1 && i3 != i2 {
        out.push(candidates[i3]);
    }
}
