use crate::types::Vertex;
use flopr_core::{ParticleEmitter2D, Sprite2D};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy)]
pub(crate) struct Frustum2D {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl Frustum2D {
    pub fn intersects_aabb(&self, min: [f32; 2], max: [f32; 2]) -> bool {
        max[0] >= self.min[0]
            && min[0] <= self.max[0]
            && max[1] >= self.min[1]
            && min[1] <= self.max[1]
    }
}

pub(crate) fn push_quad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    p: [Vec3; 4],
    normal: Vec3,
    color: [f32; 4],
    lit: f32,
) {
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    push_quad_uv(vertices, indices, p, uvs, normal, color, lit);
}

pub(crate) fn push_quad_uv(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    p: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    normal: Vec3,
    color: [f32; 4],
    lit: f32,
) {
    push_quad_uv_params(vertices, indices, p, uvs, normal, color, lit, [0.0; 4]);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_quad_uv_params(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    p: [Vec3; 4],
    uvs: [[f32; 2]; 4],
    normal: Vec3,
    color: [f32; 4],
    lit: f32,
    shader_params: [f32; 4],
) {
    let base = vertices.len() as u32;
    let n = normal.to_array();
    let lin_color = crate::types::srgb_rgba_to_linear(color);
    for i in 0..4 {
        vertices.push(Vertex {
            position: p[i].to_array(),
            normal: n,
            color: lin_color,
            lit,
            uv: uvs[i],
            shader_params,
        });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Emits a quad for `sp` offset by `sp.pivot`; bounds must match `flopr_core::physics::pick_entity_2d`.
pub(crate) fn push_sprite_quad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    sp: &Sprite2D,
    frustum: Option<Frustum2D>,
    tex_size: Option<[u32; 2]>,
) {
    let x0 = -sp.size[0] * sp.pivot[0];
    let x1 = sp.size[0] * (1.0 - sp.pivot[0]);
    let y0 = -sp.size[1] * sp.pivot[1];
    let y1 = sp.size[1] * (1.0 - sp.pivot[1]);

    let corners = [
        model.transform_point3(Vec3::new(x0, y0, 0.0)),
        model.transform_point3(Vec3::new(x1, y0, 0.0)),
        model.transform_point3(Vec3::new(x1, y1, 0.0)),
        model.transform_point3(Vec3::new(x0, y1, 0.0)),
    ];
    if let Some(fr) = frustum {
        let min_x = corners.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
        let max_x = corners
            .iter()
            .map(|c| c.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = corners.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);
        let max_y = corners
            .iter()
            .map(|c| c.y)
            .fold(f32::NEG_INFINITY, f32::max);
        if !fr.intersects_aabb([min_x, min_y], [max_x, max_y]) {
            return;
        }
    }

    let cols = sp.sheet_grid[0].max(1);
    let rows = sp.sheet_grid[1].max(1);
    let (mut u0, mut u1, mut v0, mut v1) = if cols == 1 && rows == 1 {
        let u_start = sp.uv_offset[0];
        let v_start = sp.uv_offset[1];
        (
            u_start,
            u_start + sp.uv_scale[0],
            v_start,
            v_start + sp.uv_scale[1],
        )
    } else {
        let col = sp.frame % cols;
        let row = (sp.frame / cols) % rows;
        let du = 1.0 / cols as f32;
        let dv = 1.0 / rows as f32;
        let u0 = col as f32 * du;
        let v0 = row as f32 * dv;
        (u0, u0 + du, v0, v0 + dv)
    };
    if sp.flip_x {
        std::mem::swap(&mut u0, &mut u1);
    }
    if sp.flip_y {
        std::mem::swap(&mut v0, &mut v1);
    }

    if let Some(slice) = sp.nine_slice {
        push_nine_slice_quads(
            vertices,
            indices,
            model,
            sp.size,
            sp.pivot,
            slice,
            [u0, u1, v0, v1],
            tex_size,
            sp.color,
            sp.shader_params,
        );
        return;
    }

    let uvs = [[u0, v1], [u1, v1], [u1, v0], [u0, v0]];
    push_quad_uv_params(
        vertices,
        indices,
        corners,
        uvs,
        Vec3::Z,
        sp.color,
        0.0,
        sp.shader_params,
    );
}

// INVARIANT: `slice` is specified in source texels of the sprite/frame region; UV splits must
// divide by the source region pixel dimensions rather than the stretched target panel size.
pub(crate) fn compute_nine_slice_splits(
    slice: [f32; 4],
    target_size: [f32; 2],
    ui_scale: f32,
    uv_bounds: [f32; 4],
    tex_size: Option<[u32; 2]>,
) -> ([f32; 4], [f32; 4]) {
    let cw = target_size[0].abs().max(0.01);
    let ch = target_size[1].abs().max(0.01);
    let mut slice = slice;
    if uv_bounds[0] > uv_bounds[1] {
        slice.swap(0, 2);
    }
    if uv_bounds[2] > uv_bounds[3] {
        slice.swap(1, 3);
    }
    let l_raw = slice[0].max(0.0);
    let t_raw = slice[1].max(0.0);
    let r_raw = slice[2].max(0.0);
    let b_raw = slice[3].max(0.0);

    let sum_x_target = (l_raw + r_raw) * ui_scale;
    let sum_y_target = (t_raw + b_raw) * ui_scale;
    let target_fit_x = if sum_x_target > cw && sum_x_target > 0.0 {
        cw / sum_x_target
    } else {
        1.0
    };
    let target_fit_y = if sum_y_target > ch && sum_y_target > 0.0 {
        ch / sum_y_target
    } else {
        1.0
    };

    let sl = l_raw * ui_scale * target_fit_x;
    let st = t_raw * ui_scale * target_fit_y;
    let sr = r_raw * ui_scale * target_fit_x;
    let sb = b_raw * ui_scale * target_fit_y;

    let du_abs = (uv_bounds[1] - uv_bounds[0]).abs().max(1e-5);
    let dv_abs = (uv_bounds[3] - uv_bounds[2]).abs().max(1e-5);
    let (region_w, region_h) = match tex_size {
        Some([tw, th]) => (
            (tw.max(1) as f32 * du_abs).max(1.0),
            (th.max(1) as f32 * dv_abs).max(1.0),
        ),
        None => (cw, ch),
    };

    // A small target compresses corners, not their source texels. If the
    // borders exceed the frame, shrink them proportionally, not to 50% each.
    let src_w = region_w.max(l_raw + r_raw);
    let src_h = region_h.max(t_raw + b_raw);
    let u_l = l_raw / src_w;
    let u_r = (r_raw / src_w).min(1.0 - u_l);
    let v_t = t_raw / src_h;
    let v_b = (b_raw / src_h).min(1.0 - v_t);

    ([sl, st, sr, sb], [u_l, v_t, u_r, v_b])
}

#[allow(clippy::too_many_arguments)]
fn push_nine_slice_quads(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    size: [f32; 2],
    pivot: [f32; 2],
    slice: [f32; 4],
    uv_bounds: [f32; 4],
    tex_size: Option<[u32; 2]>,
    color: [f32; 4],
    shader_params: [f32; 4],
) {
    let ([sl, st, sr, sb], [u_l, v_t, u_r, v_b]) =
        compute_nine_slice_splits(slice, size, 1.0, uv_bounds, tex_size);

    let x0 = -size[0] * pivot[0];
    let x1 = size[0] * (1.0 - pivot[0]);
    let y0 = -size[1] * pivot[1];
    let y1 = size[1] * (1.0 - pivot[1]);
    if size[0] == 0.0 || size[1] == 0.0 {
        return;
    }
    let [sx, sy] = size.map(f32::signum);
    let xs = [x0, x0 + sx * sl, x1 - sx * sr, x1];
    let ys = [y0, y0 + sy * sb, y1 - sy * st, y1];

    let [u0, u1, v0, v1] = uv_bounds;
    let du = u1 - u0;
    let dv = v1 - v0;

    let us = [u0, u0 + du * u_l, u1 - du * u_r, u1];
    let vs = [v1, v1 - dv * v_b, v0 + dv * v_t, v0];

    for row in 0..3 {
        if (ys[row + 1] - ys[row]).abs() < 1e-4 {
            continue;
        }
        for col in 0..3 {
            if (xs[col + 1] - xs[col]).abs() < 1e-4 {
                continue;
            }
            let corners = [
                model.transform_point3(Vec3::new(xs[col], ys[row], 0.0)),
                model.transform_point3(Vec3::new(xs[col + 1], ys[row], 0.0)),
                model.transform_point3(Vec3::new(xs[col + 1], ys[row + 1], 0.0)),
                model.transform_point3(Vec3::new(xs[col], ys[row + 1], 0.0)),
            ];
            let uvs = [
                [us[col], vs[row]],
                [us[col + 1], vs[row]],
                [us[col + 1], vs[row + 1]],
                [us[col], vs[row + 1]],
            ];
            push_quad_uv_params(
                vertices,
                indices,
                corners,
                uvs,
                Vec3::Z,
                color,
                0.0,
                shader_params,
            );
        }
    }
}

pub(crate) fn push_particle_quads(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    origin: [f32; 2],
    z: f32,
    emitter: &ParticleEmitter2D,
    frustum: Option<Frustum2D>,
) {
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for p in &emitter.particles {
        let t = (p.age / p.lifetime.max(0.001)).clamp(0.0, 1.0);
        let size = p.size_start + (p.size_end - p.size_start) * t;
        let half = (size * 0.5).max(0.25);
        let color = [
            p.color_start[0] + (p.color_end[0] - p.color_start[0]) * t,
            p.color_start[1] + (p.color_end[1] - p.color_start[1]) * t,
            p.color_start[2] + (p.color_end[2] - p.color_start[2]) * t,
            p.color_start[3] + (p.color_end[3] - p.color_start[3]) * t,
        ];
        if color[3] <= 0.004 {
            continue;
        }
        let cx = if emitter.local_space {
            origin[0] + p.pos[0]
        } else {
            p.pos[0]
        };
        let cy = if emitter.local_space {
            origin[1] + p.pos[1]
        } else {
            p.pos[1]
        };
        if let Some(fr) = frustum {
            let bound = half * 1.5;
            if !fr.intersects_aabb([cx - bound, cy - bound], [cx + bound, cy + bound]) {
                continue;
            }
        }
        let rad = p.rotation.to_radians();
        let (s, c) = rad.sin_cos();
        let rot_pt =
            |lx: f32, ly: f32| -> Vec3 { Vec3::new(cx + lx * c - ly * s, cy + lx * s + ly * c, z) };
        let corners = [
            rot_pt(-half, -half),
            rot_pt(half, -half),
            rot_pt(half, half),
            rot_pt(-half, half),
        ];
        push_quad_uv(vertices, indices, corners, uvs, Vec3::Z, color, 0.0);
    }
}

pub(crate) fn push_rect_outline_2d(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 2],
    half_extents: [f32; 2],
    thickness: f32,
    z: f32,
    color: [f32; 4],
) {
    let cx = center[0];
    let cy = center[1];
    let hw = half_extents[0];
    let hh = half_extents[1];
    let t = thickness * 0.5;
    let bars = [
        ([cx - hw - t, cy + hh - t], [cx + hw + t, cy + hh + t]),
        ([cx - hw - t, cy - hh - t], [cx + hw + t, cy - hh + t]),
        ([cx - hw - t, cy - hh], [cx - hw + t, cy + hh]),
        ([cx + hw - t, cy - hh], [cx + hw + t, cy + hh]),
    ];
    for (min, max) in bars {
        let p = [
            Vec3::new(min[0], min[1], z),
            Vec3::new(max[0], min[1], z),
            Vec3::new(max[0], max[1], z),
            Vec3::new(min[0], max[1], z),
        ];
        push_quad(vertices, indices, p, Vec3::Z, color, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_oriented_rect_outline_2d(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 2],
    half_extents: [f32; 2],
    cos: f32,
    sin: f32,
    thickness: f32,
    z: f32,
    color: [f32; 4],
) {
    let hw = half_extents[0];
    let hh = half_extents[1];
    let t = thickness * 0.5;
    let bars = [
        ([-hw - t, hh - t], [hw + t, hh + t]),
        ([-hw - t, -hh - t], [hw + t, -hh + t]),
        ([-hw - t, -hh], [-hw + t, hh]),
        ([hw - t, -hh], [hw + t, hh]),
    ];
    let xf = |lx: f32, ly: f32| -> Vec3 {
        Vec3::new(
            center[0] + lx * cos - ly * sin,
            center[1] + lx * sin + ly * cos,
            z,
        )
    };
    for (min, max) in bars {
        let p = [
            xf(min[0], min[1]),
            xf(max[0], min[1]),
            xf(max[0], max[1]),
            xf(min[0], max[1]),
        ];
        push_quad(vertices, indices, p, Vec3::Z, color, 0.0);
    }
}

pub(crate) fn push_circle_outline_2d(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: [f32; 2],
    radius: f32,
    thickness: f32,
    z: f32,
    color: [f32; 4],
) {
    let segs = 24;
    let ht = thickness * 0.5;
    let r_in = (radius - ht).max(0.1);
    let r_out = radius + ht;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p = [
            Vec3::new(center[0] + c0 * r_in, center[1] + s0 * r_in, z),
            Vec3::new(center[0] + c0 * r_out, center[1] + s0 * r_out, z),
            Vec3::new(center[0] + c1 * r_out, center[1] + s1 * r_out, z),
            Vec3::new(center[0] + c1 * r_in, center[1] + s1 * r_in, z),
        ];
        push_quad(vertices, indices, p, Vec3::Z, color, 0.0);
    }
}

pub(crate) fn push_selection_rect_2d(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    model: Mat4,
    size: [f32; 2],
    pivot: [f32; 2],
    color: [f32; 4],
) {
    let x0 = -size[0] * pivot[0] - 3.0;
    let x1 = size[0] * (1.0 - pivot[0]) + 3.0;
    let y0 = -size[1] * pivot[1] - 3.0;
    let y1 = size[1] * (1.0 - pivot[1]) + 3.0;
    let t = 2.5;
    let bars = [
        ([x0, y1 - t], [x1, y1 + t]),
        ([x0, y0 - t], [x1, y0 + t]),
        ([x0 - t, y0], [x0 + t, y1]),
        ([x1 - t, y0], [x1 + t, y1]),
    ];
    for (min, max) in bars {
        let p = [
            model.transform_point3(Vec3::new(min[0], min[1], 0.2)),
            model.transform_point3(Vec3::new(max[0], min[1], 0.2)),
            model.transform_point3(Vec3::new(max[0], max[1], 0.2)),
            model.transform_point3(Vec3::new(min[0], max[1], 0.2)),
        ];
        push_quad(vertices, indices, p, Vec3::Z, color, 0.0);
    }
}

pub(crate) fn push_grid_2d(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let extent: f32 = 640.0;
    let step: f32 = 64.0;
    let thickness: f32 = 1.0;
    let mut c: f32 = -extent;
    while c <= extent {
        let col = if c.abs() < 0.1 {
            [0.32, 0.36, 0.45, 0.8]
        } else {
            [0.17, 0.19, 0.24, 0.65]
        };
        push_quad(
            vertices,
            indices,
            [
                Vec3::new(c - thickness, -extent, -10.0),
                Vec3::new(c + thickness, -extent, -10.0),
                Vec3::new(c + thickness, extent, -10.0),
                Vec3::new(c - thickness, extent, -10.0),
            ],
            Vec3::Z,
            col,
            0.0,
        );
        push_quad(
            vertices,
            indices,
            [
                Vec3::new(-extent, c - thickness, -10.0),
                Vec3::new(extent, c - thickness, -10.0),
                Vec3::new(extent, c + thickness, -10.0),
                Vec3::new(-extent, c + thickness, -10.0),
            ],
            Vec3::Z,
            col,
            0.0,
        );
        c += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_and_rotated_sprites_keep_pivot_and_wrap_huge_sheets() {
        let sp = Sprite2D {
            size: [10.0, 20.0],
            pivot: [0.0, 0.0],
            sheet_grid: [65536, 65536],
            frame: 65537,
            ..Default::default()
        };
        let model = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let mut v = Vec::new();
        let mut i = Vec::new();
        let outside = Frustum2D {
            min: [1.0, 0.0],
            max: [2.0, 2.0],
        };
        push_sprite_quad(&mut v, &mut i, model, &sp, Some(outside), None);
        assert!(v.is_empty() && i.is_empty());
        let inside = Frustum2D {
            min: [-20.0, 1.0],
            max: [-19.0, 2.0],
        };
        push_sprite_quad(&mut v, &mut i, model, &sp, Some(inside), None);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].uv, [1.0 / 65536.0, 2.0 / 65536.0]);
        assert!((v[2].position[0] + 20.0).abs() < 1e-4);
        assert!((v[2].position[1] - 10.0).abs() < 1e-4);
    }

    #[test]
    fn shrinking_a_panel_never_crops_its_source_border() {
        let (target, uv) = compute_nine_slice_splits(
            [12.0, 3.0, 4.0, 1.0],
            [8.0, 8.0],
            2.0,
            [0.0, 0.5, 0.0, 1.0],
            Some([32, 8]),
        );
        assert_eq!(target, [6.0, 6.0, 2.0, 2.0]);
        assert_eq!(uv, [0.75, 0.375, 0.25, 0.125]);
        let (_, overflow) = compute_nine_slice_splits(
            [24.0, 4.0, 8.0, 12.0],
            [100.0; 2],
            1.0,
            [0.0, 1.0, 0.0, 1.0],
            Some([16, 8]),
        );
        assert_eq!(overflow, [0.75, 0.25, 0.25, 0.75]);
    }

    #[test]
    fn flipped_nine_slice_mirrors_asymmetric_borders_and_signed_size() {
        let sp = Sprite2D {
            size: [-40.0, 24.0],
            pivot: [0.0; 2],
            flip_x: true,
            flip_y: true,
            nine_slice: Some([6.0, 5.0, 2.0, 3.0]),
            ..Default::default()
        };
        let mut v = Vec::new();
        let mut i = Vec::new();
        push_sprite_quad(&mut v, &mut i, Mat4::IDENTITY, &sp, None, Some([16; 2]));
        assert_eq!(i.len(), 9 * 6);
        assert_eq!(v[0].uv, [1.0, 0.0]);
        assert_eq!(v[2].position, [-2.0, 5.0, 0.0]);
        assert_eq!(v[2].uv, [0.875, 0.3125]);
        assert!(v.iter().all(|v| (-40.0..=0.0).contains(&v.position[0])));
    }
}
