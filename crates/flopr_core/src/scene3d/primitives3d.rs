use crate::components::MeshKind;
use crate::scene3d::mesh_data::{MeshData3D, MeshVertex3D};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

fn push_vertex(
    vertices: &mut Vec<MeshVertex3D>,
    pos: Vec3,
    norm: Vec3,
    uv: [f32; 2],
) -> u32 {
    let idx = vertices.len() as u32;
    vertices.push(MeshVertex3D {
        position: pos.to_array(),
        normal: norm.normalize_or_zero().to_array(),
        uv,
        ..Default::default()
    });
    idx
}

fn push_quad_ccw(
    vertices: &mut Vec<MeshVertex3D>,
    indices: &mut Vec<u32>,
    pts: [Vec3; 4],
    norm: Vec3,
) {
    let start = vertices.len() as u32;
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for i in 0..4 {
        push_vertex(vertices, pts[i], norm, uvs[i]);
    }
    indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
}

pub fn build_cube() -> MeshData3D {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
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
        push_quad_ccw(&mut vertices, &mut indices, pts, norm);
    }
    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_plane(subdivisions: u32) -> MeshData3D {
    let sub = subdivisions.max(1);
    let stride = sub + 1;
    let mut vertices = Vec::with_capacity((stride * stride) as usize);
    let mut indices = Vec::with_capacity((sub * sub * 6) as usize);
    for z in 0..=sub {
        let v = z as f32 / sub as f32;
        let pz = 0.5 - v;
        for x in 0..=sub {
            let u = x as f32 / sub as f32;
            let px = -0.5 + u;
            push_vertex(&mut vertices, Vec3::new(px, 0.0, pz), Vec3::Y, [u, 1.0 - v]);
        }
    }
    for z in 0..sub {
        for x in 0..sub {
            let a = z * stride + x;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_pyramid() -> MeshData3D {
    let mut vertices = Vec::with_capacity(16);
    let mut indices = Vec::with_capacity(18);
    let base = [
        Vec3::new(-0.5, -0.5, -0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(-0.5, -0.5, 0.5),
    ];
    push_quad_ccw(&mut vertices, &mut indices, base, Vec3::NEG_Y);

    let ring = [
        Vec3::new(-0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(-0.5, -0.5, -0.5),
    ];
    let apex = Vec3::new(0.0, 0.5, 0.0);
    for i in 0..4 {
        let a = ring[i];
        let b = ring[(i + 1) % 4];
        let n = (b - a).cross(apex - a).normalize_or_zero();
        let i0 = push_vertex(&mut vertices, a, n, [0.0, 1.0]);
        let i1 = push_vertex(&mut vertices, b, n, [1.0, 1.0]);
        let i2 = push_vertex(&mut vertices, apex, n, [0.5, 0.0]);
        indices.extend_from_slice(&[i0, i1, i2]);
    }
    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_sphere(rings: u32, sectors: u32) -> MeshData3D {
    let r_cnt = rings.max(6);
    let s_cnt = sectors.max(8);
    let radius = 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=r_cnt {
        let v = r as f32 / r_cnt as f32;
        let phi = v * PI;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        for s in 0..=s_cnt {
            let u = s as f32 / s_cnt as f32;
            let theta = u * TAU;
            let norm = Vec3::new(sin_p * theta.cos(), cos_p, sin_p * theta.sin());
            push_vertex(&mut vertices, norm * radius, norm, [u, v]);
        }
    }
    let stride = s_cnt + 1;
    for r in 0..r_cnt {
        for s in 0..s_cnt {
            let a = r * stride + s;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_capsule(radius: f32, half_height: f32, rings: u32, sectors: u32) -> MeshData3D {
    let hemi_rings = rings.max(4);
    let s_cnt = sectors.max(8);
    let total_rings = hemi_rings * 2 + 1;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for r in 0..=total_rings {
        let (y_center, phi) = if r <= hemi_rings {
            let t = r as f32 / hemi_rings as f32;
            (half_height, t * (PI * 0.5))
        } else {
            let t = (r - hemi_rings - 1) as f32 / hemi_rings as f32;
            (-half_height, PI * 0.5 + t * (PI * 0.5))
        };
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        let v = r as f32 / total_rings as f32;
        for s in 0..=s_cnt {
            let u = s as f32 / s_cnt as f32;
            let theta = u * TAU;
            let norm = Vec3::new(sin_p * theta.cos(), cos_p, sin_p * theta.sin());
            let pos = Vec3::new(
                norm.x * radius,
                y_center + norm.y * radius,
                norm.z * radius,
            );
            push_vertex(&mut vertices, pos, norm, [u, v]);
        }
    }

    let stride = s_cnt + 1;
    for r in 0..total_rings {
        for s in 0..s_cnt {
            let a = r * stride + s;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_cylinder(radius: f32, height: f32, sectors: u32) -> MeshData3D {
    let s_cnt = sectors.max(8);
    let hh = height * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let side_base = vertices.len() as u32;
    for row in 0..=1 {
        let y = if row == 0 { hh } else { -hh };
        let v = row as f32;
        for s in 0..=s_cnt {
            let u = s as f32 / s_cnt as f32;
            let theta = u * TAU;
            let norm = Vec3::new(theta.cos(), 0.0, theta.sin());
            let pos = Vec3::new(norm.x * radius, y, norm.z * radius);
            push_vertex(&mut vertices, pos, norm, [u, v]);
        }
    }
    let stride = s_cnt + 1;
    for s in 0..s_cnt {
        let a = side_base + s;
        let b = a + 1;
        let c = a + stride;
        let d = c + 1;
        indices.extend_from_slice(&[a, b, d, a, d, c]);
    }

    let top_center = push_vertex(&mut vertices, Vec3::new(0.0, hh, 0.0), Vec3::Y, [0.5, 0.5]);
    let top_ring = vertices.len() as u32;
    for s in 0..=s_cnt {
        let theta = (s as f32 / s_cnt as f32) * TAU;
        let c = theta.cos();
        let sn = theta.sin();
        push_vertex(
            &mut vertices,
            Vec3::new(c * radius, hh, sn * radius),
            Vec3::Y,
            [0.5 + 0.5 * c, 0.5 + 0.5 * sn],
        );
    }
    for s in 0..s_cnt {
        indices.extend_from_slice(&[top_center, top_ring + s + 1, top_ring + s]);
    }

    let bot_center = push_vertex(&mut vertices, Vec3::new(0.0, -hh, 0.0), Vec3::NEG_Y, [0.5, 0.5]);
    let bot_ring = vertices.len() as u32;
    for s in 0..=s_cnt {
        let theta = (s as f32 / s_cnt as f32) * TAU;
        let c = theta.cos();
        let sn = theta.sin();
        push_vertex(
            &mut vertices,
            Vec3::new(c * radius, -hh, sn * radius),
            Vec3::NEG_Y,
            [0.5 + 0.5 * c, 0.5 + 0.5 * sn],
        );
    }
    for s in 0..s_cnt {
        indices.extend_from_slice(&[bot_center, bot_ring + s, bot_ring + s + 1]);
    }

    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_cone(radius: f32, height: f32, sectors: u32) -> MeshData3D {
    let s_cnt = sectors.max(8);
    let hh = height * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let slope = radius / height.max(1e-4);

    for s in 0..s_cnt {
        let u0 = s as f32 / s_cnt as f32;
        let u1 = (s + 1) as f32 / s_cnt as f32;
        let t0 = u0 * TAU;
        let t1 = u1 * TAU;
        let tm = 0.5 * (t0 + t1);
        let p0 = Vec3::new(t0.cos() * radius, -hh, t0.sin() * radius);
        let p1 = Vec3::new(t1.cos() * radius, -hh, t1.sin() * radius);
        let n0 = Vec3::new(t0.cos(), slope, t0.sin()).normalize_or_zero();
        let n1 = Vec3::new(t1.cos(), slope, t1.sin()).normalize_or_zero();
        let nm = Vec3::new(tm.cos(), slope, tm.sin()).normalize_or_zero();
        let i0 = push_vertex(&mut vertices, p0, n0, [u0, 1.0]);
        let i1 = push_vertex(&mut vertices, p1, n1, [u1, 1.0]);
        let ia = push_vertex(&mut vertices, Vec3::new(0.0, hh, 0.0), nm, [0.5 * (u0 + u1), 0.0]);
        indices.extend_from_slice(&[i0, ia, i1]);
    }

    let bot_center = push_vertex(&mut vertices, Vec3::new(0.0, -hh, 0.0), Vec3::NEG_Y, [0.5, 0.5]);
    let bot_ring = vertices.len() as u32;
    for s in 0..=s_cnt {
        let theta = (s as f32 / s_cnt as f32) * TAU;
        let c = theta.cos();
        let sn = theta.sin();
        push_vertex(
            &mut vertices,
            Vec3::new(c * radius, -hh, sn * radius),
            Vec3::NEG_Y,
            [0.5 + 0.5 * c, 0.5 + 0.5 * sn],
        );
    }
    for s in 0..s_cnt {
        indices.extend_from_slice(&[bot_center, bot_ring + s, bot_ring + s + 1]);
    }

    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_torus(major_r: f32, minor_r: f32, major_seg: u32, minor_seg: u32) -> MeshData3D {
    let maj = major_seg.max(8);
    let min = minor_seg.max(6);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for i in 0..=maj {
        let u = i as f32 / maj as f32;
        let theta = u * TAU;
        let ct = theta.cos();
        let st = theta.sin();
        let center = Vec3::new(ct * major_r, 0.0, st * major_r);
        for j in 0..=min {
            let v = j as f32 / min as f32;
            let phi = v * TAU;
            let cp = phi.cos();
            let sp = phi.sin();
            let norm = Vec3::new(ct * cp, sp, st * cp);
            let pos = center + norm * minor_r;
            push_vertex(&mut vertices, pos, norm, [u, v]);
        }
    }

    let stride = min + 1;
    for i in 0..maj {
        for j in 0..min {
            let a = i * stride + j;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }

    let mut mesh = MeshData3D {
        vertices,
        indices,
        ..Default::default()
    };
    mesh.recompute_bounds();
    mesh.recompute_tangents();
    mesh
}

pub fn build_primitive_mesh_key(shape: &str) -> Option<&'static str> {
    match shape.trim().to_ascii_lowercase().as_str() {
        "cube" | "box" => Some("cube"),
        "sphere" => Some("sphere"),
        "cylinder" => Some("cylinder"),
        "capsule" => Some("capsule"),
        "plane" | "quad" => Some("plane"),
        "cone" => Some("cone"),
        "pyramid" => Some("pyramid"),
        "torus" => Some("torus"),
        _ => None,
    }
}

pub fn mesh_kind_from_key(shape: &str) -> Option<MeshKind> {
    match build_primitive_mesh_key(shape)? {
        "cube" => Some(MeshKind::Cube),
        "sphere" => Some(MeshKind::Sphere),
        "cylinder" => Some(MeshKind::Cylinder),
        "capsule" => Some(MeshKind::Capsule),
        "plane" => Some(MeshKind::Plane),
        "cone" => Some(MeshKind::Cone),
        "pyramid" => Some(MeshKind::Pyramid),
        "torus" => Some(MeshKind::Torus),
        _ => None,
    }
}

pub fn build_primitive(kind: MeshKind) -> MeshData3D {
    match kind {
        MeshKind::Cube | MeshKind::Asset => build_cube(),
        MeshKind::Plane => build_plane(1),
        MeshKind::Pyramid => build_pyramid(),
        MeshKind::Sphere => build_sphere(20, 32),
        MeshKind::Capsule => build_capsule(0.4, 0.4, 10, 24),
        MeshKind::Cylinder => build_cylinder(0.5, 1.0, 24),
        MeshKind::Cone => build_cone(0.5, 1.0, 24),
        MeshKind::Torus => build_torus(0.36, 0.14, 32, 16),
    }
}
