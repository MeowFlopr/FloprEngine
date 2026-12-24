use crate::shapes::{ColliderShape3D, Contact3D};
use glam::{Quat, Vec3};

pub fn support_point(shape: &ColliderShape3D, pos: Vec3, rot: Quat, dir: Vec3) -> Vec3 {
    let local_dir = rot.conjugate() * dir;
    let local_pt = match shape {
        ColliderShape3D::Box { half_extents } => Vec3::new(
            if local_dir.x >= 0.0 {
                half_extents[0]
            } else {
                -half_extents[0]
            },
            if local_dir.y >= 0.0 {
                half_extents[1]
            } else {
                -half_extents[1]
            },
            if local_dir.z >= 0.0 {
                half_extents[2]
            } else {
                -half_extents[2]
            },
        ),
        ColliderShape3D::Sphere { radius } => local_dir.normalize_or_zero() * *radius,
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => {
            let y_off = if local_dir.y >= 0.0 {
                *half_height
            } else {
                -*half_height
            };
            Vec3::new(0.0, y_off, 0.0) + local_dir.normalize_or_zero() * *radius
        }
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => {
            let xz = Vec3::new(local_dir.x, 0.0, local_dir.z);
            let xz_len = xz.length();
            let rad_pt = if xz_len > 1e-6 {
                xz * (*radius / xz_len)
            } else {
                Vec3::ZERO
            };
            let y_off = if local_dir.y >= 0.0 {
                *half_height
            } else {
                -*half_height
            };
            Vec3::new(rad_pt.x, y_off, rad_pt.z)
        }
        ColliderShape3D::ConvexHull(pts) => {
            if pts.is_empty() {
                Vec3::ZERO
            } else {
                let mut best = pts[0];
                let mut best_d = best.dot(local_dir);
                for &v in &pts[1..] {
                    let d = v.dot(local_dir);
                    if d > best_d {
                        best_d = d;
                        best = v;
                    }
                }
                best
            }
        }
        ColliderShape3D::TriMesh | ColliderShape3D::Compound(_) => Vec3::ZERO,
    };
    pos + rot * local_pt
}

#[derive(Clone, Copy)]
struct SupPt {
    p: Vec3,
    a: Vec3,
    b: Vec3,
}

fn minkowski_support(
    sa: &ColliderShape3D,
    pa: Vec3,
    ra: Quat,
    sb: &ColliderShape3D,
    pb: Vec3,
    rb: Quat,
    dir: Vec3,
) -> SupPt {
    let a = support_point(sa, pa, ra, dir);
    let b = support_point(sb, pb, rb, -dir);
    SupPt { p: a - b, a, b }
}

fn same_dir(d: Vec3, ao: Vec3) -> bool {
    d.dot(ao) > 0.0
}

fn handle_simplex(simplex: &mut Vec<SupPt>, dir: &mut Vec3) -> bool {
    match simplex.len() {
        2 => {
            let a = simplex[1].p;
            let b = simplex[0].p;
            let ab = b - a;
            let ao = -a;
            if same_dir(ab, ao) {
                let perp = ab.cross(ao).cross(ab);
                *dir = if perp.length_squared() > 1e-9 {
                    perp
                } else {
                    ab.any_orthonormal_vector()
                };
            } else {
                simplex.remove(0);
                *dir = ao;
            }
            false
        }
        3 => {
            let a = simplex[2].p;
            let b = simplex[1].p;
            let c = simplex[0].p;
            let ab = b - a;
            let ac = c - a;
            let abc = ab.cross(ac);
            let ao = -a;
            if same_dir(abc.cross(ac), ao) {
                if same_dir(ac, ao) {
                    simplex.remove(1);
                    *dir = ac.cross(ao).cross(ac);
                } else {
                    simplex.remove(0);
                    return handle_simplex(simplex, dir);
                }
            } else if same_dir(ab.cross(abc), ao) {
                simplex.remove(0);
                return handle_simplex(simplex, dir);
            } else if same_dir(abc, ao) {
                *dir = abc;
            } else {
                simplex.swap(0, 1);
                *dir = -abc;
            }
            if dir.length_squared() < 1e-9 {
                *dir = abc.any_orthonormal_vector();
            }
            false
        }
        4 => {
            let a = simplex[3].p;
            let b = simplex[2].p;
            let c = simplex[1].p;
            let d = simplex[0].p;
            let ab = b - a;
            let ac = c - a;
            let ad = d - a;
            let ao = -a;
            let abc = ab.cross(ac);
            let acd = ac.cross(ad);
            let adb = ad.cross(ab);
            if same_dir(abc, ao) {
                simplex.remove(0);
                return handle_simplex(simplex, dir);
            }
            if same_dir(acd, ao) {
                simplex.remove(2);
                return handle_simplex(simplex, dir);
            }
            if same_dir(adb, ao) {
                simplex.remove(1);
                return handle_simplex(simplex, dir);
            }
            true
        }
        _ => false,
    }
}

pub fn gjk_epa(
    sa: &ColliderShape3D,
    pa: Vec3,
    ra: Quat,
    sb: &ColliderShape3D,
    pb: Vec3,
    rb: Quat,
) -> Option<Contact3D> {
    let mut dir = (pb - pa).normalize_or_zero();
    if dir.length_squared() < 1e-6 {
        dir = Vec3::X;
    }
    let first = minkowski_support(sa, pa, ra, sb, pb, rb, dir);
    let mut simplex = Vec::with_capacity(4);
    simplex.push(first);
    dir = -first.p;
    if dir.length_squared() < 1e-9 {
        return Some(Contact3D {
            normal: Vec3::Y,
            depth: 0.01,
            point: (pa + pb) * 0.5,
        });
    }

    let mut hit = false;
    for _ in 0..32 {
        let next = minkowski_support(sa, pa, ra, sb, pb, rb, dir);
        if next.p.dot(dir) < 0.0 {
            return None;
        }
        simplex.push(next);
        if handle_simplex(&mut simplex, &mut dir) {
            hit = true;
            break;
        }
    }
    if !hit || simplex.len() < 4 {
        return None;
    }

    let mut polytope = simplex;
    let mut faces: Vec<[usize; 3]> = vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
    for f in &mut faces {
        let p0 = polytope[f[0]].p;
        let p1 = polytope[f[1]].p;
        let p2 = polytope[f[2]].p;
        let n = (p1 - p0).cross(p2 - p0);
        if n.dot(p0) < 0.0 {
            f.swap(1, 2);
        }
    }

    for _ in 0..28 {
        let mut best_face = 0usize;
        let mut min_dist = f32::INFINITY;
        let mut best_normal = Vec3::Y;

        for (fi, f) in faces.iter().enumerate() {
            let p0 = polytope[f[0]].p;
            let p1 = polytope[f[1]].p;
            let p2 = polytope[f[2]].p;
            let mut n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            let mut d = n.dot(p0);
            if d < 0.0 {
                n = -n;
                d = -d;
            }
            if d < min_dist {
                min_dist = d;
                best_face = fi;
                best_normal = n;
            }
        }

        if best_normal.length_squared() < 1e-6 {
            break;
        }

        let sup = minkowski_support(sa, pa, ra, sb, pb, rb, best_normal);
        let s_dist = best_normal.dot(sup.p);
        if s_dist - min_dist < 1e-4 {
            let f = faces[best_face];
            let p0 = polytope[f[0]].p;
            let p1 = polytope[f[1]].p;
            let p2 = polytope[f[2]].p;
            let (u, v, w) = barycentric_origin_on_tri(p0, p1, p2, best_normal);
            let ca = polytope[f[0]].a * u + polytope[f[1]].a * v + polytope[f[2]].a * w;
            let cb = polytope[f[0]].b * u + polytope[f[1]].b * v + polytope[f[2]].b * w;
            return Some(Contact3D {
                normal: best_normal.normalize_or_zero(),
                depth: min_dist.max(1e-4),
                point: (ca + cb) * 0.5,
            });
        }

        let new_idx = polytope.len();
        polytope.push(sup);
        let mut unique_edges: Vec<(usize, usize)> = Vec::new();
        let mut keep_faces: Vec<[usize; 3]> = Vec::with_capacity(faces.len());

        for &f in &faces {
            let p0 = polytope[f[0]].p;
            let p1 = polytope[f[1]].p;
            let p2 = polytope[f[2]].p;
            let n = (p1 - p0).cross(p2 - p0);
            if n.dot(sup.p - p0) > 1e-6 {
                for &(ea, eb) in &[(f[0], f[1]), (f[1], f[2]), (f[2], f[0])] {
                    if let Some(pos) = unique_edges.iter().position(|&e| e == (eb, ea)) {
                        unique_edges.swap_remove(pos);
                    } else {
                        unique_edges.push((ea, eb));
                    }
                }
            } else {
                keep_faces.push(f);
            }
        }

        if unique_edges.is_empty() {
            break;
        }
        for (ea, eb) in unique_edges {
            keep_faces.push([ea, eb, new_idx]);
        }
        faces = keep_faces;
    }

    if let Some(f) = faces.first() {
        let p0 = polytope[f[0]].p;
        let p1 = polytope[f[1]].p;
        let p2 = polytope[f[2]].p;
        let mut n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        let mut d = n.dot(p0);
        if d < 0.0 {
            n = -n;
            d = -d;
        }
        return Some(Contact3D {
            normal: n,
            depth: d.max(1e-4),
            point: (pa + pb) * 0.5,
        });
    }
    None
}

fn barycentric_origin_on_tri(a: Vec3, b: Vec3, c: Vec3, n: Vec3) -> (f32, f32, f32) {
    let proj = n * n.dot(a);
    let v0 = b - a;
    let v1 = c - a;
    let v2 = proj - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() < 1e-7 {
        return (1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0);
    }
    let v = (d11 * d20 - d01 * d21) / denom;
    let w = (d00 * d21 - d01 * d20) / denom;
    let u = 1.0 - v - w;
    (u, v, w)
}
