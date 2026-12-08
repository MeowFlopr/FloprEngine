//! Isotropic sparse narrow-band Surface Nets SDF mesh extraction with QEF sharp features.

use crate::sdf3d::{Sdf3DNode, estimate_bounds, eval_sdf, non_lipschitz_margin, sdf_normal};
use crate::subd::apply_crease_normals;
use glam::Vec3;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct RawMesh3D {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceNetsOptions {
    pub resolution: u32,
    pub newton_steps: u32,
    pub sharp_features: bool,
    pub crease_angle_deg: Option<f32>,
}

impl Default for SurfaceNetsOptions {
    fn default() -> Self {
        Self {
            resolution: 32,
            newton_steps: 3,
            sharp_features: true,
            crease_angle_deg: None,
        }
    }
}

const CUBE_EDGES: [(usize, usize, u8); 12] = [
    (0, 1, 0),
    (2, 3, 0),
    (4, 5, 0),
    (6, 7, 0),
    (0, 2, 1),
    (1, 3, 1),
    (4, 6, 1),
    (5, 7, 1),
    (0, 4, 2),
    (1, 5, 2),
    (2, 6, 2),
    (3, 7, 2),
];

const CORNER_OFFSETS: [(usize, usize, usize); 8] = [
    (0, 0, 0),
    (1, 0, 0),
    (0, 1, 0),
    (1, 1, 0),
    (0, 0, 1),
    (1, 0, 1),
    (0, 1, 1),
    (1, 1, 1),
];

const BLOCK_SIZE: usize = 4;
const MAX_GRID_CORNERS: usize = 1_500_000;

fn pack_edge_key(x: usize, y: usize, z: usize, axis: u8) -> u64 {
    (x as u64) | ((y as u64) << 16) | ((z as u64) << 32) | ((axis as u64) << 48)
}

fn refine_edge_crossing(
    node: &Sdf3DNode,
    pa: Vec3,
    pb: Vec3,
    va: f32,
    vb: f32,
    sharp_features: bool,
) -> (Vec3, Vec3) {
    let mut p0 = pa;
    let mut p1 = pb;
    let mut v0 = va;
    let mut v1 = vb;
    for _ in 0..2 {
        let denom = v0 - v1;
        let t = if denom.abs() > 1e-7 {
            (v0 / denom).clamp(0.05, 0.95)
        } else {
            0.5
        };
        let pm = p0.lerp(p1, t);
        let vm = eval_sdf(node, pm);
        if (vm < 0.0) == (v0 < 0.0) {
            p0 = pm;
            v0 = vm;
        } else {
            p1 = pm;
            v1 = vm;
        }
    }
    let denom = v0 - v1;
    let t = if denom.abs() > 1e-7 {
        (v0 / denom).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let p_cross = p0.lerp(p1, t);
    let n_cross = if sharp_features {
        sdf_normal(node, p_cross)
    } else {
        Vec3::Y
    };
    (p_cross, n_cross)
}

fn solve_sym3_reg(ata: [f64; 6], atb: [f64; 3], reg: f64) -> Vec3 {
    let a00 = ata[0] + reg;
    let a01 = ata[1];
    let a02 = ata[2];
    let a11 = ata[3] + reg;
    let a12 = ata[4];
    let a22 = ata[5] + reg;
    let det = a00 * (a11 * a22 - a12 * a12)
        - a01 * (a01 * a22 - a12 * a02)
        + a02 * (a01 * a12 - a11 * a02);
    if det.abs() < 1e-12 {
        return Vec3::ZERO;
    }
    let inv = 1.0 / det;
    let x = (atb[0] * (a11 * a22 - a12 * a12)
        - a01 * (atb[1] * a22 - a12 * atb[2])
        + a02 * (atb[1] * a12 - a11 * atb[2]))
        * inv;
    let y = (a00 * (atb[1] * a22 - a12 * atb[2])
        - atb[0] * (a01 * a22 - a12 * a02)
        + a02 * (a01 * atb[2] - atb[1] * a02))
        * inv;
    let z = (a00 * (a11 * atb[2] - atb[1] * a12)
        - a01 * (a01 * atb[2] - atb[1] * a02)
        + atb[0] * (a01 * a12 - a11 * a02))
        * inv;
    let v = Vec3::new(x as f32, y as f32, z as f32);
    if v.is_finite() { v } else { Vec3::ZERO }
}

fn emit_quad(
    c0: u32,
    c1: u32,
    c2: u32,
    c3: u32,
    flip: bool,
    positions: &[[f32; 3]],
    indices: &mut Vec<u32>,
) {
    let p0 = Vec3::from_array(positions[c0 as usize]);
    let p1 = Vec3::from_array(positions[c1 as usize]);
    let p2 = Vec3::from_array(positions[c2 as usize]);
    let p3 = Vec3::from_array(positions[c3 as usize]);
    let split_ac = p0.distance_squared(p2) <= p1.distance_squared(p3);
    if split_ac {
        if flip {
            indices.extend_from_slice(&[c0, c2, c1, c0, c3, c2]);
        } else {
            indices.extend_from_slice(&[c0, c1, c2, c0, c2, c3]);
        }
    } else if flip {
        indices.extend_from_slice(&[c0, c3, c1, c1, c3, c2]);
    } else {
        indices.extend_from_slice(&[c0, c1, c3, c1, c2, c3]);
    }
}

pub fn signed_volume(mesh: &RawMesh3D) -> f32 {
    if mesh.positions.is_empty() || mesh.indices.len() < 3 {
        return 0.0;
    }
    let mut center = Vec3::ZERO;
    for &p in &mesh.positions {
        center += Vec3::from_array(p);
    }
    center /= mesh.positions.len() as f32;
    let mut vol6 = 0.0_f64;
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= mesh.positions.len() || b >= mesh.positions.len() || c >= mesh.positions.len() {
            continue;
        }
        let p0 = (Vec3::from_array(mesh.positions[a]) - center).as_dvec3();
        let p1 = (Vec3::from_array(mesh.positions[b]) - center).as_dvec3();
        let p2 = (Vec3::from_array(mesh.positions[c]) - center).as_dvec3();
        vol6 += p0.dot(p1.cross(p2));
    }
    (vol6 / 6.0) as f32
}

pub fn extract_surface_nets(node: &Sdf3DNode, resolution: u32) -> RawMesh3D {
    extract_surface_nets_ex(
        node,
        SurfaceNetsOptions {
            resolution,
            ..Default::default()
        },
    )
}

pub fn extract_surface_nets_ex(node: &Sdf3DNode, options: SurfaceNetsOptions) -> RawMesh3D {
    let res = options.resolution.clamp(8, 192) as usize;
    let (raw_min, raw_max) = estimate_bounds(node);
    let size = (raw_max - raw_min).max(Vec3::splat(0.05));
    let max_dim = size.x.max(size.y).max(size.z);
    let inner_cells = (res as f32 - 4.0).max(4.0);
    let mut cell_est = max_dim / inner_cells;

    let compute_grid = |ce: f32| {
        let pad = Vec3::splat(ce * 2.5) + size * 0.04;
        let orig = raw_min - pad;
        let full = size + pad * 2.0;
        let nx = (full.x / ce).ceil().clamp(6.0, 192.0) as usize;
        let ny = (full.y / ce).ceil().clamp(6.0, 192.0) as usize;
        let nz = (full.z / ce).ceil().clamp(6.0, 192.0) as usize;
        (orig, full, nx, ny, nz)
    };

    let (mut origin, mut full_size, mut nx, mut ny, mut nz) = compute_grid(cell_est);
    while (nx + 1) * (ny + 1) * (nz + 1) > MAX_GRID_CORNERS {
        cell_est *= 1.12;
        (origin, full_size, nx, ny, nz) = compute_grid(cell_est);
    }

    let step = Vec3::new(
        full_size.x / nx as f32,
        full_size.y / ny as f32,
        full_size.z / nz as f32,
    );
    let stride_x = 1usize;
    let stride_y = nx + 1;
    let stride_z = (nx + 1) * (ny + 1);
    let total_corners = (nx + 1) * (ny + 1) * (nz + 1);

    let mut values = vec![f32::NAN; total_corners];
    let sample_at = |x: usize, y: usize, z: usize, vals: &mut [f32]| -> f32 {
        let idx = x * stride_x + y * stride_y + z * stride_z;
        let cur = vals[idx];
        if !cur.is_nan() {
            return cur;
        }
        let p = origin + Vec3::new(x as f32 * step.x, y as f32 * step.y, z as f32 * step.z);
        let v = eval_sdf(node, p);
        vals[idx] = v;
        v
    };

    let mut active_cells: Vec<(usize, usize, usize)> = Vec::new();
    if total_corners <= 24_000 {
        for z in 0..=nz {
            for y in 0..=ny {
                for x in 0..=nx {
                    sample_at(x, y, z, &mut values);
                }
            }
        }
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    active_cells.push((x, y, z));
                }
            }
        }
    } else {
        // WHY: coarse-to-fine narrow-band pruning keeps high-res SDF fast while staying conservative for warps/scales.
        let bnx = nx.div_ceil(BLOCK_SIZE);
        let bny = ny.div_ceil(BLOCK_SIZE);
        let bnz = nz.div_ceil(BLOCK_SIZE);
        let extra_margin = non_lipschitz_margin(node);
        let block_ext = step * BLOCK_SIZE as f32;
        let band_limit = block_ext.length() * 0.65 + extra_margin * 0.65 + step.length() * 1.5;

        for bz in 0..bnz {
            let z0 = bz * BLOCK_SIZE;
            let z1 = (z0 + BLOCK_SIZE).min(nz);
            for by in 0..bny {
                let y0 = by * BLOCK_SIZE;
                let y1 = (y0 + BLOCK_SIZE).min(ny);
                for bx in 0..bnx {
                    let x0 = bx * BLOCK_SIZE;
                    let x1 = (x0 + BLOCK_SIZE).min(nx);
                    let corners = [
                        sample_at(x0, y0, z0, &mut values),
                        sample_at(x1, y0, z0, &mut values),
                        sample_at(x0, y1, z0, &mut values),
                        sample_at(x1, y1, z0, &mut values),
                        sample_at(x0, y0, z1, &mut values),
                        sample_at(x1, y0, z1, &mut values),
                        sample_at(x0, y1, z1, &mut values),
                        sample_at(x1, y1, z1, &mut values),
                    ];
                    let has_neg = corners.iter().any(|&v| v < 0.0);
                    let has_pos = corners.iter().any(|&v| v >= 0.0);
                    let min_abs = corners.iter().map(|v| v.abs()).fold(f32::INFINITY, f32::min);
                    let mut active = (has_neg && has_pos) || min_abs <= band_limit;
                    if !active {
                        let center = origin
                            + Vec3::new(
                                0.5 * (x0 + x1) as f32 * step.x,
                                0.5 * (y0 + y1) as f32 * step.y,
                                0.5 * (z0 + z1) as f32 * step.z,
                            );
                        let vc = eval_sdf(node, center);
                        active = (vc < 0.0) != has_neg || vc.abs() <= band_limit;
                    }
                    if active {
                        for z in z0..z1 {
                            for y in y0..y1 {
                                for x in x0..x1 {
                                    active_cells.push((x, y, z));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut edge_cache: HashMap<u64, (Vec3, Vec3)> = HashMap::new();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut cell_to_vert: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let newton_iters = options.newton_steps.clamp(0, 6);
    let max_corr = step.min_element() * 0.4;

    for &(x, y, z) in &active_cells {
        let mut corner_vals = [0.0_f32; 8];
        let mut mask = 0u8;
        for (ci, &(ox, oy, oz)) in CORNER_OFFSETS.iter().enumerate() {
            let v = sample_at(x + ox, y + oy, z + oz, &mut values);
            corner_vals[ci] = v;
            if v < 0.0 {
                mask |= 1 << ci;
            }
        }
        if mask == 0 || mask == 255 {
            continue;
        }

        let mut crossing_pts = [Vec3::ZERO; 12];
        let mut crossing_nrms = [Vec3::Y; 12];
        let mut sum_pos = Vec3::ZERO;
        let mut crossings = 0usize;

        for &(a, b, axis) in &CUBE_EDGES {
            let va = corner_vals[a];
            let vb = corner_vals[b];
            if (va < 0.0) == (vb < 0.0) {
                continue;
            }
            let ca = CORNER_OFFSETS[a];
            let key = pack_edge_key(x + ca.0, y + ca.1, z + ca.2, axis);
            let (p_cross, n_cross) = *edge_cache.entry(key).or_insert_with(|| {
                let cb = CORNER_OFFSETS[b];
                let pa = origin
                    + Vec3::new(
                        (x + ca.0) as f32 * step.x,
                        (y + ca.1) as f32 * step.y,
                        (z + ca.2) as f32 * step.z,
                    );
                let pb = origin
                    + Vec3::new(
                        (x + cb.0) as f32 * step.x,
                        (y + cb.1) as f32 * step.y,
                        (z + cb.2) as f32 * step.z,
                    );
                refine_edge_crossing(node, pa, pb, va, vb, options.sharp_features)
            });
            crossing_pts[crossings] = p_cross;
            crossing_nrms[crossings] = n_cross;
            sum_pos += p_cross;
            crossings += 1;
        }
        if crossings == 0 {
            continue;
        }

        let cell_min = origin + Vec3::new(x as f32 * step.x, y as f32 * step.y, z as f32 * step.z);
        let cell_max = cell_min + step;
        let margin = step * 0.12;
        let clamp_min = cell_min - margin;
        let clamp_max = cell_max + margin;

        let mass_point = sum_pos / crossings as f32;
        let mut v_pos = mass_point;

        if options.sharp_features && crossings >= 2 {
            let mut ata = [0.0_f64; 6];
            let mut atb = [0.0_f64; 3];
            for k in 0..crossings {
                let nk = crossing_nrms[k].as_dvec3();
                let rel = (crossing_pts[k] - mass_point).as_dvec3();
                let dk = nk.dot(rel);
                ata[0] += nk.x * nk.x;
                ata[1] += nk.x * nk.y;
                ata[2] += nk.x * nk.z;
                ata[3] += nk.y * nk.y;
                ata[4] += nk.y * nk.z;
                ata[5] += nk.z * nk.z;
                atb[0] += nk.x * dk;
                atb[1] += nk.y * dk;
                atb[2] += nk.z * dk;
            }
            let reg = 0.03 * crossings as f64;
            let offset = solve_sym3_reg(ata, atb, reg);
            v_pos = (mass_point + offset).clamp(clamp_min, clamp_max);
        }

        for _ in 0..newton_iters {
            let d_err = eval_sdf(node, v_pos);
            if d_err.abs() < 1e-5 {
                break;
            }
            let grad = sdf_normal(node, v_pos);
            v_pos -= grad * d_err.clamp(-max_corr, max_corr);
            v_pos = v_pos.clamp(clamp_min, clamp_max);
        }

        let n = sdf_normal(node, v_pos);
        let vid = positions.len() as u32;
        positions.push(v_pos.to_array());
        normals.push(n.to_array());
        cell_to_vert.insert((x, y, z), vid);
    }

    let mut indices = Vec::new();
    for &(x, y, z) in &active_cells {
        if !cell_to_vert.contains_key(&(x, y, z)) {
            continue;
        }
        let v0 = values[x * stride_x + y * stride_y + z * stride_z];
        if v0.is_nan() {
            continue;
        }
        if y > 0 && z > 0 && x < nx {
            let v1 = values[(x + 1) * stride_x + y * stride_y + z * stride_z];
            if !v1.is_nan()
                && (v0 < 0.0) != (v1 < 0.0)
                && let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_to_vert.get(&(x, y - 1, z - 1)),
                    cell_to_vert.get(&(x, y, z - 1)),
                    cell_to_vert.get(&(x, y, z)),
                    cell_to_vert.get(&(x, y - 1, z)),
                )
            {
                emit_quad(a, b, c, d, v0 >= 0.0, &positions, &mut indices);
            }
        }
        if x > 0 && z > 0 && y < ny {
            let v1 = values[x * stride_x + (y + 1) * stride_y + z * stride_z];
            if !v1.is_nan()
                && (v0 < 0.0) != (v1 < 0.0)
                && let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_to_vert.get(&(x - 1, y, z - 1)),
                    cell_to_vert.get(&(x - 1, y, z)),
                    cell_to_vert.get(&(x, y, z)),
                    cell_to_vert.get(&(x, y, z - 1)),
                )
            {
                emit_quad(a, b, c, d, v0 >= 0.0, &positions, &mut indices);
            }
        }
        if x > 0 && y > 0 && z < nz {
            let v1 = values[x * stride_x + y * stride_y + (z + 1) * stride_z];
            if !v1.is_nan()
                && (v0 < 0.0) != (v1 < 0.0)
                && let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_to_vert.get(&(x - 1, y - 1, z)),
                    cell_to_vert.get(&(x, y - 1, z)),
                    cell_to_vert.get(&(x, y, z)),
                    cell_to_vert.get(&(x - 1, y, z)),
                )
            {
                emit_quad(a, b, c, d, v0 >= 0.0, &positions, &mut indices);
            }
        }
    }

    let mut mesh = RawMesh3D {
        positions,
        normals,
        indices,
    };
    if let Some(angle) = options.crease_angle_deg {
        apply_crease_normals(&mut mesh, angle);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_outward_winding(mesh: &RawMesh3D, center: Vec3) {
        assert!(!mesh.positions.is_empty());
        assert!(mesh.indices.len() >= 12);
        let vol = signed_volume(mesh);
        assert!(vol > 0.0, "expected positive signed volume, got {vol}");
        let mut outward_count = 0usize;
        let tri_count = mesh.indices.len() / 3;
        for tri in mesh.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(mesh.positions[tri[0] as usize]);
            let p1 = Vec3::from_array(mesh.positions[tri[1] as usize]);
            let p2 = Vec3::from_array(mesh.positions[tri[2] as usize]);
            let fnrm = (p1 - p0).cross(p2 - p0);
            let centroid = (p0 + p1 + p2) / 3.0;
            if fnrm.dot(centroid - center) > 0.0 {
                outward_count += 1;
            }
        }
        assert_eq!(outward_count, tri_count);
    }

    #[test]
    fn surface_nets_primitives_have_positive_signed_volume_and_outward_winding() {
        let sphere = extract_surface_nets(
            &Sdf3DNode::Sphere {
                center: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
            24,
        );
        assert_outward_winding(&sphere, Vec3::ZERO);

        let box_mesh = extract_surface_nets(
            &Sdf3DNode::Box {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.4, 0.6, 0.3],
                rotate_deg: [0.0, 0.0, 0.0],
            },
            24,
        );
        assert!(signed_volume(&box_mesh) > 0.45);
        assert_outward_winding(&box_mesh, Vec3::ZERO);

        let cyl = extract_surface_nets(
            &Sdf3DNode::Cylinder {
                center: [0.0, 0.0, 0.0],
                radius: 0.35,
                half_height: 0.5,
                rotate_deg: [0.0, 0.0, 0.0],
            },
            24,
        );
        assert!(signed_volume(&cyl) > 0.25);
        assert_outward_winding(&cyl, Vec3::ZERO);

        let cone = extract_surface_nets(
            &Sdf3DNode::Cone {
                base: [0.0, 0.0, 0.0],
                radius: 0.45,
                height: 0.9,
                rotate_deg: [0.0, 0.0, 0.0],
            },
            24,
        );
        assert!(signed_volume(&cone) > 0.12);
        assert_outward_winding(&cone, Vec3::new(0.0, 0.25, 0.0));

        let torus = extract_surface_nets(
            &Sdf3DNode::Torus {
                center: [0.0, 0.0, 0.0],
                major_radius: 0.5,
                minor_radius: 0.18,
                rotate_deg: [0.0, 0.0, 0.0],
            },
            28,
        );
        assert!(signed_volume(&torus) > 0.2);
    }

    #[test]
    fn surface_nets_supports_high_res_narrow_band_and_sharp_qef() {
        let box_sharp = extract_surface_nets_ex(
            &Sdf3DNode::Box {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.5, 0.5, 0.5],
                rotate_deg: [0.0, 0.0, 0.0],
            },
            SurfaceNetsOptions {
                resolution: 20,
                newton_steps: 3,
                sharp_features: true,
                crease_angle_deg: Some(45.0),
            },
        );
        let max_corner = box_sharp
            .positions
            .iter()
            .map(|p| p[0].abs() + p[1].abs() + p[2].abs())
            .fold(0.0_f32, f32::max);
        assert!(max_corner > 1.4, "QEF should preserve sharp box corners, got {max_corner}");

        let high_res = extract_surface_nets(
            &Sdf3DNode::Sphere {
                center: [0.0, 0.0, 0.0],
                radius: 0.5,
            },
            96,
        );
        assert!(signed_volume(&high_res) > 0.5);
        assert_eq!(crate::boundary_edge_count(&high_res.indices), 0);
    }
}
