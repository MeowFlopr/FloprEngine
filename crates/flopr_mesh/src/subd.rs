use crate::builders::{polygon_signed_area, triangulate_ear_clip};
use crate::decimate::recompute_normals;
use crate::surface_nets::RawMesh3D;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

fn default_crease_angle() -> f32 {
    45.0
}

fn default_weld_eps() -> f32 {
    1e-4
}

fn default_bend_axis() -> String {
    String::from("z")
}

fn default_taper_axis() -> String {
    String::from("y")
}

fn default_subdivide_levels() -> u32 {
    1
}

fn default_subdivide_crease_angle() -> f32 {
    180.0
}

fn default_bevel_segments() -> u32 {
    1
}

fn default_bevel_angle() -> f32 {
    40.0
}

#[derive(Debug, Clone, Default)]
pub struct PolyMesh3D {
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<Vec<u32>>,
    pub creases: Vec<[u32; 2]>,
    pub crease_angle_deg: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MeshModifierSpec {
    #[serde(alias = "mirror_x", alias = "mirrorx")]
    MirrorX,
    #[serde(alias = "solidify")]
    Solidify {
        thickness: f32,
        #[serde(default)]
        offset: f32,
    },
    #[serde(alias = "subdivide", alias = "subsurf", alias = "catmull_clark")]
    Subdivide {
        #[serde(default = "default_subdivide_levels")]
        levels: u32,
        #[serde(default = "default_subdivide_crease_angle")]
        crease_angle_deg: f32,
    },
    #[serde(alias = "crease_normals", alias = "creasenormals")]
    CreaseNormals {
        #[serde(default = "default_crease_angle")]
        angle_deg: f32,
    },
    #[serde(alias = "weld")]
    Weld {
        #[serde(default = "default_weld_eps")]
        epsilon: f32,
    },
    #[serde(alias = "bend")]
    Bend {
        angle_deg: f32,
        #[serde(default = "default_bend_axis")]
        axis: String,
    },
    #[serde(alias = "taper")]
    Taper {
        factor: f32,
        #[serde(default = "default_taper_axis")]
        axis: String,
    },
    #[serde(alias = "bevel")]
    Bevel {
        width: f32,
        #[serde(default = "default_bevel_segments")]
        segments: u32,
        #[serde(default = "default_bevel_angle")]
        angle_deg: f32,
    },
}

fn quantize_pos(p: [f32; 3], inv_eps: f32) -> (i64, i64, i64) {
    (
        (p[0] * inv_eps).round() as i64,
        (p[1] * inv_eps).round() as i64,
        (p[2] * inv_eps).round() as i64,
    )
}

fn normalize_or_y(v: Vec3) -> [f32; 3] {
    let n = v.normalize_or_zero();
    if n.length_squared() < 1e-6 {
        [0.0, 1.0, 0.0]
    } else {
        n.to_array()
    }
}

pub fn apply_mesh_modifiers(mesh: &mut RawMesh3D, modifiers: &[MeshModifierSpec]) {
    for modifier in modifiers {
        apply_mesh_modifier(mesh, modifier);
    }
}

pub fn apply_mesh_modifier(mesh: &mut RawMesh3D, modifier: &MeshModifierSpec) {
    match modifier {
        MeshModifierSpec::MirrorX => apply_mirror_x(mesh, 1e-4),
        MeshModifierSpec::Solidify { thickness, offset } => {
            apply_solidify(mesh, *thickness, *offset);
        }
        MeshModifierSpec::Subdivide {
            levels,
            crease_angle_deg,
        } => {
            let mut poly = raw_to_poly_with_quad_pairing(mesh);
            subdivide_poly(&mut poly, *levels);
            *mesh = poly_to_raw(&poly, *crease_angle_deg);
        }
        MeshModifierSpec::CreaseNormals { angle_deg } => {
            apply_crease_normals(mesh, *angle_deg);
        }
        MeshModifierSpec::Weld { epsilon } => {
            apply_weld(mesh, *epsilon);
        }
        MeshModifierSpec::Bend { angle_deg, axis } => {
            apply_bend(mesh, *angle_deg, axis);
        }
        MeshModifierSpec::Taper { factor, axis } => {
            apply_taper(mesh, *factor, axis);
        }
        MeshModifierSpec::Bevel {
            width,
            segments,
            angle_deg,
        } => {
            let mut poly = raw_to_poly_with_quad_pairing(mesh);
            crate::bevel::apply_bevel_poly(&mut poly, *width, *segments, *angle_deg);
            let crease = poly.crease_angle_deg.unwrap_or(*angle_deg);
            *mesh = poly_to_raw(&poly, crease);
        }
    }
}

pub fn apply_poly_modifiers(poly: &mut PolyMesh3D, modifiers: &[MeshModifierSpec]) {
    for modifier in modifiers {
        match modifier {
            MeshModifierSpec::MirrorX => apply_mirror_x_poly(poly, 1e-4),
            MeshModifierSpec::Solidify { thickness, offset } => {
                apply_solidify_poly(poly, *thickness, *offset);
            }
            MeshModifierSpec::Subdivide {
                levels,
                crease_angle_deg,
            } => {
                subdivide_poly(poly, *levels);
                poly.crease_angle_deg = Some(*crease_angle_deg);
            }
            MeshModifierSpec::CreaseNormals { angle_deg } => {
                poly.crease_angle_deg = Some(*angle_deg);
            }
            MeshModifierSpec::Weld { epsilon } => {
                apply_weld_poly(poly, *epsilon);
            }
            MeshModifierSpec::Bend { angle_deg, axis } => {
                apply_bend_poly(poly, *angle_deg, axis);
            }
            MeshModifierSpec::Taper { factor, axis } => {
                apply_taper_poly(poly, *factor, axis);
            }
            MeshModifierSpec::Bevel {
                width,
                segments,
                angle_deg,
            } => {
                crate::bevel::apply_bevel_poly(poly, *width, *segments, *angle_deg);
            }
        }
    }
}

pub fn apply_weld(mesh: &mut RawMesh3D, epsilon: f32) {
    let n = mesh.positions.len();
    if n == 0 || mesh.indices.len() < 3 {
        return;
    }
    let inv_eps = 1.0 / epsilon.abs().max(1e-6);
    let mut cell_to_id: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(n);
    let mut sum_pos: Vec<Vec3> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut old_to_new = vec![0u32; n];

    for (i, &p) in mesh.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let id = *cell_to_id.entry(key).or_insert_with(|| {
            let new_id = sum_pos.len() as u32;
            sum_pos.push(Vec3::ZERO);
            counts.push(0);
            new_id
        });
        sum_pos[id as usize] += Vec3::from_array(p);
        counts[id as usize] += 1;
        old_to_new[i] = id;
    }

    let mut new_positions: Vec<[f32; 3]> = sum_pos
        .into_iter()
        .zip(counts)
        .map(|(s, c)| (s / c.max(1) as f32).to_array())
        .collect();

    let mut used = vec![u32::MAX; new_positions.len()];
    let mut compact_pos = Vec::new();
    let mut new_indices = Vec::with_capacity(mesh.indices.len());

    for tri in mesh.indices.chunks_exact(3) {
        let (a0, b0, c0) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a0 >= n || b0 >= n || c0 >= n {
            continue;
        }
        let a = old_to_new[a0] as usize;
        let b = old_to_new[b0] as usize;
        let c = old_to_new[c0] as usize;
        if a == b || b == c || a == c {
            continue;
        }
        for &vi in &[a, b, c] {
            if used[vi] == u32::MAX {
                used[vi] = compact_pos.len() as u32;
                compact_pos.push(new_positions[vi]);
            }
            new_indices.push(used[vi]);
        }
    }

    new_positions.clear();
    mesh.positions = compact_pos;
    mesh.indices = new_indices;
    recompute_normals(mesh);
}

pub fn apply_mirror_x(mesh: &mut RawMesh3D, weld_eps: f32) {
    let n = mesh.positions.len();
    if n == 0 || mesh.indices.len() < 3 {
        return;
    }
    if mesh.normals.len() != n {
        recompute_normals(mesh);
    }
    let eps = weld_eps.abs().max(1e-6);
    let has_off_plane = mesh.positions.iter().any(|p| p[0].abs() > eps);

    let mut mirror_map = vec![0u32; n];
    for i in 0..n {
        if mesh.positions[i][0].abs() <= eps {
            mesh.positions[i][0] = 0.0;
            if mesh.normals[i][0].abs() < 0.99 {
                mesh.normals[i][0] = 0.0;
                mesh.normals[i] = normalize_or_y(Vec3::from_array(mesh.normals[i]));
            }
            mirror_map[i] = i as u32;
        } else {
            let mid = mesh.positions.len() as u32;
            mesh.positions
                .push([-mesh.positions[i][0], mesh.positions[i][1], mesh.positions[i][2]]);
            mesh.normals
                .push([-mesh.normals[i][0], mesh.normals[i][1], mesh.normals[i][2]]);
            mirror_map[i] = mid;
        }
    }

    let orig_tris: Vec<[u32; 3]> = mesh
        .indices
        .chunks_exact(3)
        .filter_map(|t| {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            if a < n && b < n && c < n {
                Some([t[0], t[1], t[2]])
            } else {
                None
            }
        })
        .collect();

    let mut out_indices = Vec::with_capacity(orig_tris.len() * 6);
    for [a, b, c] in orig_tris {
        let ma = mirror_map[a as usize];
        let mb = mirror_map[b as usize];
        let mc = mirror_map[c as usize];
        if has_off_plane && ma == a && mb == b && mc == c {
            continue;
        }
        out_indices.extend_from_slice(&[a, b, c]);
        out_indices.extend_from_slice(&[ma, mc, mb]);
    }
    mesh.indices = out_indices;
}

pub fn apply_solidify(mesh: &mut RawMesh3D, thickness: f32, offset: f32) {
    let n = mesh.positions.len();
    if n == 0 || mesh.indices.len() < 3 || thickness.abs() < 1e-6 {
        return;
    }

    let inv_eps = 100_000.0_f32;
    let mut cluster_map: HashMap<(i64, i64, i64), usize> = HashMap::with_capacity(n);
    let mut vert_cluster = vec![0usize; n];
    for (i, &p) in mesh.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let cid = *cluster_map.entry(key).or_insert_with(|| i);
        vert_cluster[i] = cid;
    }

    let mut cluster_acc = vec![Vec3::ZERO; n];
    let mut dir_edges: HashSet<(usize, usize)> = HashSet::new();
    let mut orig_tris = Vec::with_capacity(mesh.indices.len() / 3);

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n || a == b || b == c || a == c {
            continue;
        }
        let pa = Vec3::from_array(mesh.positions[a]);
        let pb = Vec3::from_array(mesh.positions[b]);
        let pc = Vec3::from_array(mesh.positions[c]);
        let fnrm = (pb - pa).cross(pc - pa);
        cluster_acc[vert_cluster[a]] += fnrm;
        cluster_acc[vert_cluster[b]] += fnrm;
        cluster_acc[vert_cluster[c]] += fnrm;

        let ca = vert_cluster[a];
        let cb = vert_cluster[b];
        let cc = vert_cluster[c];
        dir_edges.insert((ca, cb));
        dir_edges.insert((cb, cc));
        dir_edges.insert((cc, ca));
        orig_tris.push([a, b, c]);
    }
    if orig_tris.is_empty() {
        return;
    }

    let mut smooth_nrms = vec![Vec3::Y; n];
    for i in 0..n {
        let s = cluster_acc[vert_cluster[i]];
        if s.length_squared() > 1e-8 {
            smooth_nrms[i] = s.normalize();
        }
    }
    if mesh.normals.len() != n {
        recompute_normals(mesh);
    }

    let thick = thickness.abs();
    let off = if thickness < 0.0 && offset.abs() < 1e-6 {
        -1.0
    } else {
        offset.clamp(-1.0, 1.0)
    };
    let d_outer = thick * (0.5 + 0.5 * off);
    let d_inner = thick * (-0.5 + 0.5 * off);

    let orig_pos = mesh.positions.clone();
    let orig_nrm = mesh.normals.clone();
    let mut positions = Vec::with_capacity(n * 2 + orig_tris.len());
    let mut normals = Vec::with_capacity(n * 2 + orig_tris.len());
    let mut indices = Vec::with_capacity(orig_tris.len() * 6);

    for i in 0..n {
        let p = Vec3::from_array(orig_pos[i]) + smooth_nrms[i] * d_outer;
        positions.push(p.to_array());
        normals.push(orig_nrm[i]);
    }
    for i in 0..n {
        let p = Vec3::from_array(orig_pos[i]) + smooth_nrms[i] * d_inner;
        let on = Vec3::from_array(orig_nrm[i]);
        positions.push(p.to_array());
        normals.push((-on).to_array());
    }

    let inner_off = n as u32;
    for &[a, b, c] in &orig_tris {
        indices.extend_from_slice(&[a as u32, b as u32, c as u32]);
        indices.extend_from_slice(&[
            inner_off + a as u32,
            inner_off + c as u32,
            inner_off + b as u32,
        ]);
    }

    for &[a, b, c] in &orig_tris {
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            let cu = vert_cluster[u];
            let cv = vert_cluster[v];
            if cu == cv || dir_edges.contains(&(cv, cu)) {
                continue;
            }
            let r0 = Vec3::from_array(positions[inner_off as usize + u]);
            let r1 = Vec3::from_array(positions[inner_off as usize + v]);
            let r2 = Vec3::from_array(positions[v]);
            let r3 = Vec3::from_array(positions[u]);
            let rim_nrm = normalize_or_y((r1 - r0).cross(r2 - r0));
            let base = positions.len() as u32;
            positions.extend_from_slice(&[r0.to_array(), r1.to_array(), r2.to_array(), r3.to_array()]);
            normals.extend_from_slice(&[rim_nrm, rim_nrm, rim_nrm, rim_nrm]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    mesh.positions = positions;
    mesh.normals = normals;
    mesh.indices = indices;
}

pub fn apply_crease_normals(mesh: &mut RawMesh3D, angle_deg: f32) {
    let n = mesh.positions.len();
    if n == 0 || mesh.indices.len() < 3 {
        return;
    }
    let inv_eps = 100_000.0_f32;
    let mut cluster_map: HashMap<(i64, i64, i64), usize> = HashMap::with_capacity(n);
    let mut vert_cluster = vec![0usize; n];
    for (i, &p) in mesh.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let next_id = cluster_map.len();
        let cid = *cluster_map.entry(key).or_insert(next_id);
        vert_cluster[i] = cid;
    }

    let num_clusters = cluster_map.len();
    let mut cluster_tris: Vec<Vec<(usize, f32)>> = vec![Vec::new(); num_clusters];
    let mut tri_verts: Vec<[usize; 3]> = Vec::with_capacity(mesh.indices.len() / 3);
    let mut tri_nrms: Vec<Vec3> = Vec::with_capacity(mesh.indices.len() / 3);

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n || a == b || b == c || a == c {
            continue;
        }
        let pa = Vec3::from_array(mesh.positions[a]);
        let pb = Vec3::from_array(mesh.positions[b]);
        let pc = Vec3::from_array(mesh.positions[c]);
        let cross = (pb - pa).cross(pc - pa);
        let len = cross.length();
        if len <= 1e-8 {
            continue;
        }
        let fnrm = cross / len;
        let ti = tri_verts.len();
        tri_verts.push([a, b, c]);
        tri_nrms.push(fnrm);

        let e_ab = (pb - pa).normalize_or_zero();
        let e_bc = (pc - pb).normalize_or_zero();
        let e_ca = (pa - pc).normalize_or_zero();
        let ang_a = (-e_ca).dot(e_ab).clamp(-1.0, 1.0).acos().max(1e-4);
        let ang_b = (-e_ab).dot(e_bc).clamp(-1.0, 1.0).acos().max(1e-4);
        let ang_c = (-e_bc).dot(e_ca).clamp(-1.0, 1.0).acos().max(1e-4);

        cluster_tris[vert_cluster[a]].push((ti, ang_a));
        cluster_tris[vert_cluster[b]].push((ti, ang_b));
        cluster_tris[vert_cluster[c]].push((ti, ang_c));
    }

    if tri_verts.is_empty() {
        return;
    }

    let cos_thresh = angle_deg.clamp(0.0, 180.0).to_radians().cos();
    let mut out_pos = Vec::with_capacity(n);
    let mut out_nrm = Vec::with_capacity(n);
    let mut out_idx = Vec::with_capacity(tri_verts.len() * 3);
    let mut corner_dedup: HashMap<(usize, i32, i32, i32), u32> = HashMap::new();

    for (ti, &vs) in tri_verts.iter().enumerate() {
        let base_nrm = tri_nrms[ti];
        for &vi in &vs {
            let cid = vert_cluster[vi];
            let mut sum = Vec3::ZERO;
            for &(tj, w) in &cluster_tris[cid] {
                if base_nrm.dot(tri_nrms[tj]) >= cos_thresh - 1e-5 {
                    sum += tri_nrms[tj] * w;
                }
            }
            let cnrm = sum.normalize_or_zero();
            let final_nrm = if cnrm.length_squared() > 1e-6 {
                cnrm
            } else {
                base_nrm
            };
            let nkey = (
                cid,
                (final_nrm.x * 1000.0).round() as i32,
                (final_nrm.y * 1000.0).round() as i32,
                (final_nrm.z * 1000.0).round() as i32,
            );
            let out_vi = *corner_dedup.entry(nkey).or_insert_with(|| {
                let id = out_pos.len() as u32;
                out_pos.push(mesh.positions[vi]);
                out_nrm.push(final_nrm.to_array());
                id
            });
            out_idx.push(out_vi);
        }
    }

    mesh.positions = out_pos;
    mesh.normals = out_nrm;
    mesh.indices = out_idx;
}

fn bend_positions(positions: &mut [[f32; 3]], mut normals: Option<&mut [[f32; 3]]>, angle_deg: f32, axis: &str) {
    let n = positions.len();
    let angle_rad = angle_deg.to_radians();
    if n == 0 || angle_rad.abs() < 1e-5 {
        return;
    }

    let ax = match axis.trim().to_ascii_lowercase().as_str() {
        "x" => 0,
        "y" => 1,
        _ => 2,
    };

    let (u_idx, v_idx) = match ax {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };

    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    for p in positions.iter() {
        u_min = u_min.min(p[u_idx]);
        u_max = u_max.max(p[u_idx]);
    }
    let span = (u_max - u_min).max(1e-4);
    let r = span / angle_rad;

    for i in 0..n {
        let u = positions[i][u_idx];
        let v = positions[i][v_idx];
        let theta = u / r;
        let (s, c) = theta.sin_cos();
        positions[i][u_idx] = (r - v) * s;
        positions[i][v_idx] = r - (r - v) * c;

        if let Some(ref mut nrms) = normals {
            let nu = nrms[i][u_idx];
            let nv = nrms[i][v_idx];
            nrms[i][u_idx] = nu * c - nv * s;
            nrms[i][v_idx] = nu * s + nv * c;
            nrms[i] = normalize_or_y(Vec3::from_array(nrms[i]));
        }
    }
}

pub fn apply_bend(mesh: &mut RawMesh3D, angle_deg: f32, axis: &str) {
    let n = mesh.positions.len();
    if n == 0 || angle_deg.to_radians().abs() < 1e-5 {
        return;
    }
    if mesh.normals.len() != n {
        recompute_normals(mesh);
    }
    bend_positions(&mut mesh.positions, Some(&mut mesh.normals), angle_deg, axis);
}

pub fn apply_bend_poly(poly: &mut PolyMesh3D, angle_deg: f32, axis: &str) {
    bend_positions(&mut poly.positions, None, angle_deg, axis);
}

fn taper_positions(positions: &mut [[f32; 3]], mut normals: Option<&mut [[f32; 3]]>, factor: f32, axis: &str) {
    let n = positions.len();
    if n == 0 || factor.abs() < 1e-5 {
        return;
    }

    let (ax, p1, p2) = match axis.trim().to_ascii_lowercase().as_str() {
        "x" => (0, 1, 2),
        "z" => (2, 0, 1),
        _ => (1, 0, 2),
    };

    let mut a_min = f32::INFINITY;
    let mut a_max = f32::NEG_INFINITY;
    for p in positions.iter() {
        a_min = a_min.min(p[ax]);
        a_max = a_max.max(p[ax]);
    }
    let span = (a_max - a_min).max(1e-4);

    for i in 0..n {
        let t = (positions[i][ax] - a_min) / span;
        let raw_s = 1.0 + factor * t;
        let s = raw_s.max(0.02);
        let ox1 = positions[i][p1];
        let ox2 = positions[i][p2];
        positions[i][p1] = ox1 * s;
        positions[i][p2] = ox2 * s;

        if let Some(ref mut nrms) = normals {
            let ds_da = if raw_s > 0.02 { factor / span } else { 0.0 };
            let nx1 = nrms[i][p1];
            let nx2 = nrms[i][p2];
            let nax = nrms[i][ax];
            nrms[i][p1] = nx1 / s;
            nrms[i][p2] = nx2 / s;
            nrms[i][ax] = nax - (ds_da / s) * (nx1 * ox1 + nx2 * ox2);
            nrms[i] = normalize_or_y(Vec3::from_array(nrms[i]));
        }
    }
}

pub fn apply_taper(mesh: &mut RawMesh3D, factor: f32, axis: &str) {
    let n = mesh.positions.len();
    if n == 0 || factor.abs() < 1e-5 {
        return;
    }
    if mesh.normals.len() != n {
        recompute_normals(mesh);
    }
    taper_positions(&mut mesh.positions, Some(&mut mesh.normals), factor, axis);
}

pub fn apply_taper_poly(poly: &mut PolyMesh3D, factor: f32, axis: &str) {
    taper_positions(&mut poly.positions, None, factor, axis);
}

fn edge_key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn merge_weighted_nodes(sources: &[([(usize, f32); 4], f32)]) -> [(usize, f32); 4] {
    let mut accum: Vec<(usize, f32)> = Vec::with_capacity(8);
    for &(arr, fac) in sources {
        if fac <= 0.0 {
            continue;
        }
        for &(ni, w) in &arr {
            if w <= 1e-6 {
                continue;
            }
            let contrib = w * fac;
            if let Some(entry) = accum.iter_mut().find(|e| e.0 == ni) {
                entry.1 += contrib;
            } else {
                accum.push((ni, contrib));
            }
        }
    }
    accum.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out = [(0usize, 0.0_f32); 4];
    let mut sum = 0.0_f32;
    let take = accum.len().min(4);
    for i in 0..take {
        out[i] = accum[i];
        sum += accum[i].1;
    }
    if sum > 1e-6 {
        for item in &mut out[..take] {
            item.1 /= sum;
        }
    } else if !sources.is_empty() {
        out = sources[0].0;
    }
    out
}

fn catmull_clark_step_ex(
    verts: &[Vec3],
    faces: &[Vec<usize>],
    creases: &HashSet<(usize, usize)>,
    in_weights: Option<&[[(usize, f32); 4]]>,
) -> (
    Vec<Vec3>,
    Vec<Vec<usize>>,
    HashSet<(usize, usize)>,
    Option<Vec<[(usize, f32); 4]>>,
) {
    let vcount = verts.len();
    let fcount = faces.len();
    let mut face_pts = Vec::with_capacity(fcount);
    let mut face_wts: Vec<[(usize, f32); 4]> = Vec::with_capacity(if in_weights.is_some() { fcount } else { 0 });
    let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut edge_order = Vec::new();
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); vcount];
    let mut vert_edges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); vcount];

    for (fi, face) in faces.iter().enumerate() {
        let k = face.len();
        let mut sum = Vec3::ZERO;
        for j in 0..k {
            let u = face[j];
            let v = face[(j + 1) % k];
            sum += verts[u];
            vert_faces[u].push(fi);
            let ek = edge_key(u, v);
            edge_faces
                .entry(ek)
                .or_insert_with(|| {
                    edge_order.push(ek);
                    Vec::new()
                })
                .push(fi);
        }
        face_pts.push(sum / k.max(1) as f32);
        if let Some(ws) = in_weights {
            let inv_k = 1.0 / k.max(1) as f32;
            let srcs: Vec<_> = face.iter().map(|&vi| (ws[vi], inv_k)).collect();
            face_wts.push(merge_weighted_nodes(&srcs));
        }
    }

    let mut next_verts = vec![Vec3::ZERO; vcount];
    let face_base = vcount;
    next_verts.extend_from_slice(&face_pts);

    let mut next_weights = if in_weights.is_some() {
        let mut nw = vec![[(0usize, 0.0_f32); 4]; vcount];
        nw.extend_from_slice(&face_wts);
        Some(nw)
    } else {
        None
    };

    let mut edge_vert_idx: HashMap<(usize, usize), usize> =
        HashMap::with_capacity(edge_faces.len());
    for ek in edge_order {
        let (u, v) = ek;
        vert_edges[u].push(ek);
        vert_edges[v].push(ek);
        let adj = &edge_faces[&ek];
        let ep = if adj.len() == 1 || creases.contains(&ek) {
            0.5 * (verts[u] + verts[v])
        } else if adj.len() == 2 {
            0.25 * (verts[u] + verts[v] + face_pts[adj[0]] + face_pts[adj[1]])
        } else {
            let mut sum = verts[u] + verts[v];
            for &fi in adj {
                sum += face_pts[fi];
            }
            sum / (2 + adj.len()) as f32
        };
        let vid = next_verts.len();
        next_verts.push(ep);
        edge_vert_idx.insert(ek, vid);

        if let (Some(ws), Some(nw)) = (in_weights, next_weights.as_mut()) {
            let ew = if adj.len() == 1 || creases.contains(&ek) {
                merge_weighted_nodes(&[(ws[u], 0.5), (ws[v], 0.5)])
            } else {
                let mut srcs = vec![(ws[u], 1.0), (ws[v], 1.0)];
                for &fi in adj {
                    srcs.push((face_wts[fi], 1.0));
                }
                merge_weighted_nodes(&srcs)
            };
            nw.push(ew);
        }
    }

    for i in 0..vcount {
        let p = verts[i];
        let mut boundary_nbrs = Vec::new();
        let mut crease_nbrs = Vec::new();
        for &ek in &vert_edges[i] {
            let other = if ek.0 == i { ek.1 } else { ek.0 };
            let is_bound = edge_faces.get(&ek).is_some_and(|a| a.len() == 1);
            if is_bound {
                boundary_nbrs.push(other);
            } else if creases.contains(&ek) {
                crease_nbrs.push(other);
            }
        }

        next_verts[i] = if !boundary_nbrs.is_empty() {
            if boundary_nbrs.len() == 2 && crease_nbrs.is_empty() {
                0.75 * p + 0.125 * (verts[boundary_nbrs[0]] + verts[boundary_nbrs[1]])
            } else {
                p
            }
        } else if crease_nbrs.len() >= 3 {
            p
        } else if crease_nbrs.len() == 2 {
            0.75 * p + 0.125 * (verts[crease_nbrs[0]] + verts[crease_nbrs[1]])
        } else {
            let n = vert_faces[i].len();
            let m = vert_edges[i].len();
            if n >= 3 && m >= 3 && n == m {
                let mut q = Vec3::ZERO;
                for &fi in &vert_faces[i] {
                    q += face_pts[fi];
                }
                q /= n as f32;
                let mut r = Vec3::ZERO;
                for &(u, v) in &vert_edges[i] {
                    r += 0.5 * (verts[u] + verts[v]);
                }
                r /= m as f32;
                (q + 2.0 * r + (n as f32 - 3.0) * p) / n as f32
            } else if m >= 2 {
                let mut r = Vec3::ZERO;
                for &(u, v) in &vert_edges[i] {
                    r += 0.5 * (verts[u] + verts[v]);
                }
                r /= m as f32;
                0.5 * p + 0.5 * r
            } else {
                p
            }
        };

        if let (Some(ws), Some(nw)) = (in_weights, next_weights.as_mut()) {
            let mut srcs = vec![(ws[i], 0.55)];
            let nf = vert_faces[i].len();
            if nf > 0 {
                let w_f = 0.25 / nf as f32;
                for &fi in &vert_faces[i] {
                    srcs.push((face_wts[fi], w_f));
                }
            }
            let ne = vert_edges[i].len();
            if ne > 0 {
                let w_e = 0.20 / ne as f32;
                for &(u, v) in &vert_edges[i] {
                    let other = if u == i { v } else { u };
                    srcs.push((ws[other], w_e));
                }
            }
            nw[i] = merge_weighted_nodes(&srcs);
        }
    }

    let mut next_faces = Vec::with_capacity(fcount * 4);
    for (fi, face) in faces.iter().enumerate() {
        let k = face.len();
        let f_vid = face_base + fi;
        for j in 0..k {
            let v_curr = face[j];
            let v_next = face[(j + 1) % k];
            let v_prev = face[(j + k - 1) % k];
            let e_next = edge_vert_idx[&edge_key(v_curr, v_next)];
            let e_prev = edge_vert_idx[&edge_key(v_prev, v_curr)];
            next_faces.push(vec![v_curr, e_next, f_vid, e_prev]);
        }
    }

    let mut next_creases = HashSet::with_capacity(creases.len() * 2);
    for &(u, v) in creases {
        if let Some(&ev) = edge_vert_idx.get(&(u, v)) {
            next_creases.insert(edge_key(u, ev));
            next_creases.insert(edge_key(ev, v));
        }
    }

    (next_verts, next_faces, next_creases, next_weights)
}

fn triangulate_ngon(verts: &[Vec3], face: &[usize], out_indices: &mut Vec<u32>) {
    let k = face.len();
    if k < 3 {
        return;
    }
    if k == 3 {
        out_indices.extend_from_slice(&[face[0] as u32, face[1] as u32, face[2] as u32]);
        return;
    }
    if k == 4 {
        let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
        if verts[a].distance_squared(verts[c]) <= verts[b].distance_squared(verts[d]) {
            out_indices.extend_from_slice(&[
                a as u32, b as u32, c as u32, a as u32, c as u32, d as u32,
            ]);
        } else {
            out_indices.extend_from_slice(&[
                a as u32, b as u32, d as u32, b as u32, c as u32, d as u32,
            ]);
        }
        return;
    }

    let mut normal = Vec3::ZERO;
    let mut center = Vec3::ZERO;
    for j in 0..k {
        let p0 = verts[face[j]];
        let p1 = verts[face[(j + 1) % k]];
        center += p0;
        normal += Vec3::new(
            (p0.y - p1.y) * (p0.z + p1.z),
            (p0.z - p1.z) * (p0.x + p1.x),
            (p0.x - p1.x) * (p0.y + p1.y),
        );
    }
    center /= k as f32;
    let nrm = normal.normalize_or_zero();
    if nrm.length_squared() < 0.5 {
        for j in 1..(k - 1) {
            out_indices.extend_from_slice(&[
                face[0] as u32,
                face[j] as u32,
                face[j + 1] as u32,
            ]);
        }
        return;
    }
    let up = if nrm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u_ax = up.cross(nrm).normalize();
    let v_ax = nrm.cross(u_ax);
    let mut poly2d: Vec<Vec2> = face
        .iter()
        .map(|&vi| {
            let rel = verts[vi] - center;
            Vec2::new(rel.dot(u_ax), rel.dot(v_ax))
        })
        .collect();
    let flipped = polygon_signed_area(&poly2d) < 0.0;
    if flipped {
        for p in &mut poly2d {
            p.x = -p.x;
        }
    }
    let tris = triangulate_ear_clip(&poly2d);
    for [a, b, c] in tris {
        if flipped {
            out_indices.extend_from_slice(&[
                face[a] as u32,
                face[c] as u32,
                face[b] as u32,
            ]);
        } else {
            out_indices.extend_from_slice(&[
                face[a] as u32,
                face[b] as u32,
                face[c] as u32,
            ]);
        }
    }
}

fn clean_poly_faces(vlen: usize, faces: &[Vec<u32>]) -> Vec<Vec<usize>> {
    let mut clean = Vec::with_capacity(faces.len());
    for face in faces {
        let mut f = Vec::with_capacity(face.len());
        for &vi in face {
            let idx = vi as usize;
            if idx < vlen && f.last().copied() != Some(idx) {
                f.push(idx);
            }
        }
        if f.len() >= 2 && f[0] == *f.last().unwrap() {
            f.pop();
        }
        if f.len() >= 3 {
            clean.push(f);
        }
    }
    clean
}

pub fn apply_weld_poly(poly: &mut PolyMesh3D, epsilon: f32) {
    let n = poly.positions.len();
    if n == 0 || poly.faces.is_empty() {
        return;
    }
    let inv_eps = 1.0 / epsilon.abs().max(1e-6);
    let mut cell_to_id: HashMap<(i64, i64, i64), usize> = HashMap::with_capacity(n);
    let mut sum_pos: Vec<Vec3> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut old_to_new = vec![0usize; n];
    for (i, &p) in poly.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let id = *cell_to_id.entry(key).or_insert_with(|| {
            let nid = sum_pos.len();
            sum_pos.push(Vec3::ZERO);
            counts.push(0);
            nid
        });
        sum_pos[id] += Vec3::from_array(p);
        counts[id] += 1;
        old_to_new[i] = id;
    }
    let welded_pos: Vec<[f32; 3]> = sum_pos
        .into_iter()
        .zip(counts)
        .map(|(s, c)| (s / c.max(1) as f32).to_array())
        .collect();
    let mut used = vec![u32::MAX; welded_pos.len()];
    let mut compact_pos = Vec::new();
    let mut new_faces = Vec::with_capacity(poly.faces.len());
    for face in &poly.faces {
        let mut nf = Vec::with_capacity(face.len());
        for &vi in face {
            let v = vi as usize;
            if v >= n {
                continue;
            }
            let w = old_to_new[v];
            if nf.last().copied() != Some(w) {
                nf.push(w);
            }
        }
        if nf.len() >= 2 && nf[0] == *nf.last().unwrap() {
            nf.pop();
        }
        if nf.len() < 3 {
            continue;
        }
        let mut out_f = Vec::with_capacity(nf.len());
        for w in nf {
            if used[w] == u32::MAX {
                used[w] = compact_pos.len() as u32;
                compact_pos.push(welded_pos[w]);
            }
            out_f.push(used[w]);
        }
        new_faces.push(out_f);
    }
    let mut new_creases = Vec::new();
    for &[a, b] in &poly.creases {
        if (a as usize) < n && (b as usize) < n {
            let ua = used[old_to_new[a as usize]];
            let ub = used[old_to_new[b as usize]];
            if ua != u32::MAX && ub != u32::MAX && ua != ub {
                new_creases.push([ua, ub]);
            }
        }
    }
    poly.positions = compact_pos;
    poly.faces = new_faces;
    poly.creases = new_creases;
}

pub fn apply_mirror_x_poly(poly: &mut PolyMesh3D, weld_eps: f32) {
    let n = poly.positions.len();
    if n == 0 || poly.faces.is_empty() {
        return;
    }
    let eps = weld_eps.abs().max(1e-6);
    let has_off_plane = poly.positions.iter().any(|p| p[0].abs() > eps);
    let mut mirror_vert = vec![0usize; n];
    for i in 0..n {
        if poly.positions[i][0].abs() <= eps {
            poly.positions[i][0] = 0.0;
            mirror_vert[i] = i;
        } else {
            let mid = poly.positions.len();
            poly.positions.push([-poly.positions[i][0], poly.positions[i][1], poly.positions[i][2]]);
            mirror_vert[i] = mid;
        }
    }
    let mut out_faces = Vec::with_capacity(poly.faces.len() * 2);
    for f in &poly.faces {
        if has_off_plane && f.iter().all(|&vi| mirror_vert.get(vi as usize).copied() == Some(vi as usize)) {
            continue;
        }
        out_faces.push(f.clone());
        let mf: Vec<u32> = f
            .iter()
            .rev()
            .filter_map(|&vi| mirror_vert.get(vi as usize).map(|&m| m as u32))
            .collect();
        if mf.len() >= 3 {
            out_faces.push(mf);
        }
    }
    let orig_creases = poly.creases.clone();
    for [a, b] in orig_creases {
        if let (Some(&ma), Some(&mb)) = (mirror_vert.get(a as usize), mirror_vert.get(b as usize))
            && ma != mb
        {
            poly.creases.push([ma as u32, mb as u32]);
        }
    }
    poly.faces = out_faces;
}

pub fn apply_solidify_poly(poly: &mut PolyMesh3D, thickness: f32, offset: f32) {
    let n = poly.positions.len();
    if n == 0 || poly.faces.is_empty() || thickness.abs() < 1e-6 {
        return;
    }
    let inv_eps = 100_000.0_f32;
    let mut cluster_map: HashMap<(i64, i64, i64), usize> = HashMap::with_capacity(n);
    let mut vert_cluster = vec![0usize; n];
    for (i, &p) in poly.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let cid = *cluster_map.entry(key).or_insert(i);
        vert_cluster[i] = cid;
    }
    let mut cluster_acc = vec![Vec3::ZERO; n];
    let mut dir_edges: HashSet<(usize, usize)> = HashSet::new();
    let clean_faces = clean_poly_faces(n, &poly.faces);
    if clean_faces.is_empty() {
        return;
    }
    for face in &clean_faces {
        let k = face.len();
        let mut fnrm = Vec3::ZERO;
        for j in 0..k {
            let p0 = Vec3::from_array(poly.positions[face[j]]);
            let p1 = Vec3::from_array(poly.positions[face[(j + 1) % k]]);
            fnrm += Vec3::new(
                (p0.y - p1.y) * (p0.z + p1.z),
                (p0.z - p1.z) * (p0.x + p1.x),
                (p0.x - p1.x) * (p0.y + p1.y),
            );
            dir_edges.insert((vert_cluster[face[j]], vert_cluster[face[(j + 1) % k]]));
        }
        for &vi in face {
            cluster_acc[vert_cluster[vi]] += fnrm;
        }
    }
    let mut smooth_nrms = vec![Vec3::Y; n];
    for i in 0..n {
        let s = cluster_acc[vert_cluster[i]];
        if s.length_squared() > 1e-8 {
            smooth_nrms[i] = s.normalize();
        }
    }
    let thick = thickness.abs();
    let off = if thickness < 0.0 && offset.abs() < 1e-6 {
        -1.0
    } else {
        offset.clamp(-1.0, 1.0)
    };
    let d_outer = thick * (0.5 + 0.5 * off);
    let d_inner = thick * (-0.5 + 0.5 * off);
    let mut positions = Vec::with_capacity(n * 2);
    for i in 0..n {
        positions.push((Vec3::from_array(poly.positions[i]) + smooth_nrms[i] * d_outer).to_array());
    }
    for i in 0..n {
        positions.push((Vec3::from_array(poly.positions[i]) + smooth_nrms[i] * d_inner).to_array());
    }
    let inner_off = n as u32;
    let mut faces = Vec::with_capacity(clean_faces.len() * 2 + 16);
    for face in &clean_faces {
        faces.push(face.iter().map(|&v| v as u32).collect());
        faces.push(face.iter().rev().map(|&v| inner_off + v as u32).collect());
    }
    for face in &clean_faces {
        let k = face.len();
        for j in 0..k {
            let u = face[j];
            let v = face[(j + 1) % k];
            let cu = vert_cluster[u];
            let cv = vert_cluster[v];
            if cu == cv || dir_edges.contains(&(cv, cu)) {
                continue;
            }
            faces.push(vec![
                inner_off + u as u32,
                inner_off + v as u32,
                v as u32,
                u as u32,
            ]);
        }
    }
    let mut creases = poly.creases.clone();
    for &[a, b] in &poly.creases {
        creases.push([inner_off + a, inner_off + b]);
    }
    poly.positions = positions;
    poly.faces = faces;
    poly.creases = creases;
}

pub fn subdivide_poly(poly: &mut PolyMesh3D, levels: u32) {
    subdivide_poly_inner(poly, levels, None);
}

pub(crate) fn subdivide_poly_with_weights(
    poly: &mut PolyMesh3D,
    levels: u32,
    weights: &mut Vec<[(usize, f32); 4]>,
) {
    subdivide_poly_inner(poly, levels, Some(weights));
}

fn subdivide_poly_inner(
    poly: &mut PolyMesh3D,
    levels: u32,
    mut opt_weights: Option<&mut Vec<[(usize, f32); 4]>>,
) {
    let steps = levels.clamp(0, 3);
    if steps == 0 || poly.positions.is_empty() || poly.faces.is_empty() {
        return;
    }
    let mut verts: Vec<Vec3> = poly.positions.iter().map(|&p| Vec3::from_array(p)).collect();
    let vlen = verts.len();
    let mut clean_faces = clean_poly_faces(vlen, &poly.faces);
    if clean_faces.is_empty() {
        return;
    }
    let mut crease_set: HashSet<(usize, usize)> = HashSet::new();
    for &[a, b] in &poly.creases {
        let (ua, ub) = (a as usize, b as usize);
        if ua < vlen && ub < vlen && ua != ub {
            crease_set.insert(edge_key(ua, ub));
        }
    }
    let mut w_cur = opt_weights
        .as_ref()
        .filter(|w| w.len() == vlen)
        .map(|w| w.to_vec());
    for _ in 0..steps {
        if clean_faces.len() > 16_000 {
            break;
        }
        let (nv, nf, nc, nw) = catmull_clark_step_ex(&verts, &clean_faces, &crease_set, w_cur.as_deref());
        verts = nv;
        clean_faces = nf;
        crease_set = nc;
        w_cur = nw;
    }
    poly.positions = verts.into_iter().map(|v| v.to_array()).collect();
    poly.faces = clean_faces
        .into_iter()
        .map(|f| f.into_iter().map(|v| v as u32).collect())
        .collect();
    poly.creases = crease_set
        .into_iter()
        .map(|(a, b)| [a as u32, b as u32])
        .collect();
    if let (Some(dst), Some(src)) = (opt_weights.as_deref_mut(), w_cur) {
        *dst = src;
    }
}

pub fn poly_to_raw(poly: &PolyMesh3D, smooth_angle_deg: f32) -> RawMesh3D {
    let verts: Vec<Vec3> = poly.positions.iter().map(|&p| Vec3::from_array(p)).collect();
    let clean_faces = clean_poly_faces(verts.len(), &poly.faces);
    let mut indices = Vec::with_capacity(clean_faces.len() * 6);
    for face in &clean_faces {
        triangulate_ngon(&verts, face, &mut indices);
    }
    let mut mesh = RawMesh3D {
        positions: poly.positions.clone(),
        normals: Vec::new(),
        indices,
    };
    recompute_normals(&mut mesh);
    let eff_angle = poly.crease_angle_deg.unwrap_or(smooth_angle_deg);
    if eff_angle < 179.9 {
        apply_crease_normals(&mut mesh, eff_angle.max(0.0));
    }
    mesh
}

pub fn raw_to_poly_with_quad_pairing(mesh: &RawMesh3D) -> PolyMesh3D {
    let n = mesh.positions.len();
    if n == 0 || mesh.indices.len() < 3 {
        return PolyMesh3D::default();
    }
    let inv_eps = 100_000.0_f32;
    let mut cell_to_id: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(n);
    let mut positions = Vec::new();
    let mut old_to_new = vec![0u32; n];
    for (i, &p) in mesh.positions.iter().enumerate() {
        let key = quantize_pos(p, inv_eps);
        let id = *cell_to_id.entry(key).or_insert_with(|| {
            let nid = positions.len() as u32;
            positions.push(p);
            nid
        });
        old_to_new[i] = id;
    }
    let mut tris = Vec::with_capacity(mesh.indices.len() / 3);
    let mut tri_nrms = Vec::with_capacity(mesh.indices.len() / 3);
    for c in mesh.indices.chunks_exact(3) {
        let (a, b, d) = (
            old_to_new[c[0] as usize],
            old_to_new[c[1] as usize],
            old_to_new[c[2] as usize],
        );
        if a == b || b == d || a == d {
            continue;
        }
        let pa = Vec3::from_array(positions[a as usize]);
        let pb = Vec3::from_array(positions[b as usize]);
        let pd = Vec3::from_array(positions[d as usize]);
        let nrm = (pb - pa).cross(pd - pa).normalize_or_zero();
        if nrm.length_squared() > 0.25 {
            tris.push([a, b, d]);
            tri_nrms.push(nrm);
        }
    }
    let mut edge_to_tris: HashMap<(u32, u32), Vec<(usize, u32)>> = HashMap::new();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        for &(u, v, opp) in &[(a, b, c), (b, c, a), (c, a, b)] {
            let key = (u.min(v), u.max(v));
            edge_to_tris.entry(key).or_default().push((ti, opp));
        }
    }
    let mut used = vec![false; tris.len()];
    let mut faces = Vec::with_capacity(tris.len());
    for ti in 0..tris.len() {
        if used[ti] {
            continue;
        }
        let [a, b, c] = tris[ti];
        let mut best_pair: Option<(usize, [u32; 4], f32)> = None;
        for &(u, v, opp1) in &[(a, b, c), (b, c, a), (c, a, b)] {
            let key = (u.min(v), u.max(v));
            let Some(adj) = edge_to_tris.get(&key) else {
                continue;
            };
            if adj.len() != 2 {
                continue;
            }
            let (tj, opp2) = if adj[0].0 == ti { adj[1] } else { adj[0] };
            if used[tj] {
                continue;
            }
            let dot = tri_nrms[ti].dot(tri_nrms[tj]);
            if dot < 0.72 {
                continue;
            }
            let pu = Vec3::from_array(positions[u as usize]);
            let pv = Vec3::from_array(positions[v as usize]);
            let po1 = Vec3::from_array(positions[opp1 as usize]);
            let po2 = Vec3::from_array(positions[opp2 as usize]);
            let diag1 = pu.distance_squared(pv);
            let diag2 = po1.distance_squared(po2);
            let score = dot * 2.0 + (diag1 / diag2.max(1e-6)).min(diag2 / diag1.max(1e-6));
            if best_pair.as_ref().is_none_or(|b| score > b.2) {
                best_pair = Some((tj, [opp1, u, opp2, v], score));
            }
        }
        used[ti] = true;
        if let Some((tj, quad, _)) = best_pair {
            used[tj] = true;
            faces.push(quad.to_vec());
        } else {
            faces.push(vec![a, b, c]);
        }
    }
    PolyMesh3D {
        positions,
        faces,
        creases: Vec::new(),
        crease_angle_deg: None,
    }
}

pub fn build_subd_poly(
    vertices: &[[f32; 3]],
    faces: &[Vec<u32>],
    subdivisions: u32,
    mirror_x: bool,
    solidify: f32,
    creases: &[[u32; 2]],
    smooth_angle_deg: f32,
) -> PolyMesh3D {
    if vertices.is_empty() || faces.is_empty() {
        return PolyMesh3D::default();
    }
    let mut poly = PolyMesh3D {
        positions: vertices.to_vec(),
        faces: faces.to_vec(),
        creases: creases.to_vec(),
        crease_angle_deg: Some(smooth_angle_deg),
    };
    if mirror_x {
        apply_mirror_x_poly(&mut poly, 1e-4);
    }
    subdivide_poly(&mut poly, subdivisions);
    if solidify.abs() > 1e-5 {
        apply_solidify_poly(&mut poly, solidify, 0.0);
    }
    poly
}

pub fn build_subd_mesh(
    vertices: &[[f32; 3]],
    faces: &[Vec<u32>],
    subdivisions: u32,
    mirror_x: bool,
    solidify: f32,
    creases: &[[u32; 2]],
    smooth_angle_deg: f32,
) -> RawMesh3D {
    let poly = build_subd_poly(
        vertices,
        faces,
        subdivisions,
        mirror_x,
        solidify,
        creases,
        smooth_angle_deg,
    );
    poly_to_raw(&poly, smooth_angle_deg)
}
