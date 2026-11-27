use crate::batch2d::push_quad;
use crate::types::Vertex;
use glam::{Mat4, Vec3, Vec4};

pub(crate) fn transform_normal(model: Mat4, n: Vec3) -> Vec3 {
    (model * Vec4::new(n.x, n.y, n.z, 0.0))
        .truncate()
        .normalize_or_zero()
}

pub(crate) fn push_grid_3d(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let extent = 10.0;
    let half_w = 0.015;
    let y = -0.005;
    for i in -10..=10 {
        let p = i as f32;
        let col = if i == 0 {
            [0.38, 0.44, 0.56, 0.9]
        } else {
            [0.20, 0.22, 0.28, 0.7]
        };
        push_quad(
            vertices,
            indices,
            [
                Vec3::new(p - half_w, y, -extent),
                Vec3::new(p + half_w, y, -extent),
                Vec3::new(p + half_w, y, extent),
                Vec3::new(p - half_w, y, extent),
            ],
            Vec3::Y,
            col,
            0.0,
        );
        push_quad(
            vertices,
            indices,
            [
                Vec3::new(-extent, y, p - half_w),
                Vec3::new(extent, y, p - half_w),
                Vec3::new(extent, y, p + half_w),
                Vec3::new(-extent, y, p + half_w),
            ],
            Vec3::Y,
            col,
            0.0,
        );
    }
}

pub(crate) fn push_cube(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    color: [f32; 4],
    lit: f32,
) {
    let faces: [([Vec3; 4], Vec3); 6] = [
        (
            [
                Vec3::new(-0.5, -0.5, 0.5),
                Vec3::new(0.5, -0.5, 0.5),
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(-0.5, 0.5, 0.5),
            ],
            Vec3::Z,
        ),
        (
            [
                Vec3::new(0.5, -0.5, -0.5),
                Vec3::new(-0.5, -0.5, -0.5),
                Vec3::new(-0.5, 0.5, -0.5),
                Vec3::new(0.5, 0.5, -0.5),
            ],
            Vec3::NEG_Z,
        ),
        (
            [
                Vec3::new(0.5, -0.5, 0.5),
                Vec3::new(0.5, -0.5, -0.5),
                Vec3::new(0.5, 0.5, -0.5),
                Vec3::new(0.5, 0.5, 0.5),
            ],
            Vec3::X,
        ),
        (
            [
                Vec3::new(-0.5, -0.5, -0.5),
                Vec3::new(-0.5, -0.5, 0.5),
                Vec3::new(-0.5, 0.5, 0.5),
                Vec3::new(-0.5, 0.5, -0.5),
            ],
            Vec3::NEG_X,
        ),
        (
            [
                Vec3::new(-0.5, 0.5, 0.5),
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(0.5, 0.5, -0.5),
                Vec3::new(-0.5, 0.5, -0.5),
            ],
            Vec3::Y,
        ),
        (
            [
                Vec3::new(-0.5, -0.5, -0.5),
                Vec3::new(0.5, -0.5, -0.5),
                Vec3::new(0.5, -0.5, 0.5),
                Vec3::new(-0.5, -0.5, 0.5),
            ],
            Vec3::NEG_Y,
        ),
    ];

    for (pts, norm) in faces {
        let tp = pts.map(|v| model.transform_point3(v));
        let tn = transform_normal(model, norm);
        push_quad(vertices, indices, tp, tn, color, lit);
    }
}

pub(crate) fn push_plane(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    color: [f32; 4],
    lit: f32,
) {
    let pts = [
        Vec3::new(-0.5, 0.0, 0.5),
        Vec3::new(0.5, 0.0, 0.5),
        Vec3::new(0.5, 0.0, -0.5),
        Vec3::new(-0.5, 0.0, -0.5),
    ]
    .map(|v| model.transform_point3(v));
    let tn = transform_normal(model, Vec3::Y);
    push_quad(vertices, indices, pts, tn, color, lit);
}

pub(crate) fn push_pyramid(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    color: [f32; 4],
    lit: f32,
) {
    let base_pts = [
        Vec3::new(-0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(-0.5, -0.5, -0.5),
    ]
    .map(|v| model.transform_point3(v));
    let apex = model.transform_point3(Vec3::new(0.0, 0.5, 0.0));
    push_quad(
        vertices,
        indices,
        base_pts,
        transform_normal(model, Vec3::NEG_Y),
        color,
        lit,
    );

    for i in 0..4 {
        let a = base_pts[i];
        let b = base_pts[(i + 1) % 4];
        let n = (b - a).cross(apex - a).normalize_or_zero().to_array();
        let start = vertices.len() as u32;
        let lin = crate::types::srgb_rgba_to_linear(color);
        for p in [a, b, apex] {
            vertices.push(Vertex {
                position: p.to_array(),
                normal: n,
                color: lin,
                lit,
                uv: [0.5, 0.5],
                shader_params: [0.0; 4],
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2]);
    }
}

pub(crate) fn push_wire_box_3d(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    color: [f32; 4],
    pad: f32,
) {
    let s = 0.5 + pad;
    let corners = [
        Vec3::new(-s, -s, s),
        Vec3::new(s, -s, s),
        Vec3::new(s, s, s),
        Vec3::new(-s, s, s),
    ]
    .map(|v| model.transform_point3(v));
    let t = 0.025;
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        let up = Vec3::Y * t;
        push_quad(
            vertices,
            indices,
            [a - up, b - up, b + up, a + up],
            Vec3::Z,
            color,
            0.0,
        );
    }
}
