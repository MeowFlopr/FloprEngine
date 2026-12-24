//! Composable procedural sweep, branching loft, mesh modifiers, and UV helpers for `.model3d.rhai`.

use super::mesh_ops::{ScriptMesh, loft_rings};
use crate::branch_loft::{BranchNodeSpec, build_branch_loft};
use crate::subd::{MeshModifierSpec, apply_mesh_modifier};
use glam::Vec3;
use std::collections::HashMap;
use std::f32::consts::TAU;

fn sample_piecewise(vals: &[f32], t: f32, fallback: f32) -> f32 {
    if vals.is_empty() {
        return fallback;
    }
    if vals.len() == 1 {
        return vals[0];
    }
    let pos = t.clamp(0.0, 1.0) * (vals.len() - 1) as f32;
    let i0 = (pos.floor() as usize).min(vals.len() - 2);
    let frac = pos - i0 as f32;
    vals[i0] * (1.0 - frac) + vals[i0 + 1] * frac
}

fn profile_ring_offsets(profile: &str, sides: u32, rx: f32, rz: f32) -> Vec<(f32, f32)> {
    match profile.trim().to_ascii_lowercase().as_str() {
        "diamond" => vec![(rx, 0.0), (0.0, rz), (-rx, 0.0), (0.0, -rz)],
        "rect" | "strap" | "band" => vec![(rx, rz), (-rx, rz), (-rx, -rz), (rx, -rz)],
        "blade" | "hair" => {
            let n = sides.clamp(6, 32) as usize;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let a = (i as f32 / n as f32) * TAU;
                let (sa, ca) = a.sin_cos();
                // Pinches lateral edges into sharp blade tips while keeping a fuller front arch.
                let px = rx * ca.signum() * ca.abs().powf(0.75);
                let py = if sa >= 0.0 {
                    rz * sa.powf(1.35)
                } else {
                    -rz * 0.55 * (-sa).powf(1.35)
                };
                pts.push((px, py));
            }
            pts
        }
        _ => {
            let n = sides.clamp(3, 48) as usize;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let a = (i as f32 / n as f32) * TAU;
                let (sa, ca) = a.sin_cos();
                pts.push((rx * ca, rz * sa));
            }
            pts
        }
    }
}

pub fn sweep_profile(
    spine: &[Vec3],
    rx_list: &[f32],
    rz_list: &[f32],
    profile: &str,
    sides: u32,
    cap_ends: bool,
) -> Result<ScriptMesh, String> {
    if spine.len() < 2 {
        return Err(String::from("sweep requires at least 2 spine points"));
    }
    let n = spine.len();
    let mut rings = Vec::with_capacity(n);
    let mut prev_fwd = Vec3::Z;

    for (i, &pt) in spine.iter().enumerate() {
        let t = i as f32 / (n - 1) as f32;
        let raw_tang = if i == 0 {
            spine[1] - spine[0]
        } else if i + 1 == n {
            spine[n - 1] - spine[n - 2]
        } else {
            spine[i + 1] - spine[i - 1]
        };
        let tang = if raw_tang.length_squared() > 1e-8 {
            raw_tang.normalize()
        } else {
            Vec3::Y
        };

        let mut fwd = prev_fwd - tang * prev_fwd.dot(tang);
        if fwd.length_squared() < 1e-6 {
            let alt = if tang.z.abs() < 0.9 {
                Vec3::Z
            } else {
                Vec3::X
            };
            fwd = alt - tang * alt.dot(tang);
        }
        fwd = fwd.normalize();
        prev_fwd = fwd;
        let side = tang.cross(fwd).normalize_or_zero();

        let rx = sample_piecewise(rx_list, t, 0.04).abs().max(1e-4);
        let rz = sample_piecewise(rz_list, t, rx).abs().max(1e-4);
        let offsets = profile_ring_offsets(profile, sides, rx, rz);
        let mut ring = Vec::with_capacity(offsets.len());
        for (ox, oz) in offsets {
            ring.push(pt + side * ox + fwd * oz);
        }
        rings.push(ring);
    }

    loft_rings(&rings, cap_ends, cap_ends)
}

pub fn branch_loft_rhai(
    nodes: &[BranchNodeSpec],
    profile_sides: u32,
    subdivisions: u32,
) -> Result<ScriptMesh, String> {
    if nodes.len() < 2 {
        return Err(String::from("branch_loft requires at least 2 nodes"));
    }
    let res = build_branch_loft(nodes, profile_sides.clamp(4, 32), subdivisions.min(3));
    if res.mesh.positions.is_empty() || res.mesh.indices.len() < 3 {
        return Err(String::from(
            "branch_loft produced an empty mesh; check node parent names",
        ));
    }
    Ok(ScriptMesh::from_raw(res.mesh))
}

pub fn subdivide_mesh(mesh: &ScriptMesh, levels: u32, crease_angle_deg: f32) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(
        &mut raw,
        &MeshModifierSpec::Subdivide {
            levels: levels.clamp(1, 3),
            crease_angle_deg,
        },
    );
    ScriptMesh::from_raw(raw)
}

pub fn solidify_mesh(mesh: &ScriptMesh, thickness: f32, offset: f32) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(&mut raw, &MeshModifierSpec::Solidify { thickness, offset });
    ScriptMesh::from_raw(raw)
}

pub fn crease_normals_mesh(mesh: &ScriptMesh, angle_deg: f32) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(&mut raw, &MeshModifierSpec::CreaseNormals { angle_deg });
    ScriptMesh::from_raw(raw)
}

pub fn weld_mesh(mesh: &ScriptMesh, epsilon: f32) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(&mut raw, &MeshModifierSpec::Weld { epsilon });
    ScriptMesh::from_raw(raw)
}

pub fn bend_mesh(mesh: &ScriptMesh, angle_deg: f32, axis: &str) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(
        &mut raw,
        &MeshModifierSpec::Bend {
            angle_deg,
            axis: axis.to_string(),
        },
    );
    let mut out = ScriptMesh::from_raw(raw);
    if out.positions.len() == mesh.positions.len() {
        out.uvs = mesh.uvs.clone();
    }
    out
}

pub fn taper_mesh(mesh: &ScriptMesh, factor: f32, axis: &str) -> ScriptMesh {
    let mut raw = mesh.to_raw();
    apply_mesh_modifier(
        &mut raw,
        &MeshModifierSpec::Taper {
            factor,
            axis: axis.to_string(),
        },
    );
    let mut out = ScriptMesh::from_raw(raw);
    if out.positions.len() == mesh.positions.len() {
        out.uvs = mesh.uvs.clone();
    }
    out
}

fn mesh_bounds(mesh: &ScriptMesh) -> (Vec3, Vec3) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in &mesh.positions {
        let v = Vec3::from_array(p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    if !bmin.x.is_finite() {
        return (Vec3::ZERO, Vec3::ONE);
    }
    (bmin, bmax)
}

pub fn uv_planar_mesh(mesh: &ScriptMesh, axis: &str) -> ScriptMesh {
    let mut out = mesh.clone();
    if out.positions.is_empty() {
        out.uvs = Some(Vec::new());
        return out;
    }
    let (bmin, bmax) = mesh_bounds(&out);
    let ext = (bmax - bmin).max(Vec3::splat(1e-5));
    let mode = axis.trim().to_ascii_lowercase();
    let uvs = out
        .positions
        .iter()
        .map(|&p| match mode.as_str() {
            "x" | "side" | "left" | "right" => {
                [(p[2] - bmin.z) / ext.z, (bmax.y - p[1]) / ext.y]
            }
            "y" | "top" | "bottom" => [(p[0] - bmin.x) / ext.x, (p[2] - bmin.z) / ext.z],
            _ => [(p[0] - bmin.x) / ext.x, (bmax.y - p[1]) / ext.y],
        })
        .collect();
    out.uvs = Some(uvs);
    out
}

pub fn uv_cylindrical_mesh(mesh: &ScriptMesh) -> ScriptMesh {
    let mut out = mesh.clone();
    if out.positions.is_empty() {
        out.uvs = Some(Vec::new());
        return out;
    }
    let (bmin, bmax) = mesh_bounds(&out);
    let cx = 0.5 * (bmin.x + bmax.x);
    let cz = 0.5 * (bmin.z + bmax.z);
    let dy = (bmax.y - bmin.y).max(1e-5);

    let mut base_uvs: Vec<[f32; 2]> = out
        .positions
        .iter()
        .map(|&p| {
            let u = 0.5 + (p[0] - cx).atan2(p[2] - cz) / TAU;
            let v = ((bmax.y - p[1]) / dy).clamp(0.0, 1.0);
            [u, v]
        })
        .collect();

    let mut wrapped_cache: HashMap<u32, u32> = HashMap::new();
    let orig_len = out.positions.len();
    for tri in out.indices.chunks_exact_mut(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= orig_len || ib >= orig_len || ic >= orig_len {
            continue;
        }
        let us = [base_uvs[ia][0], base_uvs[ib][0], base_uvs[ic][0]];
        let u_min = us[0].min(us[1]).min(us[2]);
        let u_max = us[0].max(us[1]).max(us[2]);
        if u_max - u_min > 0.5 {
            for idx_ref in tri.iter_mut() {
                let vi = *idx_ref as usize;
                if base_uvs[vi][0] < 0.5 {
                    let new_idx = *wrapped_cache.entry(*idx_ref).or_insert_with(|| {
                        let ni = out.positions.len() as u32;
                        out.positions.push(out.positions[vi]);
                        out.normals.push(out.normals[vi]);
                        base_uvs.push([base_uvs[vi][0] + 1.0, base_uvs[vi][1]]);
                        ni
                    });
                    *idx_ref = new_idx;
                }
            }
        }
    }
    out.uvs = Some(base_uvs);
    out
}

pub fn uv_box_mesh(mesh: &ScriptMesh) -> ScriptMesh {
    if mesh.positions.is_empty() || mesh.indices.len() < 3 {
        let mut out = mesh.clone();
        out.uvs = Some(vec![[0.0, 0.0]; out.positions.len()]);
        return out;
    }
    let (bmin, bmax) = mesh_bounds(mesh);
    let ext = (bmax - bmin).max(Vec3::splat(1e-5));
    let n = mesh.positions.len();

    let mut positions = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut indices = Vec::with_capacity(mesh.indices.len());
    let mut cache: HashMap<(u32, i32, i32), u32> = HashMap::with_capacity(n);

    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= n || ib >= n || ic >= n {
            continue;
        }
        let p0 = Vec3::from_array(mesh.positions[ia]);
        let p1 = Vec3::from_array(mesh.positions[ib]);
        let p2 = Vec3::from_array(mesh.positions[ic]);
        let fnrm = (p1 - p0).cross(p2 - p0).abs();
        let axis = if fnrm.x >= fnrm.y && fnrm.x >= fnrm.z {
            0
        } else if fnrm.y >= fnrm.x && fnrm.y >= fnrm.z {
            1
        } else {
            2
        };
        for &vi in tri {
            let p = mesh.positions[vi as usize];
            let uv = match axis {
                0 => [(p[2] - bmin.z) / ext.z, (bmax.y - p[1]) / ext.y],
                1 => [(p[0] - bmin.x) / ext.x, (p[2] - bmin.z) / ext.z],
                _ => [(p[0] - bmin.x) / ext.x, (bmax.y - p[1]) / ext.y],
            };
            let key = (vi, (uv[0] * 10_000.0).round() as i32, (uv[1] * 10_000.0).round() as i32);
            let dst = *cache.entry(key).or_insert_with(|| {
                let ni = positions.len() as u32;
                positions.push(p);
                normals.push(mesh.normals[vi as usize]);
                uvs.push(uv);
                ni
            });
            indices.push(dst);
        }
    }

    ScriptMesh {
        positions,
        normals,
        uvs: Some(uvs),
        indices,
    }
}

fn remap_uv_rect(uv: [f32; 2], rect: [f32; 4], aw: f32, ah: f32) -> [f32; 2] {
    let rw = (rect[2] - 1.0).max(0.0);
    let rh = (rect[3] - 1.0).max(0.0);
    [
        (rect[0] + 0.5 + uv[0].clamp(0.0, 1.0) * rw) / aw,
        (rect[1] + 0.5 + uv[1].clamp(0.0, 1.0) * rh) / ah,
    ]
}

pub fn uv_rect_mesh(
    mesh: &ScriptMesh,
    rect: [f32; 4],
    atlas_w: f32,
    atlas_h: f32,
) -> ScriptMesh {
    let mut out = if mesh.uvs.is_some() {
        mesh.clone()
    } else {
        uv_box_mesh(mesh)
    };
    let aw = atlas_w.abs().max(1.0);
    let ah = atlas_h.abs().max(1.0);
    if let Some(ref mut uvs) = out.uvs {
        for uv in uvs.iter_mut() {
            *uv = remap_uv_rect(*uv, rect, aw, ah);
        }
    }
    out
}

pub fn uv_front_tile_mesh(
    mesh: &ScriptMesh,
    face_rect: [f32; 4],
    back_rect: [f32; 4],
    atlas_w: f32,
    atlas_h: f32,
) -> ScriptMesh {
    if mesh.positions.is_empty() || mesh.indices.len() < 3 {
        let mut out = mesh.clone();
        out.uvs = Some(vec![[0.0, 0.0]; out.positions.len()]);
        return out;
    }
    let (bmin, bmax) = mesh_bounds(mesh);
    let ext = (bmax - bmin).max(Vec3::splat(1e-5));
    let aw = atlas_w.abs().max(1.0);
    let ah = atlas_h.abs().max(1.0);
    let n = mesh.positions.len();

    let mut positions = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut indices = Vec::with_capacity(mesh.indices.len());
    let mut cache: HashMap<(u32, bool, i32, i32), u32> = HashMap::with_capacity(n);

    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= n || ib >= n || ic >= n {
            continue;
        }
        let p0 = Vec3::from_array(mesh.positions[ia]);
        let p1 = Vec3::from_array(mesh.positions[ib]);
        let p2 = Vec3::from_array(mesh.positions[ic]);
        let fnrm = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        let is_front = fnrm.z > 0.25;
        let abs_n = fnrm.abs();
        let box_axis = if abs_n.x >= abs_n.y && abs_n.x >= abs_n.z {
            0
        } else if abs_n.y >= abs_n.x && abs_n.y >= abs_n.z {
            1
        } else {
            2
        };

        for &vi in tri {
            let p = mesh.positions[vi as usize];
            let uv = if is_front {
                let raw_uv = [(p[0] - bmin.x) / ext.x, (bmax.y - p[1]) / ext.y];
                remap_uv_rect(raw_uv, face_rect, aw, ah)
            } else {
                let raw_uv = match box_axis {
                    0 => [(p[2] - bmin.z) / ext.z, (bmax.y - p[1]) / ext.y],
                    1 => [(p[0] - bmin.x) / ext.x, (p[2] - bmin.z) / ext.z],
                    _ => [(p[0] - bmin.x) / ext.x, (bmax.y - p[1]) / ext.y],
                };
                remap_uv_rect(raw_uv, back_rect, aw, ah)
            };
            let key = (
                vi,
                is_front,
                (uv[0] * 10_000.0).round() as i32,
                (uv[1] * 10_000.0).round() as i32,
            );
            let dst = *cache.entry(key).or_insert_with(|| {
                let ni = positions.len() as u32;
                positions.push(p);
                normals.push(mesh.normals[vi as usize]);
                uvs.push(uv);
                ni
            });
            indices.push(dst);
        }
    }

    ScriptMesh {
        positions,
        normals,
        uvs: Some(uvs),
        indices,
    }
}

fn glyph_strokes(ch: char) -> &'static [&'static [u8]] {
    // 3x5 grid indices: 0..2 top, 3..5 upper-mid, 6..8 mid, 9..11 lower-mid, 12..14 bottom.
    match ch.to_ascii_uppercase() {
        'A' => &[&[12, 6, 1, 8, 14], &[6, 8]],
        'B' => &[&[12, 0, 1, 5, 7, 6], &[7, 11, 13, 12]],
        'C' => &[&[2, 1, 3, 9, 13, 14]],
        'D' => &[&[12, 0, 1, 5, 11, 13, 12]],
        'E' => &[&[2, 0, 12, 14], &[6, 7]],
        'F' => &[&[2, 0, 12], &[6, 7]],
        'G' => &[&[2, 1, 3, 9, 13, 14, 8, 7]],
        'H' => &[&[0, 12], &[2, 14], &[6, 8]],
        'I' => &[&[0, 2], &[1, 13], &[12, 14]],
        'J' => &[&[0, 2], &[2, 11, 13, 9]],
        'K' => &[&[0, 12], &[2, 6, 14]],
        'L' => &[&[0, 12, 14]],
        'M' => &[&[12, 0, 7, 2, 14]],
        'N' => &[&[12, 0, 14, 2]],
        'O' => &[&[1, 3, 9, 13, 11, 5, 1]],
        'P' => &[&[12, 0, 1, 5, 7, 6]],
        'Q' => &[&[1, 3, 9, 13, 11, 5, 1], &[10, 14]],
        'R' => &[&[12, 0, 1, 5, 7, 6], &[7, 14]],
        'S' => &[&[2, 1, 3, 6, 8, 11, 13, 12]],
        'T' => &[&[0, 2], &[1, 13]],
        'U' => &[&[0, 9, 13, 11, 2]],
        'V' => &[&[0, 13, 2]],
        'W' => &[&[0, 12, 7, 14, 2]],
        'X' => &[&[0, 14], &[2, 12]],
        'Y' => &[&[0, 7, 2], &[7, 13]],
        'Z' => &[&[0, 2, 12, 14]],
        '0' => &[&[1, 3, 9, 13, 11, 5, 1], &[9, 5]],
        '1' => &[&[3, 1, 13], &[12, 14]],
        '2' => &[&[3, 1, 5, 7, 9, 12, 14]],
        '3' => &[&[0, 1, 5, 7, 6], &[7, 11, 13, 12]],
        '4' => &[&[0, 6, 8], &[2, 14]],
        '5' => &[&[2, 0, 6, 7, 11, 13, 12]],
        '6' => &[&[2, 1, 3, 9, 13, 11, 7, 6]],
        '7' => &[&[0, 2, 13]],
        '8' => &[&[1, 3, 7, 11, 13, 9, 7, 5, 1]],
        '9' => &[&[12, 13, 11, 5, 1, 3, 7, 8]],
        '-' => &[&[6, 8]],
        ':' => &[&[4, 4], &[10, 10]],
        '.' => &[&[13, 13]],
        '/' => &[&[12, 2]],
        '!' => &[&[1, 7], &[13, 13]],
        '?' => &[&[3, 1, 5, 7, 10], &[13, 13]],
        '+' => &[&[4, 10], &[6, 8]],
        _ => &[],
    }
}

pub fn stroke_text_3d(text: &str, height: f32, tube_radius: f32) -> Result<ScriptMesh, String> {
    let h = height.max(0.02);
    let r = tube_radius.clamp(0.001, h * 0.25);
    let char_w = h * 0.52;
    let advance = h * 0.72;
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Ok(ScriptMesh::default());
    }
    let total_w = (chars.len().saturating_sub(1)) as f32 * advance + char_w;
    let x0 = -total_w * 0.5 + char_w * 0.5;
    let mut parts = Vec::new();
    for (ci, ch) in chars.iter().enumerate() {
        let cx = x0 + ci as f32 * advance;
        for stroke in glyph_strokes(*ch) {
            if stroke.is_empty() {
                continue;
            }
            let mut pts = Vec::with_capacity(stroke.len().max(2));
            for &idx in *stroke {
                let gx = (idx % 3) as f32 - 1.0;
                let gy = 2.0 - (idx / 3) as f32;
                pts.push(Vec3::new(cx + gx * (char_w * 0.5), gy * (h * 0.25), 0.0));
            }
            if pts.len() == 1 {
                let p = pts[0];
                pts.push(p + Vec3::new(0.0, r * 0.5, 0.0));
                pts[0] = p - Vec3::new(0.0, r * 0.5, 0.0);
            }
            parts.push(sweep_profile(&pts, &[r], &[r], "round", 7, true)?);
        }
    }
    Ok(ScriptMesh::join_all(&parts))
}
