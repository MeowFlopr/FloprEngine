use crate::render3d::types::LineVertex3D;
use crate::types::srgb_rgba_to_linear;
use flopr_core::{CharacterController3D, Collider3D, ColliderShape3D, EngineWorld, EntityMeta};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

pub(crate) fn push_line(verts: &mut Vec<LineVertex3D>, a: Vec3, b: Vec3, srgb_color: [f32; 4]) {
    let col = srgb_rgba_to_linear(srgb_color);
    verts.push(LineVertex3D {
        position: a.to_array(),
        color: col,
    });
    verts.push(LineVertex3D {
        position: b.to_array(),
        color: col,
    });
}

pub(crate) fn push_wire_aabb(
    verts: &mut Vec<LineVertex3D>,
    model: Mat4,
    min_b: [f32; 3],
    max_b: [f32; 3],
    srgb_color: [f32; 4],
) {
    let mn = Vec3::from_array(min_b);
    let mx = Vec3::from_array(max_b);
    let pts = [
        Vec3::new(mn.x, mn.y, mn.z),
        Vec3::new(mx.x, mn.y, mn.z),
        Vec3::new(mx.x, mn.y, mx.z),
        Vec3::new(mn.x, mn.y, mx.z),
        Vec3::new(mn.x, mx.y, mn.z),
        Vec3::new(mx.x, mx.y, mn.z),
        Vec3::new(mx.x, mx.y, mx.z),
        Vec3::new(mn.x, mx.y, mx.z),
    ]
    .map(|p| model.transform_point3(p));

    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (i, j) in edges {
        push_line(verts, pts[i], pts[j], srgb_color);
    }
}

pub(crate) fn push_wire_sphere(
    verts: &mut Vec<LineVertex3D>,
    center: Vec3,
    radius: f32,
    srgb_color: [f32; 4],
) {
    let segs = 24;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (c0, s0) = (a0.cos() * radius, a0.sin() * radius);
        let (c1, s1) = (a1.cos() * radius, a1.sin() * radius);
        push_line(verts, center + Vec3::new(c0, s0, 0.0), center + Vec3::new(c1, s1, 0.0), srgb_color);
        push_line(verts, center + Vec3::new(c0, 0.0, s0), center + Vec3::new(c1, 0.0, s1), srgb_color);
        push_line(verts, center + Vec3::new(0.0, c0, s0), center + Vec3::new(0.0, c1, s1), srgb_color);
    }
}

pub(crate) fn push_wire_capsule(
    verts: &mut Vec<LineVertex3D>,
    center: Vec3,
    radius: f32,
    half_height: f32,
    srgb_color: [f32; 4],
) {
    let segs = 20;
    let top = center + Vec3::Y * half_height;
    let bot = center - Vec3::Y * half_height;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let p0 = Vec3::new(a0.cos() * radius, 0.0, a0.sin() * radius);
        let p1 = Vec3::new(a1.cos() * radius, 0.0, a1.sin() * radius);
        push_line(verts, top + p0, top + p1, srgb_color);
        push_line(verts, bot + p0, bot + p1, srgb_color);
    }
    for dir in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        push_line(verts, bot + dir * radius, top + dir * radius, srgb_color);
    }
    let half_segs = 10;
    for i in 0..half_segs {
        let a0 = (i as f32 / half_segs as f32) * std::f32::consts::PI;
        let a1 = ((i + 1) as f32 / half_segs as f32) * std::f32::consts::PI;
        push_line(
            verts,
            top + Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.0),
            top + Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.0),
            srgb_color,
        );
        push_line(
            verts,
            bot + Vec3::new(a0.cos() * radius, -a0.sin() * radius, 0.0),
            bot + Vec3::new(a1.cos() * radius, -a1.sin() * radius, 0.0),
            srgb_color,
        );
        push_line(
            verts,
            top + Vec3::new(0.0, a0.sin() * radius, a0.cos() * radius),
            top + Vec3::new(0.0, a1.sin() * radius, a1.cos() * radius),
            srgb_color,
        );
        push_line(
            verts,
            bot + Vec3::new(0.0, -a0.sin() * radius, a0.cos() * radius),
            bot + Vec3::new(0.0, -a1.sin() * radius, a1.cos() * radius),
            srgb_color,
        );
    }
}

pub(crate) fn push_light_gizmo(
    verts: &mut Vec<LineVertex3D>,
    pos: Vec3,
    dir: Vec3,
    color: [f32; 3],
    is_directional: bool,
    range: f32,
) {
    let c = [color[0], color[1], color[2], 0.85];
    push_wire_sphere(verts, pos, 0.2, c);
    let d = dir.normalize_or_zero();
    if d.length_squared() > 1e-5 {
        push_line(verts, pos, pos + d * 1.2, c);
    }
    if !is_directional && range > 0.1 {
        let faint = [color[0], color[1], color[2], 0.25];
        let segs = 24;
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            push_line(
                verts,
                pos + Vec3::new(a0.cos() * range, 0.0, a0.sin() * range),
                pos + Vec3::new(a1.cos() * range, 0.0, a1.sin() * range),
                faint,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_area_light_gizmo(
    verts: &mut Vec<LineVertex3D>,
    pos: Vec3,
    normal: Vec3,
    right: Vec3,
    up: Vec3,
    hw: f32,
    hh: f32,
    color: [f32; 3],
) {
    let c = [color[0], color[1], color[2], 0.9];
    let p0 = pos - right * hw - up * hh;
    let p1 = pos + right * hw - up * hh;
    let p2 = pos + right * hw + up * hh;
    let p3 = pos - right * hw + up * hh;
    push_line(verts, p0, p1, c);
    push_line(verts, p1, p2, c);
    push_line(verts, p2, p3, c);
    push_line(verts, p3, p0, c);
    let n = normal.normalize_or_zero();
    if n.length_squared() > 1e-5 {
        push_line(verts, pos, pos + n * 0.85, c);
    }
}

pub(crate) fn push_camera_frustum_gizmo(
    verts: &mut Vec<LineVertex3D>,
    pos: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    srgb_color: [f32; 4],
) {
    let tip = pos + forward * 0.9;
    let hw = 0.45;
    let hh = 0.28;
    let corners = [
        tip - right * hw - up * hh,
        tip + right * hw - up * hh,
        tip + right * hw + up * hh,
        tip - right * hw + up * hh,
    ];
    for c in corners {
        push_line(verts, pos, c, srgb_color);
    }
    for i in 0..4 {
        push_line(verts, corners[i], corners[(i + 1) % 4], srgb_color);
    }
}

pub(crate) fn push_colliders_3d(verts: &mut Vec<LineVertex3D>, world: &EngineWorld) {
    for (meta, col) in world.ecs.query::<(&EntityMeta, &Collider3D)>().iter() {
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let wt = world.world_transform(meta.id);
        let rot = Quat::from_euler(
            glam::EulerRot::XYZ,
            wt.rotation_deg[0].to_radians(),
            wt.rotation_deg[1].to_radians(),
            wt.rotation_deg[2].to_radians(),
        );
        let scale = Vec3::from_array(wt.scale);
        let center = Vec3::from_array(wt.position) + rot * (Vec3::from_array(col.offset) * scale);
        let color = if col.is_trigger {
            [1.0, 0.85, 0.2, 0.9]
        } else if col.is_static {
            [0.35, 0.88, 0.45, 0.85]
        } else {
            [0.35, 0.78, 1.0, 0.9]
        };
        match &col.shape {
            ColliderShape3D::Box { half_extents } => {
                let h = Vec3::new(
                    half_extents[0] * scale.x.abs(),
                    half_extents[1] * scale.y.abs(),
                    half_extents[2] * scale.z.abs(),
                );
                let m = Mat4::from_rotation_translation(rot, center);
                push_wire_aabb(verts, m, (-h).to_array(), h.to_array(), color);
            }
            ColliderShape3D::Sphere { radius } => {
                let r = radius * scale.x.abs().max(scale.y.abs()).max(scale.z.abs());
                push_wire_sphere(verts, center, r, color);
            }
            ColliderShape3D::Capsule {
                radius,
                half_height,
            }
            | ColliderShape3D::Cylinder {
                radius,
                half_height,
            } => {
                let r = radius * scale.x.abs().max(scale.z.abs());
                let hh = half_height * scale.y.abs();
                push_wire_capsule(verts, center, r, hh, color);
            }
            ColliderShape3D::TriMesh => {
                let m = Mat4::from_scale_rotation_translation(scale, rot, center);
                push_wire_aabb(verts, m, [-0.5; 3], [0.5; 3], color);
            }
            ColliderShape3D::ConvexHull(_) | ColliderShape3D::Compound(_) => {
                let aabb = flopr_core::shapes::shape_world_aabb(&col.shape, Vec3::ZERO, Quat::IDENTITY, 0);
                let m = Mat4::from_scale_rotation_translation(scale, rot, center);
                push_wire_aabb(verts, m, aabb.min.to_array(), aabb.max.to_array(), color);
            }
        }
    }
    for (meta, ctrl) in world
        .ecs
        .query::<(&EntityMeta, &CharacterController3D)>()
        .iter()
    {
        if !ctrl.enabled || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let wt = world.world_transform(meta.id);
        push_wire_capsule(
            verts,
            Vec3::from_array(wt.position),
            ctrl.radius,
            ctrl.half_height,
            [0.95, 0.45, 0.95, 0.9],
        );
    }
}
