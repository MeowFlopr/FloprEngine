use crate::sdf3d::eval_catmull_rom_centripetal;
use crate::subd::{PolyMesh3D, poly_to_raw, subdivide_poly};
use crate::surface_nets::RawMesh3D;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

fn default_ribbon_thickness() -> f32 {
    0.16
}

fn default_plump_thickness() -> f32 {
    0.42
}

fn default_corner_steps() -> u32 {
    3
}

fn default_hair_camber() -> f32 {
    0.25
}

fn default_hair_ridge() -> f32 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum LoftProfile {
    #[default]
    #[serde(alias = "circle")]
    Circle,
    #[serde(alias = "ellipse")]
    Ellipse { rx: f32, ry: f32 },
    #[serde(alias = "ribbon")]
    Ribbon {
        #[serde(default = "default_ribbon_thickness")]
        thickness_ratio: f32,
    },
    #[serde(alias = "hair_blade", alias = "hairblade", alias = "blade")]
    HairBlade {
        #[serde(default = "default_ribbon_thickness")]
        thickness_ratio: f32,
        #[serde(default = "default_hair_camber")]
        camber: f32,
        #[serde(default = "default_hair_ridge")]
        ridge: f32,
    },
    #[serde(alias = "hair_plump", alias = "hairplump", alias = "plump")]
    HairPlump {
        #[serde(default = "default_plump_thickness")]
        thickness_ratio: f32,
        #[serde(default = "default_hair_camber")]
        camber: f32,
    },
    #[serde(alias = "rounded_rect", alias = "roundedrect")]
    RoundedRect {
        width: f32,
        height: f32,
        #[serde(default)]
        radius: f32,
        #[serde(default = "default_corner_steps")]
        corner_steps: u32,
    },
    #[serde(alias = "polygon")]
    Polygon(Vec<[f32; 2]>),
}

pub fn build_lathe(
    points: &[[f32; 2]],
    segments: u32,
    cap_bottom: bool,
    cap_top: bool,
) -> RawMesh3D {
    build_lathe_ex(points, segments, cap_bottom, cap_top, 360.0, [1.0, 1.0])
}

pub fn build_lathe_poly(
    points: &[[f32; 2]],
    segments: u32,
    cap_bottom: bool,
    cap_top: bool,
    arc_deg: f32,
    scale_xz: [f32; 2],
    subdivisions: u32,
) -> PolyMesh3D {
    if points.len() < 2 {
        return PolyMesh3D::default();
    }
    let segs = segments.clamp(4, 96) as usize;
    let arc = if arc_deg <= 1e-4 {
        360.0
    } else {
        arc_deg.clamp(1.0, 360.0)
    };
    let is_closed = arc >= 359.99;
    let arc_rad = arc.to_radians();
    let sx = if scale_xz[0].abs() < 1e-4 {
        1.0
    } else {
        scale_xz[0].abs().max(0.01)
    };
    let sz = if scale_xz[1].abs() < 1e-4 {
        1.0
    } else {
        scale_xz[1].abs().max(0.01)
    };

    let rings = points.len();
    let cols = if is_closed { segs } else { segs + 1 };
    let pole_bottom = points[0][0].abs() <= 1e-4;
    let pole_top = points[rings - 1][0].abs() <= 1e-4;

    let mut positions = Vec::with_capacity(rings * cols + 4);
    let mut faces = Vec::new();
    let mut ring_vert_indices: Vec<Vec<u32>> = Vec::with_capacity(rings);

    for (ri, &[r, y]) in points.iter().enumerate() {
        let rad = r.max(0.0);
        if (ri == 0 && pole_bottom) || (ri + 1 == rings && pole_top) || rad <= 1e-4 {
            let vid = positions.len() as u32;
            positions.push([0.0, y, 0.0]);
            ring_vert_indices.push(vec![vid; cols]);
        } else {
            let mut row = Vec::with_capacity(cols);
            for s in 0..cols {
                let frac = s as f32 / segs as f32;
                let theta = frac * arc_rad;
                row.push(positions.len() as u32);
                positions.push([rad * sx * theta.cos(), y, rad * sz * theta.sin()]);
            }
            ring_vert_indices.push(row);
        }
    }

    for i in 0..(rings - 1) {
        let r0 = &ring_vert_indices[i];
        let r1 = &ring_vert_indices[i + 1];
        for s in 0..segs {
            let next_s = if is_closed { (s + 1) % segs } else { s + 1 };
            let a = r0[s];
            let b = r0[next_s];
            let c = r1[next_s];
            let d = r1[s];
            if a == b && c == d {
                continue;
            }
            if a == b {
                faces.push(vec![a, d, c]);
            } else if c == d {
                faces.push(vec![a, c, b]);
            } else {
                faces.push(vec![a, d, c, b]);
            }
        }
    }

    if is_closed {
        if cap_bottom && points[0][0] > 1e-4 {
            let bot_face: Vec<u32> = (0..segs).map(|s| ring_vert_indices[0][s]).collect();
            faces.push(bot_face);
        }
        if cap_top && points[rings - 1][0] > 1e-4 {
            let top_face: Vec<u32> = (0..segs)
                .rev()
                .map(|s| ring_vert_indices[rings - 1][s])
                .collect();
            faces.push(top_face);
        }
    } else {
        if cap_bottom && points[0][0] > 1e-4 {
            let center = positions.len() as u32;
            positions.push([0.0, points[0][1], 0.0]);
            let r_cap_base = positions.len() as u32;
            for s in 0..cols {
                let theta = (s as f32 / segs as f32) * arc_rad;
                let rad = points[0][0].max(0.0);
                positions.push([rad * sx * theta.cos(), points[0][1], rad * sz * theta.sin()]);
            }
            for s in 0..segs {
                faces.push(vec![center, r_cap_base + s as u32, r_cap_base + s as u32 + 1]);
            }
        }
        if cap_top && points[rings - 1][0] > 1e-4 {
            let center = positions.len() as u32;
            positions.push([0.0, points[rings - 1][1], 0.0]);
            let r_cap_base = positions.len() as u32;
            for s in 0..cols {
                let theta = (s as f32 / segs as f32) * arc_rad;
                let rad = points[rings - 1][0].max(0.0);
                positions.push([
                    rad * sx * theta.cos(),
                    points[rings - 1][1],
                    rad * sz * theta.sin(),
                ]);
            }
            for s in 0..segs {
                faces.push(vec![center, r_cap_base + s as u32 + 1, r_cap_base + s as u32]);
            }
        }
        if cap_bottom && cap_top {
            let mut poly2d: Vec<Vec2> = Vec::with_capacity(rings + 2);
            if points[0][0] > 1e-4 {
                poly2d.push(Vec2::new(0.0, points[0][1]));
            }
            for &[r, y] in points {
                let p = Vec2::new(r.max(0.0), y);
                if poly2d.last().is_none_or(|prev| prev.distance(p) > 1e-5) {
                    poly2d.push(p);
                }
            }
            if points[rings - 1][0] > 1e-4 {
                let p = Vec2::new(0.0, points[rings - 1][1]);
                if poly2d.last().is_none_or(|prev| prev.distance(p) > 1e-5) {
                    poly2d.push(p);
                }
            }
            if poly2d.len() >= 3 {
                if polygon_signed_area(&poly2d) < 0.0 {
                    poly2d.reverse();
                }
                let tris = triangulate_ear_clip(&poly2d);
                let base0 = positions.len() as u32;
                for p in &poly2d {
                    positions.push([p.x * sx, p.y, 0.0]);
                }
                for [a, b, c] in &tris {
                    faces.push(vec![base0 + *a as u32, base0 + *c as u32, base0 + *b as u32]);
                }
                let base1 = positions.len() as u32;
                let (sa, ca) = arc_rad.sin_cos();
                for p in &poly2d {
                    positions.push([p.x * sx * ca, p.y, p.x * sz * sa]);
                }
                for [a, b, c] in &tris {
                    faces.push(vec![base1 + *a as u32, base1 + *b as u32, base1 + *c as u32]);
                }
            }
        }
    }

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    };
    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

pub fn build_lathe_ex(
    points: &[[f32; 2]],
    segments: u32,
    cap_bottom: bool,
    cap_top: bool,
    arc_deg: f32,
    scale_xz: [f32; 2],
) -> RawMesh3D {
    let poly = build_lathe_poly(points, segments, cap_bottom, cap_top, arc_deg, scale_xz, 0);
    poly_to_raw(&poly, 180.0)
}

pub(crate) fn polygon_signed_area(poly: &[Vec2]) -> f32 {
    let mut area = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

fn clean_polygon_2d(pts: &[Vec2]) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(pts.len());
    for &p in pts {
        if out.last().is_none_or(|prev| prev.distance(p) > 1e-5) {
            out.push(p);
        }
    }
    if out.len() >= 2 && out[0].distance(*out.last().unwrap()) <= 1e-5 {
        out.pop();
    }
    out
}

fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c1 = (b - a).perp_dot(p - a);
    let c2 = (c - b).perp_dot(p - b);
    let c3 = (a - c).perp_dot(p - c);
    c1 >= -1e-6 && c2 >= -1e-6 && c3 >= -1e-6
}

pub(crate) fn triangulate_ear_clip(poly: &[Vec2]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let mut rem: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    while rem.len() > 3 && guard < n * n + 8 {
        guard += 1;
        let m = rem.len();
        let mut clipped = false;
        for i in 0..m {
            let ia = rem[(i + m - 1) % m];
            let ib = rem[i];
            let ic = rem[(i + 1) % m];
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if (b - a).perp_dot(c - a) <= 1e-7 {
                continue;
            }
            let any_inside = rem.iter().any(|&id| {
                id != ia && id != ib && id != ic && point_in_tri_2d(poly[id], a, b, c)
            });
            if !any_inside {
                tris.push([ia, ib, ic]);
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            for i in 0..m {
                let ia = rem[(i + m - 1) % m];
                let ib = rem[i];
                let ic = rem[(i + 1) % m];
                let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
                if (b - a).perp_dot(c - a) >= -1e-7 {
                    tris.push([ia, ib, ic]);
                    rem.remove(i);
                    clipped = true;
                    break;
                }
            }
        }
        if !clipped {
            break;
        }
    }
    if rem.len() == 3 {
        tris.push([rem[0], rem[1], rem[2]]);
    } else if rem.len() > 3 {
        for i in 1..(rem.len() - 1) {
            tris.push([rem[0], rem[i], rem[i + 1]]);
        }
    }
    tris
}

fn segments_intersect_2d(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> bool {
    let d1 = a1 - a0;
    let d2 = b1 - b0;
    let denom = d1.perp_dot(d2);
    if denom.abs() < 1e-7 {
        return false;
    }
    let delta = b0 - a0;
    let t = delta.perp_dot(d2) / denom;
    let u = delta.perp_dot(d1) / denom;
    t > 1e-4 && t < 1.0 - 1e-4 && u > 1e-4 && u < 1.0 - 1e-4
}

fn has_self_intersection_2d(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let i_next = (i + 1) % n;
        for j in (i + 2)..n {
            let j_next = (j + 1) % n;
            if j_next == i {
                continue;
            }
            if segments_intersect_2d(poly[i], poly[i_next], poly[j], poly[j_next]) {
                return true;
            }
        }
    }
    false
}

fn compute_inset_dirs(poly: &[Vec2]) -> Vec<Vec2> {
    let n = poly.len();
    let mut dirs = Vec::with_capacity(n);
    for i in 0..n {
        let prev = poly[(i + n - 1) % n];
        let curr = poly[i];
        let next = poly[(i + 1) % n];
        let e0 = (curr - prev).normalize_or_zero();
        let e1 = (next - curr).normalize_or_zero();
        let n0 = Vec2::new(-e0.y, e0.x);
        let n1 = Vec2::new(-e1.y, e1.x);
        let bis = n0 + n1;
        if bis.length_squared() < 1e-6 {
            dirs.push(n0);
        } else {
            let bis_n = bis.normalize();
            let denom = bis_n.dot(n0).max(0.35);
            let scale = (1.0 / denom).min(2.5);
            dirs.push(bis_n * scale);
        }
    }
    dirs
}

fn max_safe_bevel_inset(poly: &[Vec2], dirs: &[Vec2], requested: f32) -> f32 {
    let n = poly.len();
    let mut limit = requested.max(0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let edge = poly[j] - poly[i];
        let len = edge.length();
        if len < 1e-5 {
            return 0.0;
        }
        let dir = edge / len;
        let rate = (dirs[i] - dirs[j]).dot(dir);
        if rate > 1e-4 {
            limit = limit.min(0.75 * len / rate);
        }
    }
    if limit <= 1e-5 {
        return 0.0;
    }
    let test_ring = |ins: f32| -> Vec<Vec2> {
        poly.iter()
            .zip(dirs.iter())
            .map(|(&p, &d)| p + d * ins)
            .collect()
    };
    let check_ok = |ring: &[Vec2]| -> bool {
        polygon_signed_area(ring) > 1e-6 && !has_self_intersection_2d(ring)
    };
    if check_ok(&test_ring(limit)) {
        return limit;
    }
    let mut lo = 0.0_f32;
    let mut hi = limit;
    for _ in 0..8 {
        let mid = 0.5 * (lo + hi);
        if check_ok(&test_ring(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn apply_inset_dirs(poly: &[Vec2], dirs: &[Vec2], inset: f32) -> Vec<Vec2> {
    poly.iter()
        .zip(dirs.iter())
        .map(|(&p, &d)| p + d * inset)
        .collect()
}

pub fn build_extrude_poly(
    polygon: &[[f32; 2]],
    depth: f32,
    bevel: f32,
    bevel_steps: u32,
) -> PolyMesh3D {
    let raw_pts: Vec<Vec2> = polygon.iter().map(|&p| Vec2::from_array(p)).collect();
    let mut poly = clean_polygon_2d(&raw_pts);
    if poly.len() < 3 {
        return PolyMesh3D::default();
    }
    if polygon_signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    let n = poly.len();
    let half_z = depth.abs().max(0.002) * 0.5;
    let dirs = compute_inset_dirs(&poly);
    let raw_bev = bevel.max(0.0).min(half_z * 0.85);
    let safe_inset = if raw_bev > 1e-4 {
        max_safe_bevel_inset(&poly, &dirs, raw_bev)
    } else {
        0.0
    };
    let bev_z = raw_bev;
    let steps = if bev_z > 1e-4 && safe_inset > 1e-5 {
        bevel_steps.clamp(1, 6)
    } else {
        0
    };

    let mut rings: Vec<(Vec<Vec2>, f32)> = Vec::new();
    if steps == 0 {
        rings.push((poly.clone(), -half_z));
        rings.push((poly.clone(), half_z));
    } else {
        for s in (0..=steps).rev() {
            let t = s as f32 / steps as f32;
            let z = -half_z + bev_z * (1.0 - (t * FRAC_PI_2).sin());
            let inset = safe_inset * (1.0 - (1.0 - t * t).sqrt());
            rings.push((apply_inset_dirs(&poly, &dirs, inset), z));
        }
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let z = half_z - bev_z * (1.0 - (t * FRAC_PI_2).sin());
            let inset = safe_inset * (1.0 - (1.0 - t * t).sqrt());
            rings.push((apply_inset_dirs(&poly, &dirs, inset), z));
        }
    }

    let mut positions = Vec::with_capacity(rings.len() * n);
    for (ring, z) in &rings {
        for p in ring {
            positions.push([p.x, p.y, *z]);
        }
    }
    let mut faces = Vec::with_capacity((rings.len() - 1) * n + 2);
    let back_tris = triangulate_ear_clip(&rings[0].0);
    if back_tris.len() == n - 2 && is_convex_2d(&rings[0].0) {
        faces.push((0..n as u32).rev().collect());
    } else {
        for [a, b, c] in back_tris {
            faces.push(vec![a as u32, c as u32, b as u32]);
        }
    }
    let fbase = ((rings.len() - 1) * n) as u32;
    let front_tris = triangulate_ear_clip(&rings[rings.len() - 1].0);
    if front_tris.len() == n - 2 && is_convex_2d(&rings[rings.len() - 1].0) {
        faces.push((0..n as u32).map(|i| fbase + i).collect());
    } else {
        for [a, b, c] in front_tris {
            faces.push(vec![fbase + a as u32, fbase + b as u32, fbase + c as u32]);
        }
    }
    for r in 0..(rings.len() - 1) {
        let r0 = (r * n) as u32;
        let r1 = ((r + 1) * n) as u32;
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(vec![r0 + i as u32, r0 + j as u32, r1 + j as u32, r1 + i as u32]);
        }
    }
    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

fn is_convex_2d(poly: &[Vec2]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let c = poly[(i + 2) % n];
        if (b - a).perp_dot(c - b) < -1e-5 {
            return false;
        }
    }
    true
}

pub fn build_extrude(
    polygon: &[[f32; 2]],
    depth: f32,
    bevel: f32,
    bevel_steps: u32,
) -> RawMesh3D {
    let raw_pts: Vec<Vec2> = polygon.iter().map(|&p| Vec2::from_array(p)).collect();
    let mut poly = clean_polygon_2d(&raw_pts);
    if poly.len() < 3 {
        return RawMesh3D::default();
    }
    if polygon_signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    let n = poly.len();
    let half_z = depth.abs().max(0.002) * 0.5;
    let dirs = compute_inset_dirs(&poly);
    let raw_bev = bevel.max(0.0).min(half_z * 0.85);
    let safe_inset = if raw_bev > 1e-4 {
        max_safe_bevel_inset(&poly, &dirs, raw_bev)
    } else {
        0.0
    };
    let bev_z = raw_bev;
    let steps = if bev_z > 1e-4 && safe_inset > 1e-5 {
        bevel_steps.clamp(1, 6)
    } else {
        0
    };

    let mut rings: Vec<(Vec<Vec2>, f32)> = Vec::new();
    if steps == 0 {
        rings.push((poly.clone(), -half_z));
        rings.push((poly.clone(), half_z));
    } else {
        for s in (0..=steps).rev() {
            let t = s as f32 / steps as f32;
            let z = -half_z + bev_z * (1.0 - (t * FRAC_PI_2).sin());
            let inset = safe_inset * (1.0 - (1.0 - t * t).sqrt());
            rings.push((apply_inset_dirs(&poly, &dirs, inset), z));
        }
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let z = half_z - bev_z * (1.0 - (t * FRAC_PI_2).sin());
            let inset = safe_inset * (1.0 - (1.0 - t * t).sqrt());
            rings.push((apply_inset_dirs(&poly, &dirs, inset), z));
        }
    }

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();

    let back_ring = &rings[0].0;
    let back_z = rings[0].1;
    let back_tris = triangulate_ear_clip(back_ring);
    let back_base = positions.len() as u32;
    for p in back_ring {
        positions.push([p.x, p.y, back_z]);
        normals.push([0.0, 0.0, -1.0]);
    }
    for [a, b, c] in back_tris {
        indices.extend_from_slice(&[
            back_base + a as u32,
            back_base + c as u32,
            back_base + b as u32,
        ]);
    }

    let front_ring = &rings[rings.len() - 1].0;
    let front_z = rings[rings.len() - 1].1;
    let front_tris = triangulate_ear_clip(front_ring);
    let front_base = positions.len() as u32;
    for p in front_ring {
        positions.push([p.x, p.y, front_z]);
        normals.push([0.0, 0.0, 1.0]);
    }
    for [a, b, c] in front_tris {
        indices.extend_from_slice(&[
            front_base + a as u32,
            front_base + b as u32,
            front_base + c as u32,
        ]);
    }

    for r in 0..(rings.len() - 1) {
        let (ref p0, z0) = rings[r];
        let (ref p1, z1) = rings[r + 1];
        for i in 0..n {
            let j = (i + 1) % n;
            let a = Vec3::new(p0[i].x, p0[i].y, z0);
            let b = Vec3::new(p0[j].x, p0[j].y, z0);
            let c = Vec3::new(p1[j].x, p1[j].y, z1);
            let d = Vec3::new(p1[i].x, p1[i].y, z1);
            let nrm = (b - a).cross(d - a).normalize_or_zero().to_array();
            let base = positions.len() as u32;
            positions.extend_from_slice(&[a.to_array(), b.to_array(), c.to_array(), d.to_array()]);
            normals.extend_from_slice(&[nrm, nrm, nrm, nrm]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    RawMesh3D {
        positions,
        normals,
        indices,
    }
}

fn sample_f32_param(vals: &[f32], u: f32, default: f32, min_clamp: Option<f32>) -> f32 {
    if vals.is_empty() {
        return default;
    }
    if vals.len() == 1 {
        let v = vals[0];
        return min_clamp.map_or(v, |mn| v.max(mn));
    }
    let pos = u.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let idx = (pos.floor() as usize).min(vals.len() - 1);
    let next = (idx + 1).min(vals.len() - 1);
    let frac = pos - idx as f32;
    let v = vals[idx] * (1.0 - frac) + vals[next] * frac;
    min_clamp.map_or(v, |mn| v.max(mn))
}

fn sample_vec2_param(vals: &[[f32; 2]], u: f32, default: [f32; 2]) -> [f32; 2] {
    if vals.is_empty() {
        return default;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = u.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let idx = (pos.floor() as usize).min(vals.len() - 1);
    let next = (idx + 1).min(vals.len() - 1);
    let frac = pos - idx as f32;
    [
        vals[idx][0] * (1.0 - frac) + vals[next][0] * frac,
        vals[idx][1] * (1.0 - frac) + vals[next][1] * frac,
    ]
}

fn build_loft_profile_ring(profile: &LoftProfile, profile_sides: u32) -> (Vec<Vec2>, bool) {
    let sides = profile_sides.clamp(3, 64) as usize;
    match profile {
        LoftProfile::Circle => {
            let mut ring = Vec::with_capacity(sides);
            for s in 0..sides {
                let ang = (s as f32 / sides as f32) * TAU;
                ring.push(Vec2::new(ang.cos(), ang.sin()));
            }
            (ring, true)
        }
        LoftProfile::Ellipse { rx, ry } => {
            let ax = rx.abs().max(1e-3);
            let ay = ry.abs().max(1e-3);
            let mut ring = Vec::with_capacity(sides);
            for s in 0..sides {
                let ang = (s as f32 / sides as f32) * TAU;
                ring.push(Vec2::new(ax * ang.cos(), ay * ang.sin()));
            }
            (ring, true)
        }
        LoftProfile::Ribbon { thickness_ratio } => {
            let even_sides = if sides < 6 {
                6
            } else if !sides.is_multiple_of(2) {
                sides + 1
            } else {
                sides
            };
            let th = thickness_ratio.clamp(0.02, 1.0);
            let mut ring = Vec::with_capacity(even_sides);
            for s in 0..even_sides {
                let ang = (s as f32 / even_sides as f32) * TAU;
                let c = ang.cos();
                let sn = ang.sin();
                ring.push(Vec2::new(c, th * sn * (1.0 - 0.45 * c * c)));
            }
            (ring, true)
        }
        LoftProfile::HairBlade {
            thickness_ratio,
            camber,
            ridge,
        } => {
            let th = thickness_ratio.clamp(0.04, 1.2);
            let cb = camber.clamp(-0.6, 0.8);
            let rg = ridge.clamp(0.0, 1.2);
            let ring = vec![
                Vec2::new(1.0, -cb * th),
                Vec2::new(0.45, th * (0.45 + 0.15 * rg) - cb * 0.2 * th),
                Vec2::new(0.0, th * (0.7 + 0.5 * rg)),
                Vec2::new(-0.45, th * (0.45 + 0.15 * rg) - cb * 0.2 * th),
                Vec2::new(-1.0, -cb * th),
                Vec2::new(0.0, -th * (0.42 - 0.15 * cb).max(0.08)),
            ];
            (ring, true)
        }
        LoftProfile::HairPlump {
            thickness_ratio,
            camber,
        } => {
            let th = thickness_ratio.clamp(0.08, 1.4);
            let cb = camber.clamp(-0.5, 0.7);
            let mut ring = Vec::with_capacity(8);
            for s in 0..8 {
                let ang = (s as f32 / 8.0) * TAU;
                let (sn, c) = ang.sin_cos();
                let lx = c;
                let ly = th * (sn * (1.0 - 0.10 * c * c) + cb * (1.0 - c * c) * 0.45);
                ring.push(Vec2::new(lx, ly));
            }
            (ring, true)
        }
        LoftProfile::RoundedRect {
            width,
            height,
            radius,
            corner_steps,
        } => {
            let hx = width.abs().max(0.01) * 0.5;
            let hy = height.abs().max(0.01) * 0.5;
            let r = radius.max(0.0).min(hx.min(hy) * 0.99);
            if r <= 1e-4 {
                return (
                    vec![
                        Vec2::new(hx, hy),
                        Vec2::new(-hx, hy),
                        Vec2::new(-hx, -hy),
                        Vec2::new(hx, -hy),
                    ],
                    true,
                );
            }
            let cs = (*corner_steps).clamp(1, 8) as usize;
            let ix = hx - r;
            let iy = hy - r;
            let corners = [
                (Vec2::new(ix, iy), 0.0),
                (Vec2::new(-ix, iy), FRAC_PI_2),
                (Vec2::new(-ix, -iy), std::f32::consts::PI),
                (Vec2::new(ix, -iy), 3.0 * FRAC_PI_2),
            ];
            let mut ring: Vec<Vec2> = Vec::with_capacity(cs * 4);
            for (center, start_ang) in corners {
                for k in 0..=cs {
                    let ang = start_ang + (k as f32 / cs as f32) * FRAC_PI_2;
                    let p = center + Vec2::new(ang.cos(), ang.sin()) * r;
                    if ring.last().is_none_or(|prev| prev.distance(p) > 1e-5) {
                        ring.push(p);
                    }
                }
            }
            if ring.len() >= 2 && ring[0].distance(*ring.last().unwrap()) <= 1e-5 {
                ring.pop();
            }
            (ring, true)
        }
        LoftProfile::Polygon(pts) => {
            let raw: Vec<Vec2> = pts.iter().map(|&p| Vec2::from_array(p)).collect();
            let mut clean = clean_polygon_2d(&raw);
            if clean.len() < 3 {
                return (
                    vec![
                        Vec2::new(1.0, 0.0),
                        Vec2::new(-0.5, 0.866),
                        Vec2::new(-0.5, -0.866),
                    ],
                    true,
                );
            }
            if polygon_signed_area(&clean) < 0.0 {
                clean.reverse();
            }
            (clean, false)
        }
    }
}

pub fn build_loft(
    spine: &[[f32; 3]],
    radii: &[f32],
    profile_sides: u32,
    cap_ends: bool,
) -> RawMesh3D {
    build_loft_ex(
        spine,
        radii,
        profile_sides,
        cap_ends,
        false,
        &LoftProfile::Circle,
        &[],
        &[],
    )
}

pub fn build_loft_poly(
    spine: &[[f32; 3]],
    radii: &[f32],
    profile_sides: u32,
    cap_ends: bool,
    smooth_spine: bool,
    profile: &LoftProfile,
    scale_xy: &[[f32; 2]],
    twist_deg: &[f32],
    subdivisions: u32,
) -> PolyMesh3D {
    if spine.len() < 2 {
        return PolyMesh3D::default();
    }
    let ctrl: Vec<Vec3> = spine.iter().map(|&p| Vec3::from_array(p)).collect();
    let mut pts: Vec<Vec3> = Vec::new();
    let mut us: Vec<f32> = Vec::new();

    if smooth_spine && ctrl.len() >= 3 {
        let n = ctrl.len();
        let sub = (48 / (n - 1).max(1)).clamp(4, 10);
        for i in 0..(n - 1) {
            let p0 = if i == 0 {
                ctrl[0] * 2.0 - ctrl[1]
            } else {
                ctrl[i - 1]
            };
            let p1 = ctrl[i];
            let p2 = ctrl[i + 1];
            let p3 = if i + 2 >= n {
                ctrl[n - 1] * 2.0 - ctrl[n - 2]
            } else {
                ctrl[i + 2]
            };
            let end_s = if i + 2 == n { sub } else { sub - 1 };
            for s in 0..=end_s {
                let t_seg = s as f32 / sub as f32;
                let pos = eval_catmull_rom_centripetal(p0, p1, p2, p3, t_seg);
                let u = (i as f32 + t_seg) / (n - 1) as f32;
                pts.push(pos);
                us.push(u);
            }
        }
    } else {
        let n = ctrl.len();
        for (i, &p) in ctrl.iter().enumerate() {
            pts.push(p);
            us.push(i as f32 / (n - 1) as f32);
        }
    }

    let m = pts.len();
    let (ring_2d, is_convex_star) = build_loft_profile_ring(profile, profile_sides);
    let sides = ring_2d.len();
    if sides < 3 || m < 2 {
        return PolyMesh3D::default();
    }

    let mut tangents = Vec::with_capacity(m);
    for i in 0..m {
        let t = if i == 0 {
            pts[1] - pts[0]
        } else if i + 1 == m {
            pts[m - 1] - pts[m - 2]
        } else {
            pts[i + 1] - pts[i - 1]
        };
        tangents.push(if t.length_squared() > 1e-8 {
            t.normalize()
        } else {
            Vec3::Y
        });
    }

    let first_t = tangents[0];
    let up_ref = if first_t.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let mut normal_axis = first_t.cross(up_ref).normalize();
    let mut binormal_axis = tangents[0].cross(normal_axis).normalize();

    let cap_start_zero = !radii.is_empty() && radii[0] <= 0.002;
    let cap_end_zero = !radii.is_empty() && *radii.last().unwrap_or(&1.0) <= 0.002;

    let mut positions = Vec::with_capacity(m * sides + 4);
    let mut ring_verts: Vec<Vec<u32>> = Vec::with_capacity(m);

    for i in 0..m {
        if i > 0 {
            let rot = Quat::from_rotation_arc(tangents[i - 1], tangents[i]);
            normal_axis = rot * normal_axis;
            normal_axis = (normal_axis - tangents[i] * tangents[i].dot(normal_axis))
                .normalize_or_zero();
            if normal_axis.length_squared() < 0.5 {
                let fallback = if tangents[i].y.abs() < 0.9 {
                    Vec3::Y
                } else {
                    Vec3::X
                };
                normal_axis = tangents[i].cross(fallback).normalize();
            }
            binormal_axis = tangents[i].cross(normal_axis).normalize();
        }
        let u = us[i];
        let is_start_pole = i == 0 && cap_start_zero;
        let is_end_pole = i + 1 == m && cap_end_zero;
        if is_start_pole || is_end_pole {
            let pid = positions.len() as u32;
            positions.push(pts[i].to_array());
            ring_verts.push(vec![pid; sides]);
            continue;
        }
        let rad = sample_f32_param(radii, u, 0.25, Some(0.0)).max(0.0005);
        let sc = sample_vec2_param(scale_xy, u, [1.0, 1.0]);
        let sx = sc[0].abs().max(0.001);
        let sy = sc[1].abs().max(0.001);
        let twist_rad = sample_f32_param(twist_deg, u, 0.0, None).to_radians();
        let (ts, tc) = twist_rad.sin_cos();

        let mut row = Vec::with_capacity(sides);
        for &rp in &ring_2d {
            let lx = rp.x * rad * sx;
            let ly = rp.y * rad * sy;
            let rx = lx * tc - ly * ts;
            let ry = lx * ts + ly * tc;
            let offset = normal_axis * rx + binormal_axis * ry;
            row.push(positions.len() as u32);
            positions.push((pts[i] + offset).to_array());
        }
        ring_verts.push(row);
    }

    let mut faces = Vec::with_capacity(m * sides);
    for i in 0..(m - 1) {
        let r0 = &ring_verts[i];
        let r1 = &ring_verts[i + 1];
        for s in 0..sides {
            let ns = (s + 1) % sides;
            let a = r0[s];
            let b = r0[ns];
            let c = r1[ns];
            let d = r1[s];
            if a == b && c == d {
                continue;
            }
            if a == b {
                faces.push(vec![a, c, d]);
            } else if c == d {
                faces.push(vec![a, b, c]);
            } else {
                faces.push(vec![a, b, c, d]);
            }
        }
    }

    if cap_ends {
        if !cap_start_zero {
            let r0 = &ring_verts[0];
            if is_convex_star {
                faces.push((0..sides).rev().map(|s| r0[s]).collect());
            } else {
                let cap_tris = triangulate_ear_clip(&ring_2d);
                for [a, b, c] in &cap_tris {
                    faces.push(vec![r0[*a], r0[*c], r0[*b]]);
                }
            }
        }
        if !cap_end_zero {
            let rm = &ring_verts[m - 1];
            if is_convex_star {
                faces.push((0..sides).map(|s| rm[s]).collect());
            } else {
                let cap_tris = triangulate_ear_clip(&ring_2d);
                for [a, b, c] in &cap_tris {
                    faces.push(vec![rm[*a], rm[*b], rm[*c]]);
                }
            }
        }
    }

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    };
    subdivide_poly(&mut poly, subdivisions.min(3));
    poly
}

#[allow(clippy::too_many_arguments)]
pub fn build_loft_ex(
    spine: &[[f32; 3]],
    radii: &[f32],
    profile_sides: u32,
    cap_ends: bool,
    smooth_spine: bool,
    profile: &LoftProfile,
    scale_xy: &[[f32; 2]],
    twist_deg: &[f32],
) -> RawMesh3D {
    let poly = build_loft_poly(
        spine,
        radii,
        profile_sides,
        cap_ends,
        smooth_spine,
        profile,
        scale_xy,
        twist_deg,
        0,
    );
    poly_to_raw(&poly, 180.0)
}

pub fn build_subdiv_box_poly(size: [f32; 3], subdivisions: u32) -> PolyMesh3D {
    let n = subdivisions.clamp(1, 16) as usize * 2;
    let half = Vec3::new(
        size[0].abs().max(0.01) * 0.5,
        size[1].abs().max(0.01) * 0.5,
        size[2].abs().max(0.01) * 0.5,
    );
    let roundness = (subdivisions as f32 / (subdivisions as f32 + 2.5)).clamp(0.15, 0.72);
    let faces_cfg = [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::NEG_Y, Vec3::Z, Vec3::NEG_X),
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
    ];

    let mut vert_map: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::with_capacity(6 * n * n);

    for (normal, u_axis, v_axis) in faces_cfg {
        let mut grid = vec![0u32; (n + 1) * (n + 1)];
        for iy in 0..=n {
            let v = (iy as f32 / n as f32) * 2.0 - 1.0;
            for ix in 0..=n {
                let u = (ix as f32 / n as f32) * 2.0 - 1.0;
                let cube_p = normal + u_axis * u + v_axis * v;
                let sphere_p = cube_p.normalize();
                let blended = cube_p.lerp(sphere_p, roundness);
                let world_p = blended * half;
                let key = (
                    (world_p.x * 10000.0).round() as i32,
                    (world_p.y * 10000.0).round() as i32,
                    (world_p.z * 10000.0).round() as i32,
                );
                let idx = *vert_map.entry(key).or_insert_with(|| {
                    let id = positions.len() as u32;
                    positions.push(world_p.to_array());
                    id
                });
                grid[iy * (n + 1) + ix] = idx;
            }
        }
        for iy in 0..n {
            for ix in 0..n {
                let a = grid[iy * (n + 1) + ix];
                let b = grid[iy * (n + 1) + ix + 1];
                let c = grid[(iy + 1) * (n + 1) + ix + 1];
                let d = grid[(iy + 1) * (n + 1) + ix];
                faces.push(vec![a, b, c, d]);
            }
        }
    }

    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

pub fn build_subdiv_box(size: [f32; 3], subdivisions: u32) -> RawMesh3D {
    let poly = build_subdiv_box_poly(size, subdivisions);
    poly_to_raw(&poly, 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_nets::signed_volume;

    #[test]
    fn lathe_ex_partial_arc_and_pole_caps_produce_positive_volume() {
        let sphere_pts = vec![
            [0.0, -0.5],
            [0.35, -0.35],
            [0.5, 0.0],
            [0.35, 0.35],
            [0.0, 0.5],
        ];
        let sphere = build_lathe(&sphere_pts, 16, true, true);
        assert!(signed_volume(&sphere) > 0.4);
        for tri in sphere.indices.chunks_exact(3) {
            assert_ne!(tri[0], tri[1]);
            assert_ne!(tri[1], tri[2]);
            assert_ne!(tri[0], tri[2]);
        }

        let half_cyl = build_lathe_ex(
            &[[0.4, 0.0], [0.4, 1.0]],
            16,
            true,
            true,
            180.0,
            [1.0, 0.6],
        );
        assert!(signed_volume(&half_cyl) > 0.1);
    }

    #[test]
    fn extrude_concave_bevel_does_not_self_intersect() {
        let star_l = vec![
            [-0.4, -0.4],
            [0.4, -0.4],
            [0.4, -0.2],
            [-0.15, -0.2],
            [-0.15, 0.4],
            [-0.4, 0.4],
        ];
        let mesh = build_extrude(&star_l, 0.2, 0.08, 3);
        assert!(signed_volume(&mesh) > 0.02);
        assert!(mesh.indices.len() > 24);
    }

    #[test]
    fn loft_ex_smooth_ribbon_and_twist_produce_valid_volume() {
        let mesh = build_loft_ex(
            &[[0.0, 0.0, 0.0], [0.1, 0.4, 0.1], [0.0, 0.8, 0.25]],
            &[0.2, 0.16, 0.06],
            12,
            true,
            true,
            &LoftProfile::Ribbon {
                thickness_ratio: 0.2,
            },
            &[[1.0, 1.0], [1.2, 0.8], [0.5, 0.4]],
            &[0.0, 25.0, 60.0],
        );
        assert!(signed_volume(&mesh) > 0.0);
        assert!(mesh.positions.len() > 60);

        let poly_loft = build_loft_ex(
            &[[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            &[0.3, 0.3],
            8,
            true,
            false,
            &LoftProfile::Polygon(vec![
                [-0.5, -0.5],
                [0.5, -0.5],
                [0.5, 0.0],
                [0.0, 0.0],
                [0.0, 0.5],
                [-0.5, 0.5],
            ]),
            &[],
            &[],
        );
        assert!(signed_volume(&poly_loft) > 0.0);
    }
}
