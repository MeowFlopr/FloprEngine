use crate::subd::PolyMesh3D;
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;

fn face_normal(positions: &[[f32; 3]], face: &[u32]) -> Vec3 {
    if face.len() < 3 {
        return Vec3::Y;
    }
    let mut acc = Vec3::ZERO;
    let p0 = Vec3::from_array(positions[face[0] as usize]);
    for i in 1..(face.len() - 1) {
        let p1 = Vec3::from_array(positions[face[i] as usize]);
        let p2 = Vec3::from_array(positions[face[i + 1] as usize]);
        acc += (p1 - p0).cross(p2 - p0);
    }
    acc.normalize_or_zero()
}

pub fn apply_bevel_poly(poly: &mut PolyMesh3D, width: f32, segments: u32, angle_deg: f32) {
    let w = width.abs();
    if w <= 1e-6 || poly.positions.is_empty() || poly.faces.is_empty() {
        return;
    }
    let segs = segments.clamp(1, 3) as usize;
    let cos_thresh = angle_deg.clamp(1.0, 179.0).to_radians().cos();
    let n_verts = poly.positions.len();

    let face_nrms: Vec<Vec3> = poly
        .faces
        .iter()
        .map(|f| face_normal(&poly.positions, f))
        .collect();

    let explicit_creases: HashSet<(u32, u32)> = poly
        .creases
        .iter()
        .map(|&[a, b]| (a.min(b), a.max(b)))
        .collect();

    let mut half_edge_to_face: HashMap<(u32, u32), (usize, usize)> = HashMap::new();
    let mut edge_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let mut vert_min_edge = vec![f32::INFINITY; n_verts];
    let mut vert_faces: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_verts];

    for (fi, face) in poly.faces.iter().enumerate() {
        let m = face.len();
        if m < 3 {
            continue;
        }
        for ci in 0..m {
            let u = face[ci];
            let v = face[(ci + 1) % m];
            if u == v || u as usize >= n_verts || v as usize >= n_verts {
                continue;
            }
            let len = Vec3::from_array(poly.positions[u as usize])
                .distance(Vec3::from_array(poly.positions[v as usize]));
            vert_min_edge[u as usize] = vert_min_edge[u as usize].min(len);
            vert_min_edge[v as usize] = vert_min_edge[v as usize].min(len);
            half_edge_to_face.insert((u, v), (fi, ci));
            edge_faces.entry((u.min(v), u.max(v))).or_default().push(fi);
            vert_faces[u as usize].push((fi, ci));
        }
    }

    let mut sharp_edges: HashSet<(u32, u32)> = HashSet::new();
    for (&ekey, flist) in &edge_faces {
        if flist.len() != 2 {
            continue;
        }
        let is_crease = explicit_creases.contains(&ekey)
            || face_nrms[flist[0]].dot(face_nrms[flist[1]]) < cos_thresh;
        if is_crease {
            sharp_edges.insert(ekey);
        }
    }
    if sharp_edges.is_empty() {
        return;
    }

    let mut new_positions: Vec<[f32; 3]> = Vec::with_capacity(n_verts * 2);
    let mut face_corner_vid: Vec<Vec<u32>> = poly
        .faces
        .iter()
        .map(|f| vec![u32::MAX; f.len()])
        .collect();

    struct CornerSectorInfo {
        sector_vids: Vec<u32>,
    }
    let mut corner_loops: Vec<(usize, CornerSectorInfo)> = Vec::new();
    let mut face_to_sector: HashMap<(usize, usize), usize> = HashMap::new();

    for vi in 0..n_verts {
        let v = vi as u32;
        let inc = &vert_faces[vi];
        if inc.is_empty() {
            continue;
        }
        let max_w = (vert_min_edge[vi] * 0.34).max(1e-5);
        let eff_w = w.min(max_w);

        let mut touches_sharp = false;
        for &(fi, ci) in inc {
            let face = &poly.faces[fi];
            let m = face.len();
            let next_v = face[(ci + 1) % m];
            let prev_v = face[(ci + m - 1) % m];
            if sharp_edges.contains(&(v.min(next_v), v.max(next_v)))
                || sharp_edges.contains(&(v.min(prev_v), v.max(prev_v)))
            {
                touches_sharp = true;
                break;
            }
        }

        if !touches_sharp {
            let vid = new_positions.len() as u32;
            new_positions.push(poly.positions[vi]);
            for &(fi, ci) in inc {
                face_corner_vid[fi][ci] = vid;
            }
            continue;
        }

        let mut ordered: Vec<(usize, usize)> = Vec::with_capacity(inc.len());
        let mut cur = inc[0];
        let mut closed_fan = true;
        for _ in 0..inc.len() {
            ordered.push(cur);
            let (fi, ci) = cur;
            let face = &poly.faces[fi];
            let m = face.len();
            let prev_v = face[(ci + m - 1) % m];
            let Some(&(nfi, _)) = half_edge_to_face.get(&(v, prev_v)) else {
                closed_fan = false;
                break;
            };
            let Some(nci) = poly.faces[nfi].iter().position(|&x| x == v) else {
                closed_fan = false;
                break;
            };
            cur = (nfi, nci);
            if cur == ordered[0] {
                break;
            }
        }

        if !closed_fan || ordered.len() != inc.len() {
            let vid = new_positions.len() as u32;
            new_positions.push(poly.positions[vi]);
            for &(fi, ci) in inc {
                face_corner_vid[fi][ci] = vid;
            }
            continue;
        }

        let fan_len = ordered.len();
        let mut split_at = vec![false; fan_len];
        for i in 0..fan_len {
            let (fi, ci) = ordered[i];
            let face = &poly.faces[fi];
            let m = face.len();
            let prev_v = face[(ci + m - 1) % m];
            let ekey = (v.min(prev_v), v.max(prev_v));
            split_at[i] = sharp_edges.contains(&ekey);
        }

        let sharp_count = split_at.iter().filter(|&&b| b).count();
        if sharp_count < 2 {
            let vid = new_positions.len() as u32;
            new_positions.push(poly.positions[vi]);
            for &(fi, ci) in inc {
                face_corner_vid[fi][ci] = vid;
            }
            continue;
        }

        let first_split = split_at.iter().position(|&b| b).unwrap_or(0);
        let mut sectors: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut cur_sec = Vec::new();
        for step in 0..fan_len {
            let idx = (first_split + step) % fan_len;
            if step > 0 && split_at[idx] {
                sectors.push(std::mem::take(&mut cur_sec));
            }
            cur_sec.push(ordered[idx]);
        }
        if !cur_sec.is_empty() {
            sectors.push(cur_sec);
        }

        let pv = Vec3::from_array(poly.positions[vi]);
        let mut sector_vids = Vec::with_capacity(sectors.len());
        for (si, sec) in sectors.iter().enumerate() {
            let &(fi_first, ci_first) = sec.first().unwrap();
            let &(fi_last, ci_last) = sec.last().unwrap();
            let f_first = &poly.faces[fi_first];
            let f_last = &poly.faces[fi_last];
            let prev_v = f_first[(ci_first + f_first.len() - 1) % f_first.len()];
            let next_v = f_last[(ci_last + 1) % f_last.len()];

            let n_sec = sec
                .iter()
                .fold(Vec3::ZERO, |acc, &(fi, _)| acc + face_nrms[fi])
                .normalize_or_zero();

            let e_in_dir = (pv - Vec3::from_array(poly.positions[prev_v as usize])).normalize_or_zero();
            let e_out_dir = (Vec3::from_array(poly.positions[next_v as usize]) - pv).normalize_or_zero();

            let in_first = face_nrms[fi_first].cross(e_in_dir).normalize_or_zero();
            let in_last = face_nrms[fi_last].cross(e_out_dir).normalize_or_zero();

            let t1 = (in_first - n_sec * n_sec.dot(in_first)).normalize_or_zero();
            let t2 = (in_last - n_sec * n_sec.dot(in_last)).normalize_or_zero();
            let sum_t = t1 + t2;
            let mut offset = if sum_t.length_squared() > 1e-6 {
                let denom = (1.0 + t1.dot(t2)).max(0.45);
                sum_t * (eff_w / denom)
            } else {
                in_first * eff_w
            };
            if offset.length() > eff_w * 1.75 {
                offset = offset.normalize() * (eff_w * 1.75);
            }

            let vid = new_positions.len() as u32;
            new_positions.push((pv + offset).to_array());
            sector_vids.push(vid);
            for &(fi, ci) in sec {
                face_corner_vid[fi][ci] = vid;
                face_to_sector.insert((fi, vi), si);
            }
        }

        if sectors.len() >= 3 {
            corner_loops.push((vi, CornerSectorInfo { sector_vids }));
        }
    }

    let mut new_faces: Vec<Vec<u32>> = Vec::with_capacity(poly.faces.len() + sharp_edges.len() * segs);
    for (fi, face) in poly.faces.iter().enumerate() {
        let mapped: Vec<u32> = (0..face.len()).map(|ci| face_corner_vid[fi][ci]).collect();
        if mapped.iter().all(|&id| id != u32::MAX) {
            new_faces.push(mapped);
        }
    }

    let mut edge_mid_verts: HashMap<(u32, u32, u32), Vec<u32>> = HashMap::new();

    for &(u, v) in &sharp_edges {
        let Some(&(fa, cia)) = half_edge_to_face.get(&(u, v)) else {
            continue;
        };
        let Some(&(fb, cib)) = half_edge_to_face.get(&(v, u)) else {
            continue;
        };
        let ma = poly.faces[fa].len();
        let mb = poly.faces[fb].len();
        let ua = face_corner_vid[fa][cia];
        let va = face_corner_vid[fa][(cia + 1) % ma];
        let vb = face_corner_vid[fb][cib];
        let ub = face_corner_vid[fb][(cib + 1) % mb];
        if ua == u32::MAX || va == u32::MAX || ub == u32::MAX || vb == u32::MAX {
            continue;
        }
        if ua == ub || va == vb {
            continue;
        }

        if segs == 1 {
            new_faces.push(vec![ua, ub, vb, va]);
            continue;
        }

        let na = face_nrms[fa];
        let nb = face_nrms[fb];
        let n_edge = (na + nb).normalize_or_zero();
        let cos_theta = na.dot(nb).clamp(-0.99, 0.99);
        let sin_half = ((1.0 - cos_theta) * 0.5).max(0.0).sqrt();
        let cos_half = ((1.0 + cos_theta) * 0.5).max(0.0).sqrt();

        let p_ua = Vec3::from_array(new_positions[ua as usize]);
        let p_ub = Vec3::from_array(new_positions[ub as usize]);
        let p_va = Vec3::from_array(new_positions[va as usize]);
        let p_vb = Vec3::from_array(new_positions[vb as usize]);

        let sag_u = if sin_half > 1e-4 {
            (p_ua.distance(p_ub) * 0.5) * (1.0 - cos_half) / sin_half
        } else {
            0.0
        };
        let sag_v = if sin_half > 1e-4 {
            (p_va.distance(p_vb) * 0.5) * (1.0 - cos_half) / sin_half
        } else {
            0.0
        };

        let mut col_u = Vec::with_capacity(segs + 1);
        let mut col_v = Vec::with_capacity(segs + 1);
        col_u.push(ua);
        col_v.push(va);
        for s in 1..segs {
            let t = s as f32 / segs as f32;
            let arc_h = (t * PI).sin();
            let pu = p_ua.lerp(p_ub, t) + n_edge * (sag_u * arc_h);
            let pv = p_va.lerp(p_vb, t) + n_edge * (sag_v * arc_h);
            let mid_u = new_positions.len() as u32;
            new_positions.push(pu.to_array());
            let mid_v = new_positions.len() as u32;
            new_positions.push(pv.to_array());
            col_u.push(mid_u);
            col_v.push(mid_v);
        }
        col_u.push(ub);
        col_v.push(vb);

        edge_mid_verts.insert((u, ua, ub), col_u[1..segs].to_vec());
        let mut rev_v = col_v[1..segs].to_vec();
        rev_v.reverse();
        edge_mid_verts.insert((v, vb, va), rev_v);

        for s in 0..segs {
            new_faces.push(vec![col_u[s], col_u[s + 1], col_v[s + 1], col_v[s]]);
        }
    }

    for (vi, info) in corner_loops {
        let k = info.sector_vids.len();
        if k < 3 {
            continue;
        }
        if segs == 1 {
            new_faces.push(info.sector_vids);
            continue;
        }
        let mut loop_ids = Vec::with_capacity(k * segs);
        for i in 0..k {
            let a = info.sector_vids[i];
            let b = info.sector_vids[(i + 1) % k];
            loop_ids.push(a);
            if let Some(mids) = edge_mid_verts.get(&(vi as u32, a, b)) {
                loop_ids.extend_from_slice(mids);
            } else if let Some(mids) = edge_mid_verts.get(&(vi as u32, b, a)) {
                for &m in mids.iter().rev() {
                    loop_ids.push(m);
                }
            }
        }
        let mut center = Vec3::ZERO;
        for &vid in &loop_ids {
            center += Vec3::from_array(new_positions[vid as usize]);
        }
        center /= loop_ids.len() as f32;
        let orig = Vec3::from_array(poly.positions[vi]);
        let rad = loop_ids
            .iter()
            .map(|&vid| Vec3::from_array(new_positions[vid as usize]).distance(center))
            .sum::<f32>()
            / loop_ids.len() as f32;
        let out_dir = (center - orig).normalize_or_zero();
        let center_pos = if out_dir.length_squared() > 0.25 {
            center + out_dir * (rad * 0.22)
        } else {
            center
        };
        let cid = new_positions.len() as u32;
        new_positions.push(center_pos.to_array());
        let ln = loop_ids.len();
        for i in 0..ln {
            new_faces.push(vec![loop_ids[i], loop_ids[(i + 1) % ln], cid]);
        }
    }

    poly.positions = new_positions;
    poly.faces = new_faces;
    poly.creases.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subd::{build_subd_poly, poly_to_raw};
    use crate::surface_nets::signed_volume;

    #[test]
    fn bevel_modifier_produces_watertight_positive_volume_chamfer_and_fillet() {
        let verts = vec![
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, 0.5, 0.5],
            [-0.5, 0.5, 0.5],
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
        ];
        let faces = vec![
            vec![0, 1, 2, 3],
            vec![1, 5, 6, 2],
            vec![5, 4, 7, 6],
            vec![4, 0, 3, 7],
            vec![3, 2, 6, 7],
            vec![4, 5, 1, 0],
        ];
        for segs in [1, 2, 3] {
            let mut poly = build_subd_poly(&verts, &faces, 0, false, 0.0, &[], 45.0);
            apply_bevel_poly(&mut poly, 0.08, segs, 45.0);
            let mut smooth_poly = poly.clone();
            smooth_poly.crease_angle_deg = Some(180.0);
            let smooth_raw = poly_to_raw(&smooth_poly, 180.0);
            assert_eq!(
                crate::boundary_edge_count(&smooth_raw.indices),
                0,
                "bevel segments={segs} left boundary edges"
            );
            let creased_raw = poly_to_raw(&poly, 30.0);
            let vol = signed_volume(&creased_raw);
            assert!(vol > 0.80 && vol < 1.0, "unexpected volume {vol} for segs={segs}");
        }
    }
}
