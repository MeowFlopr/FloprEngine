//! Exact and multi-material SDF evaluation with inline transforms and vertex paint sampling.

use crate::sdf3d::{Sdf3DNode, eval_catmull_rom_centripetal};
use crate::spec::resolve_color_srgb;
use glam::{EulerRot, Quat, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub struct SdfSample {
    pub dist: f32,
    pub mat_id: u16,
    pub has_mat_override: bool,
    pub paint_linear: [f32; 3],
    pub has_paint: bool,
}

#[derive(Debug, Clone)]
pub struct SdfEvalContext {
    pub mat_to_id: HashMap<String, u16>,
    pub palette: Option<String>,
    pub has_materials: bool,
    pub has_paint: bool,
}

impl SdfEvalContext {
    pub fn build(node: &Sdf3DNode, base_material: &str, palette: Option<&str>) -> (Self, Vec<String>) {
        let mut materials = vec![base_material.to_string()];
        let mut mat_to_id = HashMap::new();
        mat_to_id.insert(base_material.to_string(), 0u16);
        let mut has_paint = false;
        collect_sdf_tags(node, &mut materials, &mut mat_to_id, &mut has_paint);
        let has_materials = materials.len() > 1;
        (
            Self {
                mat_to_id,
                palette: palette.map(ToString::to_string),
                has_materials,
                has_paint,
            },
            materials,
        )
    }
}

fn collect_sdf_tags(
    node: &Sdf3DNode,
    materials: &mut Vec<String>,
    mat_to_id: &mut HashMap<String, u16>,
    has_paint: &mut bool,
) {
    match node {
        Sdf3DNode::Material { material, child } => {
            if !mat_to_id.contains_key(material) {
                let id = materials.len() as u16;
                materials.push(material.clone());
                mat_to_id.insert(material.clone(), id);
            }
            collect_sdf_tags(child, materials, mat_to_id, has_paint);
        }
        Sdf3DNode::MaterialZone {
            base,
            zone,
            material,
        } => {
            if !mat_to_id.contains_key(material) {
                let id = materials.len() as u16;
                materials.push(material.clone());
                mat_to_id.insert(material.clone(), id);
            }
            collect_sdf_tags(base, materials, mat_to_id, has_paint);
            collect_sdf_tags(zone, materials, mat_to_id, has_paint);
        }
        Sdf3DNode::Paint { child, .. } => {
            *has_paint = true;
            collect_sdf_tags(child, materials, mat_to_id, has_paint);
        }
        Sdf3DNode::PaintZone { base, zone, .. } => {
            *has_paint = true;
            collect_sdf_tags(base, materials, mat_to_id, has_paint);
            collect_sdf_tags(zone, materials, mat_to_id, has_paint);
        }
        Sdf3DNode::Union(c)
        | Sdf3DNode::SmoothUnion { children: c, .. }
        | Sdf3DNode::ChamferUnion { children: c, .. }
        | Sdf3DNode::Intersect(c)
        | Sdf3DNode::SmoothIntersect { children: c, .. } => {
            for ch in c {
                collect_sdf_tags(ch, materials, mat_to_id, has_paint);
            }
        }
        Sdf3DNode::Subtract { base, cut }
        | Sdf3DNode::SmoothSubtract { base, cut, .. }
        | Sdf3DNode::ChamferSubtract { base, cut, .. } => {
            collect_sdf_tags(base, materials, mat_to_id, has_paint);
            collect_sdf_tags(cut, materials, mat_to_id, has_paint);
        }
        Sdf3DNode::Shell { child, .. }
        | Sdf3DNode::Mirror { child, .. }
        | Sdf3DNode::Twist { child, .. }
        | Sdf3DNode::Bend { child, .. }
        | Sdf3DNode::Taper { child, .. }
        | Sdf3DNode::NoiseDisplace { child, .. }
        | Sdf3DNode::RadialArray { child, .. }
        | Sdf3DNode::Transform { child, .. } => {
            collect_sdf_tags(child, materials, mat_to_id, has_paint);
        }
        _ => {}
    }
}

fn srgb_to_linear_scalar(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn resolve_paint_linear(raw: &str, palette: Option<&str>) -> [f32; 3] {
    let srgb = resolve_color_srgb(raw, palette);
    [
        srgb_to_linear_scalar(srgb[0]),
        srgb_to_linear_scalar(srgb[1]),
        srgb_to_linear_scalar(srgb[2]),
    ]
}

fn unrotate_around(p: Vec3, pivot: [f32; 3], rotate_deg: [f32; 3]) -> Vec3 {
    if rotate_deg[0].abs() < 1e-5 && rotate_deg[1].abs() < 1e-5 && rotate_deg[2].abs() < 1e-5 {
        return p;
    }
    let piv = Vec3::from_array(pivot);
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        rotate_deg[1].to_radians(),
        rotate_deg[0].to_radians(),
        rotate_deg[2].to_radians(),
    );
    piv + rot.conjugate() * (p - piv)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-5 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

fn chamfer_min(a: f32, b: f32, k: f32) -> f32 {
    let base = a.min(b);
    if k <= 1e-5 {
        return base;
    }
    base.min((a + b - k) * std::f32::consts::FRAC_1_SQRT_2)
}

fn chamfer_max(a: f32, b: f32, k: f32) -> f32 {
    -chamfer_min(-a, -b, k)
}

fn hash_noise3(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let val = |ix: f32, iy: f32, iz: f32| -> f32 {
        let mut h = (ix as i32)
            .wrapping_mul(374_761_393)
            .wrapping_add((iy as i32).wrapping_mul(668_265_263))
            .wrapping_add((iz as i32).wrapping_mul(2_147_483_647_u32 as i32))
            .wrapping_add((seed as i32).wrapping_mul(1_274_126_177)) as u32;
        h ^= h >> 13;
        h = h.wrapping_mul(1_274_126_177);
        h ^= h >> 16;
        (h & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    let n000 = val(i.x, i.y, i.z);
    let n100 = val(i.x + 1.0, i.y, i.z);
    let n010 = val(i.x, i.y + 1.0, i.z);
    let n110 = val(i.x + 1.0, i.y + 1.0, i.z);
    let n001 = val(i.x, i.y, i.z + 1.0);
    let n101 = val(i.x + 1.0, i.y, i.z + 1.0);
    let n011 = val(i.x, i.y + 1.0, i.z + 1.0);
    let n111 = val(i.x + 1.0, i.y + 1.0, i.z + 1.0);
    let nx00 = n000 + (n100 - n000) * u.x;
    let nx10 = n010 + (n110 - n010) * u.x;
    let nx01 = n001 + (n101 - n001) * u.x;
    let nx11 = n011 + (n111 - n011) * u.x;
    let nxy0 = nx00 + (nx10 - nx00) * u.y;
    let nxy1 = nx01 + (nx11 - nx01) * u.y;
    nxy0 + (nxy1 - nxy0) * u.z
}

fn sdf_capsule(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let ba_sq = ba.length_squared();
    if ba_sq < 1e-7 {
        return pa.length() - ra.max(rb);
    }
    let h = (pa.dot(ba) / ba_sq).clamp(0.0, 1.0);
    let r = ra + (rb - ra) * h;
    (pa - ba * h).length() - r
}

fn sdf_capped_cone(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let l = ba.length();
    let ra = ra.abs().max(1e-4);
    let rb = rb.abs().max(1e-4);
    if l < 1e-6 {
        return (p - a).length() - ra.max(rb);
    }
    let dir = ba / l;
    let pa = p - a;
    let y = pa.dot(dir);
    let radial_sq = (pa.length_squared() - y * y).max(0.0);
    let x = radial_sq.sqrt();

    let da_sq = (x - ra).max(0.0).powi(2) + y * y;
    let db_sq = (x - rb).max(0.0).powi(2) + (y - l).powi(2);

    let ex = rb - ra;
    let ey = l;
    let e_sq = ex * ex + ey * ey;
    let t = (((x - ra) * ex + y * ey) / e_sq).clamp(0.0, 1.0);
    let sx = (x - ra) - ex * t;
    let sy = y - ey * t;
    let ds_sq = sx * sx + sy * sy;

    let d = da_sq.min(db_sq).min(ds_sq).sqrt();
    let u = (y / l).clamp(0.0, 1.0);
    let inside = y >= 0.0 && y <= l && x <= ra + (rb - ra) * u;
    if inside { -d } else { d }
}

fn sdf_cone(q: Vec3, radius: f32, height: f32) -> f32 {
    let h = height.max(0.01);
    let r = radius.max(0.01);
    let xz = Vec2::new(q.x, q.z).length();
    let p2 = Vec2::new(xz, q.y);
    let a = Vec2::new(0.0, h);
    let b = Vec2::new(r, 0.0);
    let ab = b - a;
    let t = ((p2 - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    let side_d = (p2 - (a + ab * t)).length();
    let base_d = if xz <= r {
        q.y.abs()
    } else {
        Vec2::new(xz - r, q.y).length()
    };
    let inside = q.y >= 0.0 && q.y <= h && xz <= r * (1.0 - q.y / h);
    let d = side_d.min(base_d);
    if inside { -d } else { d }
}

fn sd_triangle_2d(p: Vec2, p0: Vec2, p1: Vec2, p2: Vec2) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * (v0.dot(e0) / e0.length_squared().max(1e-12)).clamp(0.0, 1.0);
    let pq1 = v1 - e1 * (v1.dot(e1) / e1.length_squared().max(1e-12)).clamp(0.0, 1.0);
    let pq2 = v2 - e2 * (v2.dot(e2) / e2.length_squared().max(1e-12)).clamp(0.0, 1.0);
    let s = e0.x * e2.y - e0.y * e2.x;
    let d0 = Vec2::new(pq0.length_squared(), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = Vec2::new(pq1.length_squared(), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = Vec2::new(pq2.length_squared(), s * (v2.x * e2.y - v2.y * e2.x));
    let d = if d0.x < d1.x { d0 } else { d1 };
    let d = if d.x < d2.x { d } else { d2 };
    let min_sign = d0.y.min(d1.y).min(d2.y);
    -d.x.sqrt() * min_sign.signum()
}

fn sd_polygon_2d(p: Vec2, poly: &[[f32; 2]]) -> f32 {
    let n = poly.len();
    if n < 3 {
        return 1e4;
    }
    let v0 = Vec2::from_array(poly[0]);
    let mut d = p.distance_squared(v0);
    let mut s = 1.0_f32;
    for i in 0..n {
        let j = (i + n - 1) % n;
        let vi = Vec2::from_array(poly[i]);
        let vj = Vec2::from_array(poly[j]);
        let e = vj - vi;
        let w = p - vi;
        let e_sq = e.length_squared();
        let b = if e_sq > 1e-12 {
            w - e * (w.dot(e) / e_sq).clamp(0.0, 1.0)
        } else {
            w
        };
        d = d.min(b.length_squared());
        let c0 = p.y >= vi.y;
        let c1 = p.y < vj.y;
        let c2 = e.x * w.y > e.y * w.x;
        if (c0 && c1 && c2) || (!c0 && !c1 && !c2) {
            s = -s;
        }
    }
    s * d.sqrt()
}

fn sd_polyline_2d_unsigned(p: Vec2, pts: &[[f32; 2]]) -> f32 {
    if pts.is_empty() {
        return 1e4;
    }
    if pts.len() == 1 {
        return p.distance(Vec2::from_array(pts[0]));
    }
    let mut best_sq = f32::INFINITY;
    for pair in pts.windows(2) {
        let a = Vec2::from_array(pair[0]);
        let b = Vec2::from_array(pair[1]);
        let e = b - a;
        let w = p - a;
        let e_sq = e.length_squared();
        let q = if e_sq > 1e-12 {
            w - e * (w.dot(e) / e_sq).clamp(0.0, 1.0)
        } else {
            w
        };
        best_sq = best_sq.min(q.length_squared());
    }
    best_sq.sqrt()
}

fn sdf_revolve_2d(q: Vec3, points: &[[f32; 2]], thickness: f32) -> f32 {
    if points.len() < 2 {
        return 1e4;
    }
    let r = Vec2::new(q.x, q.z).length();
    let p2 = Vec2::new(r, q.y);
    if thickness.abs() > 1e-5 {
        return sd_polyline_2d_unsigned(p2, points) - thickness.abs() * 0.5;
    }
    let mut closed = Vec::with_capacity(points.len() + 2);
    if points[0][0].abs() > 1e-4 {
        closed.push([0.0, points[0][1]]);
    }
    for &pt in points {
        closed.push([pt[0].max(0.0), pt[1]]);
    }
    let last = *points.last().unwrap();
    if last[0].abs() > 1e-4 {
        closed.push([0.0, last[1]]);
    }
    if closed.len() < 3 {
        return sd_polyline_2d_unsigned(p2, points);
    }
    sd_polygon_2d(p2, &closed)
}

fn spline_radius_at(radii: &[f32], idx: usize) -> f32 {
    if radii.is_empty() {
        0.2
    } else {
        radii[idx.min(radii.len() - 1)].max(0.002)
    }
}

fn catmull_rom_scalar(r0: f32, r1: f32, r2: f32, r3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * r1)
        + (-r0 + r2) * t
        + (2.0 * r0 - 5.0 * r1 + 4.0 * r2 - r3) * t2
        + (-r0 + 3.0 * r1 - 3.0 * r2 + r3) * t3)
}

fn eval_spline_tube_smooth(p: Vec3, points: &[[f32; 3]], radii: &[f32]) -> f32 {
    let n = points.len();
    let pt = |i: usize| Vec3::from_array(points[i]);
    let sub = (48 / (n - 1).max(1)).clamp(4, 10);
    let mut best = f32::INFINITY;
    for i in 0..(n - 1) {
        let p0 = if i == 0 {
            pt(0) * 2.0 - pt(1)
        } else {
            pt(i - 1)
        };
        let p1 = pt(i);
        let p2 = pt(i + 1);
        let p3 = if i + 2 >= n {
            pt(n - 1) * 2.0 - pt(n - 2)
        } else {
            pt(i + 2)
        };
        let r1 = spline_radius_at(radii, i);
        let r2 = spline_radius_at(radii, i + 1);
        let r0 = if i == 0 {
            (r1 * 2.0 - r2).max(0.002)
        } else {
            spline_radius_at(radii, i - 1)
        };
        let r3 = if i + 2 >= n {
            (r2 * 2.0 - r1).max(0.002)
        } else {
            spline_radius_at(radii, i + 2)
        };
        let mut prev_pos = p1;
        let mut prev_rad = r1;
        for s in 1..=sub {
            let u = s as f32 / sub as f32;
            let cur_pos = eval_catmull_rom_centripetal(p0, p1, p2, p3, u);
            let cur_rad = if radii.len() == n {
                catmull_rom_scalar(r0, r1, r2, r3, u).max(0.002)
            } else {
                let gf = (i as f32 + u) / (n - 1) as f32;
                let rf = gf * radii.len().saturating_sub(1) as f32;
                let ri = (rf.floor() as usize).min(radii.len().saturating_sub(1));
                let rn = (ri + 1).min(radii.len().saturating_sub(1));
                let frac = rf - ri as f32;
                (spline_radius_at(radii, ri) * (1.0 - frac) + spline_radius_at(radii, rn) * frac)
                    .max(0.002)
            };
            best = best.min(sdf_capsule(p, prev_pos, cur_pos, prev_rad, cur_rad));
            prev_pos = cur_pos;
            prev_rad = cur_rad;
        }
    }
    best
}

pub fn eval_sdf(node: &Sdf3DNode, p: Vec3) -> f32 {
    match node {
        Sdf3DNode::Sphere { center, radius } => (p - Vec3::from_array(*center)).length() - *radius,
        Sdf3DNode::Ellipsoid {
            center,
            radii,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let r = Vec3::from_array(*radii).max(Vec3::splat(1e-4));
            let q = qp - Vec3::from_array(*center);
            let k0 = (q / r).length();
            let k1 = (q / (r * r)).length();
            if k1 < 1e-6 {
                -r.x.min(r.y).min(r.z)
            } else {
                k0 * (k0 - 1.0) / k1
            }
        }
        Sdf3DNode::Box {
            center,
            half_extents,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let q = (qp - Vec3::from_array(*center)).abs() - Vec3::from_array(*half_extents);
            q.max(Vec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0)
        }
        Sdf3DNode::RoundedBox {
            center,
            half_extents,
            radius,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let r = (*radius).max(0.0);
            let he = (Vec3::from_array(*half_extents) - Vec3::splat(r)).max(Vec3::ZERO);
            let q = (qp - Vec3::from_array(*center)).abs() - he;
            q.max(Vec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0) - r
        }
        Sdf3DNode::Wedge {
            center,
            half_extents,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let he = Vec3::from_array(*half_extents).abs().max(Vec3::splat(1e-4));
            let q = qp - Vec3::from_array(*center);
            let d2 = sd_triangle_2d(
                Vec2::new(q.z, q.y),
                Vec2::new(-he.z, -he.y),
                Vec2::new(he.z, -he.y),
                Vec2::new(0.0, he.y),
            );
            let dx = q.x.abs() - he.x;
            d2.max(dx).min(0.0) + Vec2::new(d2.max(0.0), dx.max(0.0)).length()
        }
        Sdf3DNode::Capsule { a, b, ra, rb } => sdf_capsule(
            p,
            Vec3::from_array(*a),
            Vec3::from_array(*b),
            *ra,
            rb.unwrap_or(*ra),
        ),
        Sdf3DNode::CappedCone { a, b, ra, rb } => sdf_capped_cone(
            p,
            Vec3::from_array(*a),
            Vec3::from_array(*b),
            *ra,
            *rb,
        ),
        Sdf3DNode::Cylinder {
            center,
            radius,
            half_height,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let q = qp - Vec3::from_array(*center);
            let d = Vec2::new(Vec2::new(q.x, q.z).length() - *radius, q.y.abs() - *half_height);
            d.x.max(d.y).min(0.0) + d.max(Vec2::ZERO).length()
        }
        Sdf3DNode::RoundedCylinder {
            center,
            radius,
            half_height,
            bevel,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let r_outer = (*radius).abs().max(1e-4);
            let h_outer = (*half_height).abs().max(1e-4);
            let b = (*bevel).max(0.0).min(r_outer.min(h_outer) * 0.98);
            let r = (r_outer - b).max(1e-4);
            let hh = (h_outer - b).max(1e-4);
            let q = qp - Vec3::from_array(*center);
            let d = Vec2::new(Vec2::new(q.x, q.z).length() - r, q.y.abs() - hh);
            d.x.max(d.y).min(0.0) + d.max(Vec2::ZERO).length() - b
        }
        Sdf3DNode::Cone {
            base,
            radius,
            height,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *base, *rotate_deg);
            sdf_cone(qp - Vec3::from_array(*base), *radius, *height)
        }
        Sdf3DNode::EllipticalCone {
            base,
            radii,
            height,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *base, *rotate_deg);
            let rx = radii[0].abs().max(1e-4);
            let rz = radii[1].abs().max(1e-4);
            let h = (*height).abs().max(1e-4);
            let q = qp - Vec3::from_array(*base);
            let min_s = rx.min(rz).min(1.0);
            sdf_cone(Vec3::new(q.x / rx, q.y, q.z / rz), 1.0, h) * min_s
        }
        Sdf3DNode::Torus {
            center,
            major_radius,
            minor_radius,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let q = qp - Vec3::from_array(*center);
            let xz = Vec2::new(q.x, q.z).length() - *major_radius;
            Vec2::new(xz, q.y).length() - *minor_radius
        }
        Sdf3DNode::Octahedron {
            center,
            size,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg);
            let q = (qp - Vec3::from_array(*center)).abs();
            (q.x + q.y + q.z - *size) * 0.577_350_26
        }
        Sdf3DNode::Extrude2D {
            polygon,
            half_depth,
            bevel,
            center,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg) - Vec3::from_array(*center);
            let b = bevel.max(0.0).min(half_depth.abs() * 0.85);
            let d2 = sd_polygon_2d(Vec2::new(qp.x, qp.y), polygon) + b;
            let hd = (half_depth.abs() - b).max(1e-4);
            let w = Vec2::new(d2, qp.z.abs() - hd);
            w.max(Vec2::ZERO).length() + w.x.max(w.y).min(0.0) - b
        }
        Sdf3DNode::Revolve2D {
            points,
            thickness,
            center,
            rotate_deg,
        } => {
            let qp = unrotate_around(p, *center, *rotate_deg) - Vec3::from_array(*center);
            sdf_revolve_2d(qp, points, *thickness)
        }
        Sdf3DNode::SplineTube {
            points,
            radii,
            smooth,
        } => {
            if points.is_empty() {
                return 1e4;
            }
            if points.len() == 1 {
                let r = radii.first().copied().unwrap_or(0.2);
                return (p - Vec3::from_array(points[0])).length() - r;
            }
            if *smooth {
                return eval_spline_tube_smooth(p, points, radii);
            }
            let mut best = f32::INFINITY;
            for i in 0..(points.len() - 1) {
                let ra = radii.get(i).copied().unwrap_or(0.2);
                let rb = radii.get(i + 1).copied().unwrap_or(ra);
                let d = sdf_capsule(
                    p,
                    Vec3::from_array(points[i]),
                    Vec3::from_array(points[i + 1]),
                    ra,
                    rb,
                );
                best = best.min(d);
            }
            best
        }
        Sdf3DNode::Union(children) => {
            children.iter().fold(f32::INFINITY, |d, c| d.min(eval_sdf(c, p)))
        }
        Sdf3DNode::SmoothUnion { k, children } => {
            children.iter().fold(f32::INFINITY, |d, c| {
                let dc = eval_sdf(c, p);
                if d.is_infinite() { dc } else { smin(d, dc, *k) }
            })
        }
        Sdf3DNode::ChamferUnion { k, children } => {
            children.iter().fold(f32::INFINITY, |d, c| {
                let dc = eval_sdf(c, p);
                if d.is_infinite() {
                    dc
                } else {
                    chamfer_min(d, dc, *k)
                }
            })
        }
        Sdf3DNode::Subtract { base, cut } => eval_sdf(base, p).max(-eval_sdf(cut, p)),
        Sdf3DNode::SmoothSubtract { k, base, cut } => {
            smax(eval_sdf(base, p), -eval_sdf(cut, p), *k)
        }
        Sdf3DNode::ChamferSubtract { k, base, cut } => {
            chamfer_max(eval_sdf(base, p), -eval_sdf(cut, p), *k)
        }
        Sdf3DNode::Intersect(children) => children
            .iter()
            .fold(f32::NEG_INFINITY, |d, c| d.max(eval_sdf(c, p))),
        Sdf3DNode::SmoothIntersect { k, children } => {
            children.iter().fold(f32::NEG_INFINITY, |d, c| {
                let dc = eval_sdf(c, p);
                if d.is_infinite() { dc } else { smax(d, dc, *k) }
            })
        }
        Sdf3DNode::Shell { thickness, child } => eval_sdf(child, p).abs() - *thickness,
        Sdf3DNode::Mirror { axes, child } => {
            let q = Vec3::new(
                if axes[0] { p.x.abs() } else { p.x },
                if axes[1] { p.y.abs() } else { p.y },
                if axes[2] { p.z.abs() } else { p.z },
            );
            eval_sdf(child, q)
        }
        Sdf3DNode::Twist {
            angle_per_unit,
            child,
        } => {
            let a = *angle_per_unit * p.y;
            let (s, c) = a.sin_cos();
            let q = Vec3::new(c * p.x - s * p.z, p.y, s * p.x + c * p.z);
            eval_sdf(child, q)
        }
        Sdf3DNode::Bend {
            angle_per_unit,
            child,
        } => {
            let a = *angle_per_unit * p.x;
            let (s, c) = a.sin_cos();
            let q = Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z);
            eval_sdf(child, q)
        }
        Sdf3DNode::Taper { factor, child } => {
            let s = (1.0 + p.y * *factor).clamp(0.2, 5.0);
            let q = Vec3::new(p.x / s, p.y, p.z / s);
            eval_sdf(child, q) * s.min(1.0)
        }
        Sdf3DNode::NoiseDisplace {
            frequency,
            amplitude,
            seed,
            child,
        } => {
            let d = eval_sdf(child, p);
            d + hash_noise3(p * *frequency, *seed) * *amplitude
        }
        Sdf3DNode::RadialArray {
            count,
            radius,
            child,
        } => {
            let n = (*count).max(1);
            let mut best = f32::INFINITY;
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let (s, c) = ang.sin_cos();
                let off = Vec3::new(c * *radius, 0.0, s * *radius);
                let rel = p - off;
                let rot_p = Vec3::new(c * rel.x + s * rel.z, rel.y, -s * rel.x + c * rel.z);
                best = best.min(eval_sdf(child, rot_p));
            }
            best
        }
        Sdf3DNode::Transform {
            translate,
            rotate_deg,
            scale,
            child,
        } => {
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                rotate_deg[1].to_radians(),
                rotate_deg[0].to_radians(),
                rotate_deg[2].to_radians(),
            );
            let sc = Vec3::from_array(*scale).max(Vec3::splat(0.01));
            let local = (rot.conjugate() * (p - Vec3::from_array(*translate))) / sc;
            let min_s = sc.x.min(sc.y).min(sc.z);
            eval_sdf(child, local) * min_s
        }
        Sdf3DNode::Material { child, .. } | Sdf3DNode::Paint { child, .. } => eval_sdf(child, p),
        Sdf3DNode::MaterialZone { base, .. } | Sdf3DNode::PaintZone { base, .. } => {
            eval_sdf(base, p)
        }
    }
}

pub fn eval_sdf_sample(
    node: &Sdf3DNode,
    p: Vec3,
    ctx: &SdfEvalContext,
    inherited_mat: u16,
    inherited_paint: [f32; 3],
    inherited_has_paint: bool,
) -> SdfSample {
    match node {
        Sdf3DNode::Material { material, child } => {
            let mid = ctx.mat_to_id.get(material).copied().unwrap_or(inherited_mat);
            let mut s = eval_sdf_sample(
                child,
                p,
                ctx,
                mid,
                inherited_paint,
                inherited_has_paint,
            );
            s.has_mat_override = true;
            s
        }
        Sdf3DNode::Paint {
            color,
            child,
            ..
        } => {
            let col = resolve_paint_linear(color, ctx.palette.as_deref());
            let mut s = eval_sdf_sample(child, p, ctx, inherited_mat, col, true);
            s.has_paint = true;
            s
        }
        Sdf3DNode::MaterialZone {
            base,
            zone,
            material,
        } => {
            let mut bs = eval_sdf_sample(
                base,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            let zd = eval_sdf(zone, p);
            if zd <= 0.0 {
                bs.mat_id = ctx.mat_to_id.get(material).copied().unwrap_or(bs.mat_id);
                bs.has_mat_override = true;
            }
            bs
        }
        Sdf3DNode::PaintZone {
            base,
            zone,
            color,
            blend,
        } => {
            let mut bs = eval_sdf_sample(
                base,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            let zd = eval_sdf(zone, p);
            let b = (*blend).max(0.0);
            let w = if b <= 1e-5 {
                if zd <= 0.0 { 1.0 } else { 0.0 }
            } else {
                (1.0 - (zd / b).clamp(0.0, 1.0)).powi(2) * (3.0 - 2.0 * (1.0 - (zd / b).clamp(0.0, 1.0)))
            };
            if w > 1e-5 {
                let col = resolve_paint_linear(color, ctx.palette.as_deref());
                for k in 0..3 {
                    bs.paint_linear[k] = bs.paint_linear[k] * (1.0 - w) + col[k] * w;
                }
                bs.has_paint = true;
            }
            bs
        }
        Sdf3DNode::Union(children) => {
            let mut best = SdfSample {
                dist: f32::INFINITY,
                mat_id: inherited_mat,
                has_mat_override: false,
                paint_linear: inherited_paint,
                has_paint: inherited_has_paint,
            };
            for ch in children {
                let s = eval_sdf_sample(
                    ch,
                    p,
                    ctx,
                    inherited_mat,
                    inherited_paint,
                    inherited_has_paint,
                );
                if s.dist < best.dist {
                    best = s;
                }
            }
            best
        }
        Sdf3DNode::SmoothUnion { k, children } => {
            eval_smooth_union_sample(
                children,
                *k,
                false,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::ChamferUnion { k, children } => {
            eval_smooth_union_sample(
                children,
                *k,
                true,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::Subtract { base, cut } => {
            eval_subtract_sample(
                base,
                cut,
                0.0,
                false,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::SmoothSubtract { k, base, cut } => {
            eval_subtract_sample(
                base,
                cut,
                *k,
                false,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::ChamferSubtract { k, base, cut } => {
            eval_subtract_sample(
                base,
                cut,
                *k,
                true,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::Intersect(children) => {
            let mut best = SdfSample {
                dist: f32::NEG_INFINITY,
                mat_id: inherited_mat,
                has_mat_override: false,
                paint_linear: inherited_paint,
                has_paint: inherited_has_paint,
            };
            for ch in children {
                let s = eval_sdf_sample(
                    ch,
                    p,
                    ctx,
                    inherited_mat,
                    inherited_paint,
                    inherited_has_paint,
                );
                if s.dist > best.dist {
                    best = s;
                }
            }
            best
        }
        Sdf3DNode::SmoothIntersect { k, children } => {
            let mut acc: Option<SdfSample> = None;
            for ch in children {
                let s = eval_sdf_sample(
                    ch,
                    p,
                    ctx,
                    inherited_mat,
                    inherited_paint,
                    inherited_has_paint,
                );
                acc = Some(match acc {
                    None => s,
                    Some(prev) => {
                        let d = smax(prev.dist, s.dist, *k);
                        let win_s = s.dist > prev.dist;
                        SdfSample {
                            dist: d,
                            mat_id: if win_s { s.mat_id } else { prev.mat_id },
                            has_mat_override: prev.has_mat_override || s.has_mat_override,
                            paint_linear: if win_s { s.paint_linear } else { prev.paint_linear },
                            has_paint: prev.has_paint || s.has_paint,
                        }
                    }
                });
            }
            acc.unwrap_or(SdfSample {
                dist: f32::NEG_INFINITY,
                mat_id: inherited_mat,
                has_mat_override: false,
                paint_linear: inherited_paint,
                has_paint: inherited_has_paint,
            })
        }
        Sdf3DNode::Shell { thickness, child } => {
            let mut s = eval_sdf_sample(
                child,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            s.dist = s.dist.abs() - *thickness;
            s
        }
        Sdf3DNode::Mirror { axes, child } => {
            let q = Vec3::new(
                if axes[0] { p.x.abs() } else { p.x },
                if axes[1] { p.y.abs() } else { p.y },
                if axes[2] { p.z.abs() } else { p.z },
            );
            eval_sdf_sample(
                child,
                q,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::Twist {
            angle_per_unit,
            child,
        } => {
            let a = *angle_per_unit * p.y;
            let (s, c) = a.sin_cos();
            let q = Vec3::new(c * p.x - s * p.z, p.y, s * p.x + c * p.z);
            eval_sdf_sample(
                child,
                q,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::Bend {
            angle_per_unit,
            child,
        } => {
            let a = *angle_per_unit * p.x;
            let (s, c) = a.sin_cos();
            let q = Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z);
            eval_sdf_sample(
                child,
                q,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            )
        }
        Sdf3DNode::Taper { factor, child } => {
            let sc = (1.0 + p.y * *factor).clamp(0.2, 5.0);
            let q = Vec3::new(p.x / sc, p.y, p.z / sc);
            let mut s = eval_sdf_sample(
                child,
                q,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            s.dist *= sc.min(1.0);
            s
        }
        Sdf3DNode::NoiseDisplace {
            frequency,
            amplitude,
            seed,
            child,
        } => {
            let mut s = eval_sdf_sample(
                child,
                p,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            s.dist += hash_noise3(p * *frequency, *seed) * *amplitude;
            s
        }
        Sdf3DNode::RadialArray {
            count,
            radius,
            child,
        } => {
            let n = (*count).max(1);
            let mut best = SdfSample {
                dist: f32::INFINITY,
                mat_id: inherited_mat,
                has_mat_override: false,
                paint_linear: inherited_paint,
                has_paint: inherited_has_paint,
            };
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let (sn, cs) = ang.sin_cos();
                let off = Vec3::new(cs * *radius, 0.0, sn * *radius);
                let rel = p - off;
                let rot_p = Vec3::new(cs * rel.x + sn * rel.z, rel.y, -sn * rel.x + cs * rel.z);
                let s = eval_sdf_sample(
                    child,
                    rot_p,
                    ctx,
                    inherited_mat,
                    inherited_paint,
                    inherited_has_paint,
                );
                if s.dist < best.dist {
                    best = s;
                }
            }
            best
        }
        Sdf3DNode::Transform {
            translate,
            rotate_deg,
            scale,
            child,
        } => {
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                rotate_deg[1].to_radians(),
                rotate_deg[0].to_radians(),
                rotate_deg[2].to_radians(),
            );
            let sc = Vec3::from_array(*scale).max(Vec3::splat(0.01));
            let local = (rot.conjugate() * (p - Vec3::from_array(*translate))) / sc;
            let min_s = sc.x.min(sc.y).min(sc.z);
            let mut s = eval_sdf_sample(
                child,
                local,
                ctx,
                inherited_mat,
                inherited_paint,
                inherited_has_paint,
            );
            s.dist *= min_s;
            s
        }
        _ => SdfSample {
            dist: eval_sdf(node, p),
            mat_id: inherited_mat,
            has_mat_override: false,
            paint_linear: inherited_paint,
            has_paint: inherited_has_paint,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_smooth_union_sample(
    children: &[Sdf3DNode],
    k: f32,
    chamfer: bool,
    p: Vec3,
    ctx: &SdfEvalContext,
    inherited_mat: u16,
    inherited_paint: [f32; 3],
    inherited_has_paint: bool,
) -> SdfSample {
    let mut acc_dist = f32::INFINITY;
    let mut best_raw_dist = f32::INFINITY;
    let mut best_mat = inherited_mat;
    let mut any_mat_ov = false;
    let mut acc_paint = inherited_paint;
    let mut any_paint = inherited_has_paint;

    for ch in children {
        let s = eval_sdf_sample(
            ch,
            p,
            ctx,
            inherited_mat,
            inherited_paint,
            inherited_has_paint,
        );
        any_mat_ov |= s.has_mat_override;
        if acc_dist.is_infinite() {
            acc_dist = s.dist;
            best_raw_dist = s.dist;
            best_mat = s.mat_id;
            acc_paint = s.paint_linear;
            any_paint = s.has_paint;
        } else {
            let new_d = if chamfer {
                chamfer_min(acc_dist, s.dist, k)
            } else {
                smin(acc_dist, s.dist, k)
            };
            if s.dist < best_raw_dist {
                best_raw_dist = s.dist;
                best_mat = s.mat_id;
            }
            if any_paint || s.has_paint {
                let blend_k = k.max(1e-4);
                let h = (0.5 + 0.5 * (s.dist - acc_dist) / blend_k).clamp(0.0, 1.0);
                for c in 0..3 {
                    acc_paint[c] = s.paint_linear[c] * (1.0 - h) + acc_paint[c] * h;
                }
                any_paint = true;
            }
            acc_dist = new_d;
        }
    }
    SdfSample {
        dist: acc_dist,
        mat_id: best_mat,
        has_mat_override: any_mat_ov,
        paint_linear: acc_paint,
        has_paint: any_paint,
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_subtract_sample(
    base: &Sdf3DNode,
    cut: &Sdf3DNode,
    k: f32,
    chamfer: bool,
    p: Vec3,
    ctx: &SdfEvalContext,
    inherited_mat: u16,
    inherited_paint: [f32; 3],
    inherited_has_paint: bool,
) -> SdfSample {
    let bs = eval_sdf_sample(
        base,
        p,
        ctx,
        inherited_mat,
        inherited_paint,
        inherited_has_paint,
    );
    let cs = eval_sdf_sample(
        cut,
        p,
        ctx,
        inherited_mat,
        inherited_paint,
        inherited_has_paint,
    );
    let neg_c = -cs.dist;
    let dist = if chamfer {
        chamfer_max(bs.dist, neg_c, k)
    } else if k > 1e-5 {
        smax(bs.dist, neg_c, k)
    } else {
        bs.dist.max(neg_c)
    };
    let cut_dominates = neg_c >= bs.dist - 1e-4;
    let mat_id = if cut_dominates && cs.has_mat_override {
        cs.mat_id
    } else {
        bs.mat_id
    };
    let paint_linear = if cs.has_paint && (cut_dominates || k > 1e-5) {
        let h = if k > 1e-5 {
            (0.5 + 0.5 * (neg_c - bs.dist) / k).clamp(0.0, 1.0)
        } else if cut_dominates {
            1.0
        } else {
            0.0
        };
        [
            bs.paint_linear[0] * (1.0 - h) + cs.paint_linear[0] * h,
            bs.paint_linear[1] * (1.0 - h) + cs.paint_linear[1] * h,
            bs.paint_linear[2] * (1.0 - h) + cs.paint_linear[2] * h,
        ]
    } else {
        bs.paint_linear
    };
    SdfSample {
        dist,
        mat_id,
        has_mat_override: bs.has_mat_override || (cut_dominates && cs.has_mat_override),
        paint_linear,
        has_paint: bs.has_paint || (cs.has_paint && (cut_dominates || k > 1e-5)),
    }
}

pub fn sdf_normal(node: &Sdf3DNode, p: Vec3) -> Vec3 {
    let e = 0.0025;
    let dx = eval_sdf(node, p + Vec3::new(e, 0.0, 0.0)) - eval_sdf(node, p - Vec3::new(e, 0.0, 0.0));
    let dy = eval_sdf(node, p + Vec3::new(0.0, e, 0.0)) - eval_sdf(node, p - Vec3::new(0.0, e, 0.0));
    let dz = eval_sdf(node, p + Vec3::new(0.0, 0.0, e)) - eval_sdf(node, p - Vec3::new(0.0, 0.0, e));
    let n = Vec3::new(dx, dy, dz).normalize_or_zero();
    if n.length_squared() < 1e-6 { Vec3::Y } else { n }
}
