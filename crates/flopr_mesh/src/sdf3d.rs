//! Declarative 3D signed-distance-field AST, tight AABB bounds estimation, and surface classification.

use glam::{EulerRot, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub use crate::sdf_eval::{eval_sdf, sdf_normal};

fn default_one() -> f32 {
    1.0
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn is_zero3(v: &[f32; 3]) -> bool {
    v[0].abs() < 1e-6 && v[1].abs() < 1e-6 && v[2].abs() < 1e-6
}

fn is_zero_f32(v: &f32) -> bool {
    v.abs() < 1e-6
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Sdf3DNode {
    Sphere {
        #[serde(default)]
        center: [f32; 3],
        radius: f32,
    },
    Ellipsoid {
        #[serde(default)]
        center: [f32; 3],
        radii: [f32; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Box {
        #[serde(default)]
        center: [f32; 3],
        half_extents: [f32; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    RoundedBox {
        #[serde(default)]
        center: [f32; 3],
        half_extents: [f32; 3],
        radius: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Wedge {
        #[serde(default)]
        center: [f32; 3],
        half_extents: [f32; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Capsule {
        a: [f32; 3],
        b: [f32; 3],
        ra: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rb: Option<f32>,
    },
    CappedCone {
        a: [f32; 3],
        b: [f32; 3],
        ra: f32,
        rb: f32,
    },
    Cylinder {
        #[serde(default)]
        center: [f32; 3],
        radius: f32,
        half_height: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    RoundedCylinder {
        #[serde(default)]
        center: [f32; 3],
        radius: f32,
        half_height: f32,
        #[serde(default)]
        bevel: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Cone {
        #[serde(default)]
        base: [f32; 3],
        radius: f32,
        height: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    EllipticalCone {
        #[serde(default)]
        base: [f32; 3],
        radii: [f32; 2],
        height: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Torus {
        #[serde(default)]
        center: [f32; 3],
        major_radius: f32,
        minor_radius: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Octahedron {
        #[serde(default)]
        center: [f32; 3],
        size: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Extrude2D {
        polygon: Vec<[f32; 2]>,
        half_depth: f32,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        bevel: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        center: [f32; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    Revolve2D {
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        thickness: f32,
        #[serde(default, skip_serializing_if = "is_zero3")]
        center: [f32; 3],
        #[serde(default, skip_serializing_if = "is_zero3")]
        rotate_deg: [f32; 3],
    },
    SplineTube {
        points: Vec<[f32; 3]>,
        radii: Vec<f32>,
        #[serde(default)]
        smooth: bool,
    },
    Union(Vec<Sdf3DNode>),
    SmoothUnion {
        k: f32,
        children: Vec<Sdf3DNode>,
    },
    ChamferUnion {
        k: f32,
        children: Vec<Sdf3DNode>,
    },
    Subtract {
        base: Box<Sdf3DNode>,
        cut: Box<Sdf3DNode>,
    },
    SmoothSubtract {
        k: f32,
        base: Box<Sdf3DNode>,
        cut: Box<Sdf3DNode>,
    },
    ChamferSubtract {
        k: f32,
        base: Box<Sdf3DNode>,
        cut: Box<Sdf3DNode>,
    },
    Intersect(Vec<Sdf3DNode>),
    SmoothIntersect {
        k: f32,
        children: Vec<Sdf3DNode>,
    },
    Shell {
        thickness: f32,
        child: Box<Sdf3DNode>,
    },
    Mirror {
        axes: [bool; 3],
        child: Box<Sdf3DNode>,
    },
    Twist {
        angle_per_unit: f32,
        child: Box<Sdf3DNode>,
    },
    Bend {
        angle_per_unit: f32,
        child: Box<Sdf3DNode>,
    },
    Taper {
        factor: f32,
        child: Box<Sdf3DNode>,
    },
    NoiseDisplace {
        frequency: f32,
        amplitude: f32,
        #[serde(default)]
        seed: u32,
        child: Box<Sdf3DNode>,
    },
    RadialArray {
        count: u32,
        #[serde(default = "default_one")]
        radius: f32,
        child: Box<Sdf3DNode>,
    },
    Transform {
        #[serde(default)]
        translate: [f32; 3],
        #[serde(default)]
        rotate_deg: [f32; 3],
        #[serde(default = "default_scale")]
        scale: [f32; 3],
        child: Box<Sdf3DNode>,
    },
    Material {
        material: String,
        child: Box<Sdf3DNode>,
    },
    Paint {
        color: String,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        blend: f32,
        child: Box<Sdf3DNode>,
    },
    MaterialZone {
        base: Box<Sdf3DNode>,
        zone: Box<Sdf3DNode>,
        material: String,
    },
    PaintZone {
        base: Box<Sdf3DNode>,
        zone: Box<Sdf3DNode>,
        color: String,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        blend: f32,
    },
}

pub(crate) fn eval_catmull_rom_centripetal(
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    u: f32,
) -> Vec3 {
    let t0 = 0.0_f32;
    let t1 = t0 + p0.distance(p1).max(1e-5).sqrt();
    let t2 = t1 + p1.distance(p2).max(1e-5).sqrt();
    let t3 = t2 + p2.distance(p3).max(1e-5).sqrt();
    let t = t1 + (t2 - t1) * u.clamp(0.0, 1.0);

    let a1 = p0 * ((t1 - t) / (t1 - t0)) + p1 * ((t - t0) / (t1 - t0));
    let a2 = p1 * ((t2 - t) / (t2 - t1)) + p2 * ((t - t1) / (t2 - t1));
    let a3 = p2 * ((t3 - t) / (t3 - t2)) + p3 * ((t - t2) / (t3 - t2));

    let b1 = a1 * ((t2 - t) / (t2 - t0)) + a2 * ((t - t0) / (t2 - t0));
    let b2 = a2 * ((t3 - t) / (t3 - t1)) + a3 * ((t - t1) / (t3 - t1));

    b1 * ((t2 - t) / (t2 - t1)) + b2 * ((t - t1) / (t2 - t1))
}

pub(crate) fn has_smooth_surface(node: &Sdf3DNode) -> bool {
    use Sdf3DNode::*;

    match node {
        Sphere { .. } | Ellipsoid { .. } | Capsule { .. } | Torus { .. } => true,
        RoundedBox { radius, .. } | RoundedCylinder { bevel: radius, .. } => *radius > 0.0,
        SmoothUnion { k, children } | SmoothIntersect { k, children } => {
            *k > 1e-5 && children.iter().all(has_smooth_surface)
        }
        SmoothSubtract { k, base, cut } => {
            *k > 1e-5 && has_smooth_surface(base) && has_smooth_surface(cut)
        }
        Transform { child, .. } | Material { child, .. } | Paint { child, .. } => {
            has_smooth_surface(child)
        }
        MaterialZone { base, .. } | PaintZone { base, .. } => has_smooth_surface(base),
        _ => false,
    }
}

pub(crate) fn has_sharp_features(node: &Sdf3DNode) -> bool {
    use Sdf3DNode::*;

    match node {
        Box { .. }
        | Wedge { .. }
        | Cylinder { .. }
        | Cone { .. }
        | EllipticalCone { .. }
        | Octahedron { .. }
        | CappedCone { .. }
        | Extrude2D { .. }
        | Revolve2D { .. }
        | Union(_)
        | Subtract { .. }
        | Intersect(_)
        | ChamferUnion { .. }
        | ChamferSubtract { .. }
        | Shell { .. } => true,
        RoundedBox { radius, .. } => *radius <= 1e-4,
        RoundedCylinder { bevel, .. } => *bevel <= 1e-4,
        SmoothUnion { children, .. } | SmoothIntersect { children, .. } => {
            children.iter().any(has_sharp_features)
        }
        SmoothSubtract { base, cut, .. } => {
            has_sharp_features(base) || has_sharp_features(cut)
        }
        Mirror { child, .. }
        | Twist { child, .. }
        | Bend { child, .. }
        | Taper { child, .. }
        | NoiseDisplace { child, .. }
        | RadialArray { child, .. }
        | Transform { child, .. }
        | Material { child, .. }
        | Paint { child, .. } => has_sharp_features(child),
        MaterialZone { base, .. } | PaintZone { base, .. } => has_sharp_features(base),
        _ => false,
    }
}

pub(crate) fn non_lipschitz_margin(node: &Sdf3DNode) -> f32 {
    use Sdf3DNode::*;

    match node {
        NoiseDisplace {
            amplitude, child, ..
        } => amplitude.abs() + non_lipschitz_margin(child),
        Twist { child, .. } | Bend { child, .. } | Taper { child, .. } => {
            0.12 + non_lipschitz_margin(child)
        }
        Transform { scale, child, .. } => {
            let max_s = scale[0].abs().max(scale[1].abs()).max(scale[2].abs());
            let min_s = scale[0].abs().min(scale[1].abs()).min(scale[2].abs()).max(0.01);
            let ratio_pad = if max_s / min_s > 1.5 { 0.08 } else { 0.0 };
            ratio_pad + non_lipschitz_margin(child) * max_s
        }
        Union(c)
        | SmoothUnion { children: c, .. }
        | ChamferUnion { children: c, .. }
        | Intersect(c)
        | SmoothIntersect { children: c, .. } => {
            c.iter().map(non_lipschitz_margin).fold(0.0, f32::max)
        }
        Subtract { base, cut }
        | SmoothSubtract { base, cut, .. }
        | ChamferSubtract { base, cut, .. } => {
            non_lipschitz_margin(base).max(non_lipschitz_margin(cut))
        }
        Shell { child, .. }
        | Mirror { child, .. }
        | RadialArray { child, .. }
        | Material { child, .. }
        | Paint { child, .. } => non_lipschitz_margin(child),
        MaterialZone { base, .. } | PaintZone { base, .. } => non_lipschitz_margin(base),
        _ => 0.0,
    }
}

fn rotated_bounds_around(mn: Vec3, mx: Vec3, pivot: [f32; 3], rotate_deg: [f32; 3]) -> (Vec3, Vec3) {
    if is_zero3(&rotate_deg) {
        return (mn, mx);
    }
    let piv = Vec3::from_array(pivot);
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        rotate_deg[1].to_radians(),
        rotate_deg[0].to_radians(),
        rotate_deg[2].to_radians(),
    );
    let mut out_min = Vec3::splat(f32::INFINITY);
    let mut out_max = Vec3::splat(f32::NEG_INFINITY);
    for x in [mn.x, mx.x] {
        for y in [mn.y, mx.y] {
            for z in [mn.z, mx.z] {
                let p = piv + rot * (Vec3::new(x, y, z) - piv);
                out_min = out_min.min(p);
                out_max = out_max.max(p);
            }
        }
    }
    (out_min, out_max)
}

fn cos_range_on_interval(lo: f32, hi: f32) -> (f32, f32) {
    if hi - lo >= TAU {
        return (-1.0, 1.0);
    }
    let c0 = lo.cos();
    let c1 = hi.cos();
    let mut mn = c0.min(c1);
    let mut mx = c0.max(c1);
    let k_start = (lo / PI).ceil() as i32;
    let k_end = (hi / PI).floor() as i32;
    for k in k_start..=k_end {
        if k % 2 == 0 {
            mx = 1.0;
        } else {
            mn = -1.0;
        }
    }
    (mn, mx)
}

fn arc_bounds_2d(
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    a_min: f32,
    a_max: f32,
) -> (Vec2, Vec2) {
    let mut mn = Vec2::splat(f32::INFINITY);
    let mut mx = Vec2::splat(f32::NEG_INFINITY);
    for cx in [x0, x1] {
        for cy in [y0, y1] {
            let r = cx.hypot(cy);
            if r < 1e-6 {
                mn = mn.min(Vec2::ZERO);
                mx = mx.max(Vec2::ZERO);
                continue;
            }
            let base = cy.atan2(cx);
            let lo = base + a_min;
            let hi = base + a_max;
            let (c_min, c_max) = cos_range_on_interval(lo, hi);
            let (s_min, s_max) = cos_range_on_interval(lo - FRAC_PI_2, hi - FRAC_PI_2);
            mn.x = mn.x.min(r * c_min);
            mx.x = mx.x.max(r * c_max);
            mn.y = mn.y.min(r * s_min);
            mx.y = mx.y.max(r * s_max);
        }
    }
    (mn, mx)
}

pub fn estimate_bounds(node: &Sdf3DNode) -> (Vec3, Vec3) {
    match node {
        Sdf3DNode::Sphere { center, radius } => {
            let c = Vec3::from_array(*center);
            let r = Vec3::splat((*radius).abs());
            (c - r, c + r)
        }
        Sdf3DNode::Ellipsoid {
            center,
            radii,
            rotate_deg,
        } => {
            let c = Vec3::from_array(*center);
            let r = Vec3::from_array(*radii).abs();
            rotated_bounds_around(c - r, c + r, *center, *rotate_deg)
        }
        Sdf3DNode::Box {
            center,
            half_extents,
            rotate_deg,
        }
        | Sdf3DNode::RoundedBox {
            center,
            half_extents,
            rotate_deg,
            ..
        }
        | Sdf3DNode::Wedge {
            center,
            half_extents,
            rotate_deg,
        } => {
            let c = Vec3::from_array(*center);
            let h = Vec3::from_array(*half_extents).abs();
            rotated_bounds_around(c - h, c + h, *center, *rotate_deg)
        }
        Sdf3DNode::Capsule { a, b, ra, rb } => {
            let va = Vec3::from_array(*a);
            let vb = Vec3::from_array(*b);
            let r = Vec3::splat(ra.abs().max(rb.unwrap_or(*ra).abs()));
            (va.min(vb) - r, va.max(vb) + r)
        }
        Sdf3DNode::CappedCone { a, b, ra, rb } => {
            let va = Vec3::from_array(*a);
            let vb = Vec3::from_array(*b);
            let r = Vec3::splat(ra.abs().max(rb.abs()));
            (va.min(vb) - r, va.max(vb) + r)
        }
        Sdf3DNode::Cylinder {
            center,
            radius,
            half_height,
            rotate_deg,
        }
        | Sdf3DNode::RoundedCylinder {
            center,
            radius,
            half_height,
            rotate_deg,
            ..
        } => {
            let c = Vec3::from_array(*center);
            let h = Vec3::new(radius.abs(), half_height.abs(), radius.abs());
            rotated_bounds_around(c - h, c + h, *center, *rotate_deg)
        }
        Sdf3DNode::Cone {
            base,
            radius,
            height,
            rotate_deg,
        } => {
            let b = Vec3::from_array(*base);
            let r = radius.abs();
            let h = height.abs();
            rotated_bounds_around(
                Vec3::new(b.x - r, b.y, b.z - r),
                Vec3::new(b.x + r, b.y + h, b.z + r),
                *base,
                *rotate_deg,
            )
        }
        Sdf3DNode::EllipticalCone {
            base,
            radii,
            height,
            rotate_deg,
        } => {
            let b = Vec3::from_array(*base);
            let rx = radii[0].abs();
            let rz = radii[1].abs();
            let h = height.abs();
            rotated_bounds_around(
                Vec3::new(b.x - rx, b.y, b.z - rz),
                Vec3::new(b.x + rx, b.y + h, b.z + rz),
                *base,
                *rotate_deg,
            )
        }
        Sdf3DNode::Torus {
            center,
            major_radius,
            minor_radius,
            rotate_deg,
        } => {
            let c = Vec3::from_array(*center);
            let r = major_radius.abs() + minor_radius.abs();
            let h = Vec3::new(r, minor_radius.abs(), r);
            rotated_bounds_around(c - h, c + h, *center, *rotate_deg)
        }
        Sdf3DNode::Octahedron {
            center,
            size,
            rotate_deg,
        } => {
            let c = Vec3::from_array(*center);
            let h = Vec3::splat(size.abs());
            rotated_bounds_around(c - h, c + h, *center, *rotate_deg)
        }
        Sdf3DNode::Extrude2D {
            polygon,
            half_depth,
            bevel: _,
            center,
            rotate_deg,
        } => {
            let mut mn2 = Vec2::splat(f32::INFINITY);
            let mut mx2 = Vec2::splat(f32::NEG_INFINITY);
            for p in polygon {
                let v = Vec2::from_array(*p);
                mn2 = mn2.min(v);
                mx2 = mx2.max(v);
            }
            if !mn2.x.is_finite() {
                mn2 = Vec2::splat(-0.2);
                mx2 = Vec2::splat(0.2);
            }
            let c = Vec3::from_array(*center);
            let hz = half_depth.abs().max(0.01);
            let mn = c + Vec3::new(mn2.x, mn2.y, -hz);
            let mx = c + Vec3::new(mx2.x, mx2.y, hz);
            rotated_bounds_around(mn, mx, *center, *rotate_deg)
        }
        Sdf3DNode::Revolve2D {
            points,
            thickness,
            center,
            rotate_deg,
        } => {
            let pad = thickness.abs() * 0.5;
            let mut max_r = 0.05_f32;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for pt in points {
                max_r = max_r.max(pt[0].abs());
                min_y = min_y.min(pt[1]);
                max_y = max_y.max(pt[1]);
            }
            if !min_y.is_finite() {
                min_y = -0.5;
                max_y = 0.5;
            }
            let c = Vec3::from_array(*center);
            let r = max_r + pad;
            let mn = c + Vec3::new(-r, min_y - pad, -r);
            let mx = c + Vec3::new(r, max_y + pad, r);
            rotated_bounds_around(mn, mx, *center, *rotate_deg)
        }
        Sdf3DNode::SplineTube {
            points,
            radii,
            smooth,
        } => {
            if points.is_empty() {
                return (Vec3::splat(-0.5), Vec3::splat(0.5));
            }
            let max_r = radii.iter().copied().fold(0.2_f32, f32::max);
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            if *smooth && points.len() >= 2 {
                let n = points.len();
                let pt = |i: usize| Vec3::from_array(points[i]);
                let sub = (48 / (n - 1).max(1)).clamp(4, 10);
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
                    for s in 0..=sub {
                        let v = eval_catmull_rom_centripetal(p0, p1, p2, p3, s as f32 / sub as f32);
                        mn = mn.min(v);
                        mx = mx.max(v);
                    }
                }
            } else {
                for p in points {
                    let v = Vec3::from_array(*p);
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
            }
            (mn - Vec3::splat(max_r), mx + Vec3::splat(max_r))
        }
        Sdf3DNode::Union(children) => combine_bounds(children, 0.0),
        Sdf3DNode::Intersect(children) | Sdf3DNode::SmoothIntersect { children, .. } => {
            intersect_bounds(children)
        }
        Sdf3DNode::SmoothUnion { k, children } | Sdf3DNode::ChamferUnion { k, children } => {
            combine_bounds(children, *k * 0.5)
        }
        Sdf3DNode::Subtract { base, .. }
        | Sdf3DNode::SmoothSubtract { base, .. }
        | Sdf3DNode::ChamferSubtract { base, .. } => estimate_bounds(base),
        Sdf3DNode::Shell { thickness, child } => {
            let (mn, mx) = estimate_bounds(child);
            (mn - Vec3::splat(*thickness), mx + Vec3::splat(*thickness))
        }
        Sdf3DNode::Mirror { axes, child } => {
            let (mut mn, mut mx) = estimate_bounds(child);
            for i in 0..3 {
                if axes[i] {
                    let ext = mn[i].abs().max(mx[i].abs());
                    mn[i] = -ext;
                    mx[i] = ext;
                }
            }
            (mn, mx)
        }
        Sdf3DNode::Twist {
            angle_per_unit,
            child,
        } => {
            let (mn, mx) = estimate_bounds(child);
            let a0 = -angle_per_unit * mn.y;
            let a1 = -angle_per_unit * mx.y;
            let (xz_min, xz_max) =
                arc_bounds_2d(mn.x, mx.x, mn.z, mx.z, a0.min(a1), a0.max(a1));
            (
                Vec3::new(xz_min.x, mn.y, xz_min.y),
                Vec3::new(xz_max.x, mx.y, xz_max.y),
            )
        }
        Sdf3DNode::Bend {
            angle_per_unit,
            child,
        } => {
            let (mn, mx) = estimate_bounds(child);
            let mut r_max = 0.0_f32;
            for cx in [mn.x, mx.x] {
                for cy in [mn.y, mx.y] {
                    r_max = r_max.max(cx.hypot(cy));
                }
            }
            let theta_max = (angle_per_unit.abs() * r_max).min(PI);
            let (xy_min, xy_max) = arc_bounds_2d(mn.x, mx.x, mn.y, mx.y, -theta_max, theta_max);
            (
                Vec3::new(xy_min.x, xy_min.y, mn.z),
                Vec3::new(xy_max.x, xy_max.y, mx.z),
            )
        }
        Sdf3DNode::Taper { factor, child } => {
            let (mn, mx) = estimate_bounds(child);
            let s0 = (1.0 + mn.y * *factor).clamp(0.2, 5.0);
            let s1 = (1.0 + mx.y * *factor).clamp(0.2, 5.0);
            let s_min = s0.min(s1);
            let s_max = s0.max(s1);
            let x_min = (mn.x * s_min).min(mn.x * s_max);
            let x_max = (mx.x * s_min).max(mx.x * s_max);
            let z_min = (mn.z * s_min).min(mn.z * s_max);
            let z_max = (mx.z * s_min).max(mx.z * s_max);
            (
                Vec3::new(x_min, mn.y, z_min),
                Vec3::new(x_max, mx.y, z_max),
            )
        }
        Sdf3DNode::NoiseDisplace {
            amplitude, child, ..
        } => {
            let (mn, mx) = estimate_bounds(child);
            (
                mn - Vec3::splat(amplitude.abs()),
                mx + Vec3::splat(amplitude.abs()),
            )
        }
        Sdf3DNode::RadialArray { radius, child, .. } => {
            let (mn, mx) = estimate_bounds(child);
            let r = (mx - mn).length() * 0.5 + radius.abs();
            (Vec3::new(-r, mn.y, -r), Vec3::new(r, mx.y, r))
        }
        Sdf3DNode::Transform {
            translate,
            rotate_deg,
            scale,
            child,
        } => {
            let (mn, mx) = estimate_bounds(child);
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                rotate_deg[1].to_radians(),
                rotate_deg[0].to_radians(),
                rotate_deg[2].to_radians(),
            );
            let t = Vec3::from_array(*translate);
            let s = Vec3::from_array(*scale).max(Vec3::splat(0.01));
            let mut out_min = Vec3::splat(f32::INFINITY);
            let mut out_max = Vec3::splat(f32::NEG_INFINITY);
            for x in [mn.x, mx.x] {
                for y in [mn.y, mx.y] {
                    for z in [mn.z, mx.z] {
                        let p = t + rot * (Vec3::new(x, y, z) * s);
                        out_min = out_min.min(p);
                        out_max = out_max.max(p);
                    }
                }
            }
            (out_min, out_max)
        }
        Sdf3DNode::Material { child, .. } | Sdf3DNode::Paint { child, .. } => {
            estimate_bounds(child)
        }
        Sdf3DNode::MaterialZone { base, .. } | Sdf3DNode::PaintZone { base, .. } => {
            estimate_bounds(base)
        }
    }
}

fn combine_bounds(children: &[Sdf3DNode], pad: f32) -> (Vec3, Vec3) {
    if children.is_empty() {
        return (Vec3::splat(-0.5), Vec3::splat(0.5));
    }
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for c in children {
        let (cmn, cmx) = estimate_bounds(c);
        mn = mn.min(cmn);
        mx = mx.max(cmx);
    }
    (mn - Vec3::splat(pad), mx + Vec3::splat(pad))
}

fn intersect_bounds(children: &[Sdf3DNode]) -> (Vec3, Vec3) {
    if children.is_empty() {
        return (Vec3::splat(-0.5), Vec3::splat(0.5));
    }
    let mut mn = Vec3::splat(f32::NEG_INFINITY);
    let mut mx = Vec3::splat(f32::INFINITY);
    for c in children {
        let (cmn, cmx) = estimate_bounds(c);
        mn = mn.max(cmn);
        mx = mx.min(cmx);
    }
    if mn.x > mx.x || mn.y > mx.y || mn.z > mx.z {
        let c = (mn + mx) * 0.5;
        return (c - Vec3::splat(0.05), c + Vec3::splat(0.05));
    }
    (mn, mx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdf_eval::{SdfEvalContext, eval_sdf_sample};

    #[test]
    fn transform_and_inline_rotation_use_yxz_order() {
        let node = Sdf3DNode::Transform {
            translate: [0.0, 0.0, 0.0],
            rotate_deg: [30.0, 45.0, 15.0],
            scale: [1.0, 1.0, 1.0],
            child: Box::new(Sdf3DNode::Box {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.5, 0.2, 0.1],
                rotate_deg: [0.0, 0.0, 0.0],
            }),
        };
        let inline_box = Sdf3DNode::Box {
            center: [0.0, 0.0, 0.0],
            half_extents: [0.5, 0.2, 0.1],
            rotate_deg: [30.0, 45.0, 15.0],
        };
        let rot = Quat::from_euler(
            EulerRot::YXZ,
            45.0_f32.to_radians(),
            30.0_f32.to_radians(),
            15.0_f32.to_radians(),
        );
        let probe = rot * Vec3::new(0.5, 0.0, 0.0);
        assert!(eval_sdf(&node, probe).abs() < 1e-4);
        assert!(eval_sdf(&inline_box, probe).abs() < 1e-4);
    }

    #[test]
    fn taper_and_twist_bounds_stay_tight() {
        let tall = Sdf3DNode::Taper {
            factor: -0.3,
            child: Box::new(Sdf3DNode::Box {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.05, 1.0, 0.05],
                rotate_deg: [0.0, 0.0, 0.0],
            }),
        };
        let (mn, mx) = estimate_bounds(&tall);
        assert!(mx.x - mn.x < 0.2);
        assert!(mx.z - mn.z < 0.2);
        assert!((mx.y - mn.y - 2.0).abs() < 1e-4);

        let twisted = Sdf3DNode::Twist {
            angle_per_unit: 0.1,
            child: Box::new(Sdf3DNode::Box {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.05, 1.0, 0.05],
                rotate_deg: [0.0, 0.0, 0.0],
            }),
        };
        let (tmn, tmx) = estimate_bounds(&twisted);
        assert!(tmx.x - tmn.x < 0.2);
        assert!(tmx.z - tmn.z < 0.2);
    }

    #[test]
    fn capped_cone_extrude2d_revolve2d_and_multimat_zones_eval_cleanly() {
        let cc = Sdf3DNode::CappedCone {
            a: [0.0, 0.0, 0.0],
            b: [0.0, 1.0, 0.0],
            ra: 0.4,
            rb: 0.15,
        };
        assert!(eval_sdf(&cc, Vec3::new(0.0, 0.5, 0.0)) < 0.0);
        assert!(eval_sdf(&cc, Vec3::new(0.32, 0.9, 0.0)) > 0.0);

        let ex = Sdf3DNode::Extrude2D {
            polygon: vec![[-0.3, -0.3], [0.3, -0.3], [0.0, 0.4]],
            half_depth: 0.1,
            bevel: 0.02,
            center: [0.0, 0.0, 0.0],
            rotate_deg: [0.0, 0.0, 0.0],
        };
        assert!(eval_sdf(&ex, Vec3::new(0.0, 0.0, 0.0)) < 0.0);
        assert!(eval_sdf(&ex, Vec3::new(0.0, 0.0, 0.2)) > 0.0);

        let rev = Sdf3DNode::Revolve2D {
            points: vec![[0.2, 0.0], [0.4, 0.5], [0.25, 1.0]],
            thickness: 0.04,
            center: [0.0, 0.0, 0.0],
            rotate_deg: [0.0, 0.0, 0.0],
        };
        assert!(eval_sdf(&rev, Vec3::new(0.4, 0.5, 0.0)) < 0.0);
        assert!(eval_sdf(&rev, Vec3::new(0.0, 0.5, 0.0)) > 0.1);

        let tree = Sdf3DNode::MaterialZone {
            base: Box::new(Sdf3DNode::Sphere {
                center: [0.0, 0.0, 0.0],
                radius: 0.5,
            }),
            zone: Box::new(Sdf3DNode::Box {
                center: [0.0, 0.35, 0.0],
                half_extents: [0.6, 0.25, 0.6],
                rotate_deg: [0.0, 0.0, 0.0],
            }),
            material: String::from("hair"),
        };
        let (ctx, mats) = SdfEvalContext::build(&tree, "skin", None);
        assert_eq!(mats, vec!["skin", "hair"]);
        let top = eval_sdf_sample(&tree, Vec3::new(0.0, 0.48, 0.0), &ctx, 0, [1.0; 3], false);
        let bot = eval_sdf_sample(&tree, Vec3::new(0.0, -0.48, 0.0), &ctx, 0, [1.0; 3], false);
        assert_eq!(top.mat_id, 1);
        assert_eq!(bot.mat_id, 0);

        let legacy_ron = r#"RoundedBox(center: (0.0, 0.0, 0.0), half_extents: (0.3, 0.2, 0.1), radius: 0.04)"#;
        let parsed: Sdf3DNode = ron::from_str(legacy_ron).unwrap();
        assert!(eval_sdf(&parsed, Vec3::ZERO) < 0.0);
        let legacy_json = r#"{"RoundedBox":{"center":[0.0,0.0,0.0],"half_extents":[0.3,0.2,0.1],"radius":0.04}}"#;
        let parsed_json: Sdf3DNode = serde_json::from_str(legacy_json).unwrap();
        assert!(eval_sdf(&parsed_json, Vec3::ZERO) < 0.0);
    }

    #[test]
    fn smooth_spline_tube_and_legacy_primitives_eval_cleanly() {
        let spline = Sdf3DNode::SplineTube {
            points: vec![[0.0, 0.0, 0.0], [0.2, 0.4, 0.0], [0.0, 0.8, 0.2]],
            radii: vec![0.08, 0.06, 0.04],
            smooth: true,
        };
        assert!(eval_sdf(&spline, Vec3::new(0.0, 0.0, 0.0)) < 0.0);
        assert!(eval_sdf(&spline, Vec3::new(0.2, 0.4, 0.0)) < 0.0);

        let wedge = Sdf3DNode::Wedge {
            center: [0.0, 0.0, 0.0],
            half_extents: [0.3, 0.4, 0.2],
            rotate_deg: [0.0, 0.0, 0.0],
        };
        assert!(eval_sdf(&wedge, Vec3::new(0.0, -0.2, 0.0)) < 0.0);
        assert!(eval_sdf(&wedge, Vec3::new(0.0, 0.35, 0.15)) > 0.0);

        let rc = Sdf3DNode::RoundedCylinder {
            center: [0.0, 0.0, 0.0],
            radius: 0.4,
            half_height: 0.5,
            bevel: 0.08,
            rotate_deg: [0.0, 0.0, 0.0],
        };
        assert!(eval_sdf(&rc, Vec3::ZERO) < 0.0);
        assert!(eval_sdf(&rc, Vec3::new(0.4, 0.5, 0.0)) > 0.0);

        let ec = Sdf3DNode::EllipticalCone {
            base: [0.0, 0.0, 0.0],
            radii: [0.4, 0.2],
            height: 0.8,
            rotate_deg: [0.0, 0.0, 0.0],
        };
        assert!(eval_sdf(&ec, Vec3::new(0.0, 0.2, 0.0)) < 0.0);
        assert!(eval_sdf(&ec, Vec3::new(0.0, 0.2, 0.35)) > 0.0);

        let si = Sdf3DNode::SmoothIntersect {
            k: 0.1,
            children: vec![
                Sdf3DNode::Sphere {
                    center: [0.0, 0.0, 0.0],
                    radius: 0.5,
                },
                Sdf3DNode::Box {
                    center: [0.2, 0.0, 0.0],
                    half_extents: [0.4, 0.4, 0.4],
                    rotate_deg: [0.0, 0.0, 0.0],
                },
            ],
        };
        assert!(eval_sdf(&si, Vec3::new(0.1, 0.0, 0.0)) < 0.0);
        assert!(eval_sdf(&si, Vec3::new(-0.4, 0.0, 0.0)) > 0.0);
    }
}
