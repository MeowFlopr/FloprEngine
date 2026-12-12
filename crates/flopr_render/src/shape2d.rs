use crate::types::{Vertex, srgb_rgba_to_linear};
use flopr_core::{Shape2D, ShapeKind2D};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

fn push_vertex(vertices: &mut Vec<Vertex>, p: Vec3, color_lin: [f32; 4]) -> u32 {
    let idx = vertices.len() as u32;
    vertices.push(Vertex {
        position: p.to_array(),
        normal: [0.0, 0.0, 1.0],
        color: color_lin,
        lit: 0.0,
        uv: [0.5, 0.5],
        shader_params: [0.0; 4],
    });
    idx
}

fn build_contour(kind: &ShapeKind2D) -> (Vec<Vec2>, bool) {
    match kind {
        ShapeKind2D::Rect {
            size,
            corner_radius,
        } => {
            let hx = (size[0].abs() * 0.5).max(0.5);
            let hy = (size[1].abs() * 0.5).max(0.5);
            let r = corner_radius.clamp(0.0, hx.min(hy));
            if r < 0.5 {
                let pts = vec![
                    Vec2::new(-hx, -hy),
                    Vec2::new(hx, -hy),
                    Vec2::new(hx, hy),
                    Vec2::new(-hx, hy),
                ];
                return (pts, true);
            }
            let arc_segs = 6usize;
            let corners = [
                (Vec2::new(hx - r, hy - r), 0.0),
                (Vec2::new(-hx + r, hy - r), FRAC_PI_2),
                (Vec2::new(-hx + r, -hy + r), std::f32::consts::PI),
                (Vec2::new(hx - r, -hy + r), std::f32::consts::PI + FRAC_PI_2),
            ];
            let mut pts = Vec::with_capacity(corners.len() * (arc_segs + 1));
            for (center, start_a) in corners {
                for s in 0..=arc_segs {
                    let a = start_a + (s as f32 / arc_segs as f32) * FRAC_PI_2;
                    pts.push(center + Vec2::new(a.cos() * r, a.sin() * r));
                }
            }
            (pts, true)
        }
        ShapeKind2D::Circle { radius, segments } => {
            let n = (*segments).clamp(8, 128) as usize;
            let r = radius.abs().max(0.5);
            let pts = (0..n)
                .map(|i| {
                    let a = (i as f32 / n as f32) * TAU;
                    Vec2::new(a.cos() * r, a.sin() * r)
                })
                .collect();
            (pts, true)
        }
        ShapeKind2D::Ring {
            outer_radius,
            segments,
            ..
        } => {
            let n = (*segments).clamp(8, 128) as usize;
            let r = outer_radius.abs().max(0.5);
            let pts = (0..n)
                .map(|i| {
                    let a = (i as f32 / n as f32) * TAU;
                    Vec2::new(a.cos() * r, a.sin() * r)
                })
                .collect();
            (pts, true)
        }
        ShapeKind2D::Polygon { radius, sides } => {
            let n = (*sides).clamp(3, 64) as usize;
            let r = radius.abs().max(0.5);
            let pts = (0..n)
                .map(|i| {
                    let a = FRAC_PI_2 + (i as f32 / n as f32) * TAU;
                    Vec2::new(a.cos() * r, a.sin() * r)
                })
                .collect();
            (pts, true)
        }
        ShapeKind2D::Star {
            outer_radius,
            inner_radius,
            points,
        } => {
            let n = (*points).clamp(3, 32) as usize;
            let r_out = outer_radius.abs().max(0.5);
            let r_in = inner_radius.abs().clamp(0.1, r_out);
            let total = n * 2;
            let pts = (0..total)
                .map(|i| {
                    let a = FRAC_PI_2 + (i as f32 / total as f32) * TAU;
                    let r = if i % 2 == 0 { r_out } else { r_in };
                    Vec2::new(a.cos() * r, a.sin() * r)
                })
                .collect();
            (pts, true)
        }
        ShapeKind2D::Polyline { points, closed } => {
            let pts = points.iter().map(|p| Vec2::from_array(*p)).collect();
            (pts, *closed)
        }
    }
}

fn push_fill(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    shape: &Shape2D,
    contour: &[Vec2],
    closed: bool,
) {
    if shape.fill_color[3] <= 0.004 || !closed || contour.len() < 3 {
        return;
    }
    let lin = srgb_rgba_to_linear(shape.fill_color);

    if let ShapeKind2D::Ring {
        outer_radius,
        inner_radius,
        segments,
    } = shape.kind
    {
        let n = segments.clamp(8, 128) as usize;
        let r_out = outer_radius.abs().max(0.5);
        let r_in = inner_radius.abs().clamp(0.0, r_out);
        let base = vertices.len() as u32;
        for i in 0..n {
            let a = (i as f32 / n as f32) * TAU;
            let c = a.cos();
            let s = a.sin();
            push_vertex(vertices, model.transform_point3(Vec3::new(c * r_in, s * r_in, 0.0)), lin);
            push_vertex(
                vertices,
                model.transform_point3(Vec3::new(c * r_out, s * r_out, 0.0)),
                lin,
            );
        }
        for i in 0..n {
            let next = (i + 1) % n;
            let i0 = base + (i as u32) * 2;
            let o0 = i0 + 1;
            let i1 = base + (next as u32) * 2;
            let o1 = i1 + 1;
            indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
        }
        return;
    }

    let center_local = contour.iter().copied().sum::<Vec2>() / contour.len() as f32;
    let center_idx = push_vertex(
        vertices,
        model.transform_point3(Vec3::new(center_local.x, center_local.y, 0.0)),
        lin,
    );
    let ring_base = vertices.len() as u32;
    for p in contour {
        push_vertex(
            vertices,
            model.transform_point3(Vec3::new(p.x, p.y, 0.0)),
            lin,
        );
    }
    let n = contour.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend_from_slice(&[center_idx, ring_base + i, ring_base + j]);
    }
}

fn slice_contour_range(contour: &[Vec2], closed: bool, seg_lens: &[f32], total_len: f32, s0: f32, s1: f32) -> Vec<Vec2> {
    let target0 = (s0 * total_len).clamp(0.0, total_len);
    let target1 = (s1 * total_len).clamp(0.0, total_len);
    if target1 - target0 <= 1e-4 {
        return Vec::new();
    }

    let seg_count = if closed { contour.len() } else { contour.len() - 1 };
    let mut out = Vec::new();
    let mut acc = 0.0f32;
    for i in 0..seg_count {
        let len = seg_lens[i];
        let seg_start = acc;
        let seg_end = acc + len;
        acc = seg_end;
        if seg_end < target0 || seg_start > target1 || len <= 1e-6 {
            continue;
        }
        let p_a = contour[i];
        let p_b = contour[(i + 1) % contour.len()];
        let u0 = ((target0 - seg_start) / len).clamp(0.0, 1.0);
        let u1 = ((target1 - seg_start) / len).clamp(0.0, 1.0);
        if u1 <= u0 + 1e-6 {
            continue;
        }
        let q0 = p_a.lerp(p_b, u0);
        let q1 = p_a.lerp(p_b, u1);
        if out.is_empty() || out.last().is_some_and(|prev: &Vec2| prev.distance(q0) > 1e-3) {
            out.push(q0);
        }
        out.push(q1);
    }
    out
}

fn push_stroke_chain(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    pts: &[Vec2],
    closed_loop: bool,
    half_w: f32,
    lin: [f32; 4],
) {
    if pts.len() < 2 {
        return;
    }
    let count = if closed_loop { pts.len() } else { pts.len() - 1 };
    for i in 0..count {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let d = b - a;
        let len = d.length();
        if len <= 1e-5 {
            continue;
        }
        let n = Vec2::new(-d.y, d.x) / len * half_w;
        let p0 = model.transform_point3((a - n).extend(0.0));
        let p1 = model.transform_point3((b - n).extend(0.0));
        let p2 = model.transform_point3((b + n).extend(0.0));
        let p3 = model.transform_point3((a + n).extend(0.0));
        let base = push_vertex(vertices, p0, lin);
        push_vertex(vertices, p1, lin);
        push_vertex(vertices, p2, lin);
        push_vertex(vertices, p3, lin);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn push_trimmed_stroke(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    shape: &Shape2D,
    contour: &[Vec2],
    closed: bool,
) {
    if shape.stroke_color[3] <= 0.004 || shape.stroke_width <= 0.01 || contour.len() < 2 {
        return;
    }
    let seg_count = if closed { contour.len() } else { contour.len() - 1 };
    if seg_count == 0 {
        return;
    }
    let mut seg_lens = Vec::with_capacity(seg_count);
    let mut total_len = 0.0f32;
    for i in 0..seg_count {
        let d = contour[i].distance(contour[(i + 1) % contour.len()]);
        seg_lens.push(d);
        total_len += d;
    }
    if total_len <= 1e-4 {
        return;
    }

    let raw_a = shape.trim_start.clamp(0.0, 1.0);
    let raw_b = shape.trim_end.clamp(0.0, 1.0);
    let t_min = raw_a.min(raw_b);
    let t_max = raw_a.max(raw_b);
    if t_max - t_min <= 1e-5 {
        return;
    }

    let half_w = shape.stroke_width * 0.5;
    let lin = srgb_rgba_to_linear(shape.stroke_color);

    if (t_max - t_min) >= 0.9999 && closed {
        push_stroke_chain(vertices, indices, model, contour, true, half_w, lin);
        return;
    }

    let offset = if closed {
        shape.trim_offset.rem_euclid(1.0)
    } else {
        shape.trim_offset
    };
    let s0 = t_min + offset;
    let s1 = t_max + offset;

    if !closed {
        let c0 = s0.clamp(0.0, 1.0);
        let c1 = s1.clamp(0.0, 1.0);
        let chain = slice_contour_range(contour, false, &seg_lens, total_len, c0, c1);
        push_stroke_chain(vertices, indices, model, &chain, false, half_w, lin);
    } else if s1 <= 1.0 {
        let chain = slice_contour_range(contour, true, &seg_lens, total_len, s0, s1);
        push_stroke_chain(vertices, indices, model, &chain, false, half_w, lin);
    } else {
        // Wrap trim range cleanly across closed contour seam.
        let part_a = slice_contour_range(contour, true, &seg_lens, total_len, s0, 1.0);
        let part_b = slice_contour_range(contour, true, &seg_lens, total_len, 0.0, (s1 - 1.0).min(1.0));
        push_stroke_chain(vertices, indices, model, &part_a, false, half_w, lin);
        push_stroke_chain(vertices, indices, model, &part_b, false, half_w, lin);
    }
}

pub(crate) fn push_shape2d_geometry(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    shape: &Shape2D,
) {
    if !shape.visible {
        return;
    }
    let (contour, closed) = build_contour(&shape.kind);
    push_fill(vertices, indices, model, shape, &contour, closed);
    push_trimmed_stroke(vertices, indices, model, shape, &contour, closed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RenderOptions, SceneRenderer};
    use flopr_core::{Camera, CameraMode, EngineWorld, EntityData, ViewMode};

    #[test]
    fn shape2d_tessellates_variants_and_respects_trim_paths() {
        let variants = [
            ShapeKind2D::Rect {
                size: [120.0, 80.0],
                corner_radius: 12.0,
            },
            ShapeKind2D::Circle {
                radius: 50.0,
                segments: 24,
            },
            ShapeKind2D::Ring {
                outer_radius: 60.0,
                inner_radius: 40.0,
                segments: 24,
            },
            ShapeKind2D::Star {
                outer_radius: 70.0,
                inner_radius: 30.0,
                points: 5,
            },
            ShapeKind2D::Polyline {
                points: vec![[-50.0, 0.0], [0.0, 40.0], [50.0, 0.0]],
                closed: false,
            },
        ];

        for kind in variants {
            let shape = Shape2D {
                kind,
                ..Default::default()
            };
            let mut v = Vec::new();
            let mut idx = Vec::new();
            push_shape2d_geometry(&mut v, &mut idx, Mat4::IDENTITY, &shape);
            assert!(!v.is_empty() && !idx.is_empty());
        }

        let no_fill = Shape2D {
            kind: ShapeKind2D::Rect {
                size: [100.0, 100.0],
                corner_radius: 0.0,
            },
            fill_color: [0.0, 0.0, 0.0, 0.0],
            stroke_width: 4.0,
            trim_start: 0.2,
            trim_end: 0.2,
            ..Default::default()
        };
        let mut v_zero = Vec::new();
        let mut i_zero = Vec::new();
        push_shape2d_geometry(&mut v_zero, &mut i_zero, Mat4::IDENTITY, &no_fill);
        assert!(v_zero.is_empty(), "empty trim must emit zero stroke vertices");

        let half_trim = Shape2D {
            trim_start: 0.0,
            trim_end: 0.5,
            ..no_fill
        };
        let mut v_half = Vec::new();
        let mut i_half = Vec::new();
        push_shape2d_geometry(&mut v_half, &mut i_half, Mat4::IDENTITY, &half_trim);
        assert_eq!(v_half.len(), 8, "half perimeter of 4-edge rect = 2 edges = 8 verts");
    }

    #[test]
    fn headless_gpu_renders_shape2d_with_trim_paths() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode2D;

        let mut cam = EntityData::new_empty(0, "Cam");
        cam.camera = Some(Camera {
            active: true,
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            clear_color: [0.02, 0.02, 0.04, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut ring = EntityData::new_empty(0, "TrimRing");
        ring.shape2d = Some(Shape2D {
            kind: ShapeKind2D::Circle {
                radius: 70.0,
                segments: 36,
            },
            fill_color: [0.0, 0.0, 0.0, 0.0],
            stroke_color: [0.95, 0.35, 0.2, 1.0],
            stroke_width: 10.0,
            trim_start: 0.0,
            trim_end: 0.25,
            ..Default::default()
        });
        let ring_id = world.spawn_from_data(ring);

        let opts = RenderOptions::default();
        let cap = renderer.create_video_capture_target(&device, 192, 192);
        let mut img_a = Vec::new();
        renderer
            .render_to_rgba_into(&device, &queue, &world, &cap, opts.clone(), &mut img_a)
            .unwrap();

        let ent = world.id_to_entity[&ring_id];
        world.ecs.get::<&mut Shape2D>(ent).unwrap().trim_end = 1.0;
        let mut img_b = Vec::new();
        renderer
            .render_to_rgba_into(&device, &queue, &world, &cap, opts, &mut img_b)
            .unwrap();

        assert_ne!(img_a, img_b, "trim_end 0.25 vs 1.0 must produce different renders");
    }
}
