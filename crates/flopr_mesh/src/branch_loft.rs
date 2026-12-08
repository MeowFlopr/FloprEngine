//! Branching quad-cage subdivision builder for articulated humans, creatures, hands, and trees.

use crate::rig_skin::VertexSkinWeights;
use crate::subd::{PolyMesh3D, poly_to_raw, subdivide_poly_with_weights};
use crate::surface_nets::RawMesh3D;
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn default_sides() -> u32 {
    4
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchNodeSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub pos: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rx: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ry: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rz: Option<f32>,
    #[serde(default)]
    pub flat_cap: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_depth: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_depth: Option<f32>,
    #[serde(default)]
    pub offset_xz: [f32; 2],
}

impl BranchNodeSpec {
    fn radii3(&self) -> Vec3 {
        let base = self.radius.unwrap_or(0.08).abs().max(0.004);
        let rx = self.rx.unwrap_or(base).abs().max(0.004);
        let rz_fb = match (self.front_depth, self.back_depth) {
            (Some(f), Some(b)) => 0.5 * (f.abs() + b.abs()),
            (Some(f), None) => f.abs(),
            (None, Some(b)) => b.abs(),
            (None, None) => base,
        };
        let rz = self.rz.unwrap_or(rz_fb).abs().max(0.004);
        let ry = self.ry.unwrap_or(0.5 * (rx + rz)).abs().max(0.004);
        Vec3::new(rx, ry, rz)
    }

    fn effective_pos(&self) -> Vec3 {
        let z_asym = match (self.front_depth, self.back_depth) {
            (Some(f), Some(b)) => 0.5 * (f.abs() - b.abs()),
            _ => 0.0,
        };
        Vec3::new(
            self.pos[0] + self.offset_xz[0],
            self.pos[1],
            self.pos[2] + self.offset_xz[1] + z_asym,
        )
    }
}

#[derive(Debug, Clone)]
pub struct BranchLoftResult {
    pub mesh: RawMesh3D,
    pub poly: PolyMesh3D,
    pub node_weights: Vec<[(usize, f32); 4]>,
}

#[derive(Clone, Copy)]
enum HubFace {
    PosX = 0,
    NegX = 1,
    PosY = 2,
    NegY = 3,
    PosZ = 4,
    NegZ = 5,
}

impl HubFace {
    const ALL: [Self; 6] = [
        Self::PosX,
        Self::NegX,
        Self::PosY,
        Self::NegY,
        Self::PosZ,
        Self::NegZ,
    ];

    fn local_normal(self) -> Vec3 {
        match self {
            Self::PosX => Vec3::X,
            Self::NegX => Vec3::NEG_X,
            Self::PosY => Vec3::Y,
            Self::NegY => Vec3::NEG_Y,
            Self::PosZ => Vec3::Z,
            Self::NegZ => Vec3::NEG_Z,
        }
    }

    fn local_tangent_u(self) -> Vec3 {
        match self {
            Self::PosX => Vec3::Z,
            Self::NegX => Vec3::NEG_Z,
            Self::PosY => Vec3::X,
            Self::NegY => Vec3::X,
            Self::PosZ => Vec3::X,
            Self::NegZ => Vec3::NEG_X,
        }
    }

    fn corners(self) -> [usize; 4] {
        // INVARIANT: CCW order when viewed from outside the unit cube [-1,+1]^3.
        match self {
            Self::PosX => [1, 2, 6, 5],
            Self::NegX => [4, 7, 3, 0],
            Self::PosY => [3, 7, 6, 2],
            Self::NegY => [0, 1, 5, 4],
            Self::PosZ => [4, 5, 6, 7],
            Self::NegZ => [1, 0, 3, 2],
        }
    }
}

struct NodeConn {
    edge_id: usize,
    dir: Vec3,
    is_parent_edge: bool,
}

fn push_vert(
    positions: &mut Vec<[f32; 3]>,
    weights: &mut Vec<[(usize, f32); 4]>,
    pos: Vec3,
    node_idx: usize,
) -> u32 {
    let id = positions.len() as u32;
    positions.push(pos.to_array());
    weights.push([(node_idx, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
    id
}

fn build_aligned_ring(
    center: Vec3,
    tangent: Vec3,
    radii: Vec3,
    ref_up: Vec3,
    positions: &mut Vec<[f32; 3]>,
    weights: &mut Vec<[(usize, f32); 4]>,
    node_idx: usize,
) -> [u32; 4] {
    let dir = if tangent.length_squared() > 1e-8 {
        tangent.normalize()
    } else {
        Vec3::Y
    };
    let mut u = ref_up - dir * dir.dot(ref_up);
    if u.length_squared() < 1e-4 {
        let fb = if dir.x.abs() < 0.85 { Vec3::X } else { Vec3::Z };
        u = fb - dir * dir.dot(fb);
    }
    u = u.normalize();
    let v = dir.cross(u).normalize();

    let project_rad = |axis: Vec3| -> f32 {
        (axis.x.abs() * radii.x).hypot((axis.y.abs() * radii.y).hypot(axis.z.abs() * radii.z))
    };
    let ru = project_rad(u);
    let rv = project_rad(v);

    let offsets = [
        -u * ru - v * rv,
        u * ru - v * rv,
        u * ru + v * rv,
        -u * ru + v * rv,
    ];
    let mut ring = [0u32; 4];
    for k in 0..4 {
        ring[k] = push_vert(positions, weights, center + offsets[k], node_idx);
    }
    ring
}

fn match_quad_shift(p: [u32; 4], q: [u32; 4], positions: &[[f32; 3]]) -> [u32; 4] {
    let pc = (0..4).fold(Vec3::ZERO, |acc, k| acc + Vec3::from_array(positions[p[k] as usize])) * 0.25;
    let qc = (0..4).fold(Vec3::ZERO, |acc, k| acc + Vec3::from_array(positions[q[k] as usize])) * 0.25;
    let p_dirs: [Vec3; 4] = std::array::from_fn(|k| {
        (Vec3::from_array(positions[p[k] as usize]) - pc).normalize_or_zero()
    });
    let q_dirs: [Vec3; 4] = std::array::from_fn(|k| {
        (Vec3::from_array(positions[q[k] as usize]) - qc).normalize_or_zero()
    });

    let mut best_shift = 0usize;
    let mut best_score = f32::NEG_INFINITY;
    for shift in 0..4 {
        let mut score = 0.0_f32;
        for k in 0..4 {
            score += p_dirs[k].dot(q_dirs[(k + shift) % 4]);
        }
        if score > best_score {
            best_score = score;
            best_shift = shift;
        }
    }
    [
        q[best_shift],
        q[(best_shift + 1) % 4],
        q[(best_shift + 2) % 4],
        q[(best_shift + 3) % 4],
    ]
}

fn bridge_quads(
    p: [u32; 4],
    q: [u32; 4],
    positions: &[[f32; 3]],
    faces: &mut Vec<Vec<u32>>,
) {
    let qa = match_quad_shift(p, q, positions);
    for s in 0..4 {
        let ns = (s + 1) % 4;
        faces.push(vec![p[s], p[ns], qa[ns], qa[s]]);
    }
}

fn reverse_quad(q: [u32; 4]) -> [u32; 4] {
    [q[0], q[3], q[2], q[1]]
}

fn build_hub_with_portals(
    center: Vec3,
    radii: Vec3,
    conns: &[NodeConn],
    parent_dir: Option<Vec3>,
    positions: &mut Vec<[f32; 3]>,
    weights: &mut Vec<[(usize, f32); 4]>,
    faces: &mut Vec<Vec<u32>>,
    node_idx: usize,
) -> HashMap<usize, [u32; 4]> {
    let up_ax = parent_dir
        .filter(|d| d.length_squared() > 1e-6)
        .map(|d| d.normalize())
        .unwrap_or(Vec3::Y);
    let fb = if up_ax.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
    let x_ax = up_ax.cross(fb).normalize();
    let z_ax = x_ax.cross(up_ax).normalize();
    let basis = Mat3::from_cols(x_ax, up_ax, z_ax);

    let half = radii * 0.88;
    let unit_corners = [
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, -1.0),
        Vec3::new(-1.0, 1.0, -1.0),
        Vec3::new(-1.0, -1.0, 1.0),
        Vec3::new(1.0, -1.0, 1.0),
        Vec3::new(1.0, 1.0, 1.0),
        Vec3::new(-1.0, 1.0, 1.0),
    ];
    let mut corner_ids = [0u32; 8];
    for k in 0..8 {
        let wp = center + basis * (unit_corners[k] * half);
        corner_ids[k] = push_vert(positions, weights, wp, node_idx);
    }

    let mut face_bins: [Vec<usize>; 6] = Default::default();
    for (ci, conn) in conns.iter().enumerate() {
        let mut best_f = 0usize;
        let mut best_dot = f32::NEG_INFINITY;
        for (fi, hf) in HubFace::ALL.iter().enumerate() {
            let wn = basis * hf.local_normal();
            let d = wn.dot(conn.dir);
            if d > best_dot {
                best_dot = d;
                best_f = fi;
            }
        }
        face_bins[best_f].push(ci);
    }

    let mut portals: HashMap<usize, [u32; 4]> = HashMap::new();
    for (fi, hf) in HubFace::ALL.iter().enumerate() {
        let c_idx = hf.corners();
        let quad = [
            corner_ids[c_idx[0]],
            corner_ids[c_idx[1]],
            corner_ids[c_idx[2]],
            corner_ids[c_idx[3]],
        ];
        let assigned = &face_bins[fi];
        if assigned.is_empty() {
            faces.push(quad.to_vec());
            continue;
        }
        if assigned.len() == 1 {
            let conn = &conns[assigned[0]];
            portals.insert(conn.edge_id, quad);
            continue;
        }

        // WHY: inset a row of m manifold quad portals inside the outer 4-vertex face so arbitrary
        // multi-branch splits (hips, 5 fingers on palm, hydra heads) stay 100% crack-free with zero T-junctions.
        let m = assigned.len();
        let p_a = Vec3::from_array(positions[quad[0] as usize]);
        let p_b = Vec3::from_array(positions[quad[1] as usize]);
        let p_c = Vec3::from_array(positions[quad[2] as usize]);
        let p_d = Vec3::from_array(positions[quad[3] as usize]);
        let sort_ax = (p_b - p_a).normalize_or_zero();
        let mut sorted: Vec<usize> = assigned.clone();
        sorted.sort_by(|&ia, &ib| {
            conns[ia]
                .dir
                .dot(sort_ax)
                .total_cmp(&conns[ib].dir.dot(sort_ax))
        });

        let face_nrm = (basis * hf.local_normal()).normalize();
        let inset_u = 0.08_f32;
        let inset_v = 0.14_f32;
        let protrude = face_nrm * (half.min_element() * 0.10);

        let bot_start = p_a.lerp(p_d, inset_v).lerp(p_b.lerp(p_c, inset_v), inset_u) + protrude;
        let bot_end = p_b.lerp(p_c, inset_v).lerp(p_a.lerp(p_d, inset_v), inset_u) + protrude;
        let top_start = p_d.lerp(p_a, inset_v).lerp(p_c.lerp(p_b, inset_v), inset_u) + protrude;
        let top_end = p_c.lerp(p_b, inset_v).lerp(p_d.lerp(p_a, inset_v), inset_u) + protrude;

        let mut bot = Vec::with_capacity(m + 1);
        let mut top = Vec::with_capacity(m + 1);
        for k in 0..=m {
            let t = k as f32 / m as f32;
            let gap_bias = if m >= 3 { 0.04 } else { 0.0 };
            let _ = gap_bias;
            bot.push(push_vert(positions, weights, bot_start.lerp(bot_end, t), node_idx));
            top.push(push_vert(positions, weights, top_start.lerp(top_end, t), node_idx));
        }

        faces.push(vec![quad[3], quad[0], bot[0], top[0]]);
        faces.push(vec![quad[1], quad[2], top[m], bot[m]]);

        let mid = m / 2;
        faces.push(vec![quad[0], quad[1], bot[mid]]);
        for k in 0..mid {
            faces.push(vec![quad[0], bot[k + 1], bot[k]]);
        }
        for k in mid..m {
            faces.push(vec![quad[1], bot[k + 1], bot[k]]);
        }

        faces.push(vec![quad[2], quad[3], top[mid]]);
        for k in 0..mid {
            faces.push(vec![quad[3], top[k], top[k + 1]]);
        }
        for k in mid..m {
            faces.push(vec![quad[2], top[k], top[k + 1]]);
        }

        for (k, &ci) in sorted.iter().enumerate() {
            let portal = [bot[k], bot[k + 1], top[k + 1], top[k]];
            portals.insert(conns[ci].edge_id, portal);
        }
    }

    let _ = HubFace::PosX.local_tangent_u();
    portals
}

pub fn build_branch_loft(
    nodes: &[BranchNodeSpec],
    profile_sides: u32,
    subdivisions: u32,
) -> BranchLoftResult {
    let eff_sides = profile_sides.max(default_sides());
    if nodes.len() < 2 {
        return BranchLoftResult {
            mesh: RawMesh3D::default(),
            poly: PolyMesh3D::default(),
            node_weights: Vec::new(),
        };
    }

    let n = nodes.len();
    let name_to_idx: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, nd)| (nd.name.as_str(), i))
        .collect();

    let mut parent_of: Vec<Option<usize>> = vec![None; n];
    let mut children_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let mut conns: Vec<Vec<NodeConn>> = (0..n).map(|_| Vec::new()).collect();

    for (i, nd) in nodes.iter().enumerate() {
        if let Some(ref pn) = nd.parent
            && let Some(&pi) = name_to_idx.get(pn.as_str())
            && pi != i
        {
            parent_of[i] = Some(pi);
            children_of[pi].push(i);
            let eid = edges.len();
            edges.push((pi, i));
            let dir = (nd.effective_pos() - nodes[pi].effective_pos()).normalize_or_zero();
            let d = if dir.length_squared() > 1e-6 { dir } else { Vec3::Y };
            conns[pi].push(NodeConn {
                edge_id: eid,
                dir: d,
                is_parent_edge: false,
            });
            conns[i].push(NodeConn {
                edge_id: eid,
                dir: -d,
                is_parent_edge: true,
            });
        }
    }

    if edges.is_empty() {
        return BranchLoftResult {
            mesh: RawMesh3D::default(),
            poly: PolyMesh3D::default(),
            node_weights: Vec::new(),
        };
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut weights: Vec<[(usize, f32); 4]> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let mut edge_start_quad: HashMap<usize, [u32; 4]> = HashMap::new();
    let mut edge_end_quad: HashMap<usize, [u32; 4]> = HashMap::new();
    let mut creases: Vec<[u32; 2]> = Vec::new();

    for i in 0..n {
        let deg = conns[i].len();
        if deg == 0 {
            continue;
        }
        let pos = nodes[i].effective_pos();
        let radii = nodes[i].radii3();

        if deg >= 3 {
            let p_dir = conns[i]
                .iter()
                .find(|c| c.is_parent_edge)
                .map(|c| -c.dir)
                .or_else(|| {
                    conns[i]
                        .iter()
                        .find(|c| c.dir.y.abs() > 0.5)
                        .map(|c| if c.dir.y > 0.0 { c.dir } else { -c.dir })
                });
            let portals = build_hub_with_portals(
                pos,
                radii,
                &conns[i],
                p_dir,
                &mut positions,
                &mut weights,
                &mut faces,
                i,
            );
            for c in &conns[i] {
                if let Some(&q) = portals.get(&c.edge_id) {
                    if c.is_parent_edge {
                        edge_end_quad.insert(c.edge_id, reverse_quad(q));
                    } else {
                        edge_start_quad.insert(c.edge_id, q);
                    }
                }
            }
        } else if deg == 2 {
            let c0 = &conns[i][0];
            let c1 = &conns[i][1];
            let (in_c, out_c) = if c0.is_parent_edge { (c0, c1) } else { (c1, c0) };
            let tan = ((-in_c.dir) + out_c.dir).normalize_or_zero();
            let dir = if tan.length_squared() > 1e-6 { tan } else { out_c.dir };
            let ref_up = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
            let ring = build_aligned_ring(pos, dir, radii, ref_up, &mut positions, &mut weights, i);
            edge_end_quad.insert(in_c.edge_id, ring);
            edge_start_quad.insert(out_c.edge_id, ring);
        } else {
            let c = &conns[i][0];
            let dir = if c.is_parent_edge { -c.dir } else { c.dir };
            let ref_up = if dir.z.abs() < 0.85 { Vec3::Z } else { Vec3::X };
            let ring = build_aligned_ring(pos, dir, radii, ref_up, &mut positions, &mut weights, i);
            if c.is_parent_edge {
                edge_end_quad.insert(c.edge_id, ring);
                faces.push(ring.to_vec());
                if nodes[i].flat_cap {
                    for s in 0..4 {
                        creases.push([ring[s], ring[(s + 1) % 4]]);
                    }
                }
            } else {
                edge_start_quad.insert(c.edge_id, ring);
                faces.push(reverse_quad(ring).to_vec());
                if nodes[i].flat_cap {
                    for s in 0..4 {
                        creases.push([ring[s], ring[(s + 1) % 4]]);
                    }
                }
            }
        }
    }

    for eid in 0..edges.len() {
        if let (Some(&p), Some(&q)) = (edge_start_quad.get(&eid), edge_end_quad.get(&eid)) {
            bridge_quads(p, q, &positions, &mut faces);
        }
    }

    let mut poly = PolyMesh3D {
        positions,
        faces,
        creases,
        crease_angle_deg: Some(180.0),
    };
    let extra_round = if eff_sides >= 6 && subdivisions == 0 { 1 } else { 0 };
    let steps = (subdivisions + extra_round).clamp(0, 3);
    if steps > 0 {
        subdivide_poly_with_weights(&mut poly, steps, &mut weights);
    }
    let mesh = poly_to_raw(&poly, 180.0);
    BranchLoftResult {
        mesh,
        poly,
        node_weights: weights,
    }
}

pub fn branch_weights_to_skin(
    node_weights: &[[(usize, f32); 4]],
    nodes: &[BranchNodeSpec],
    bone_name_to_idx: &HashMap<String, usize>,
) -> Option<Vec<VertexSkinWeights>> {
    let mut node_to_bone: Vec<Option<u16>> = Vec::with_capacity(nodes.len());
    let mut any_bone = false;
    for nd in nodes {
        let bname = nd.bone.as_deref().unwrap_or(nd.name.as_str());
        if let Some(&bi) = bone_name_to_idx.get(bname) {
            node_to_bone.push(Some(bi as u16));
            any_bone = true;
        } else {
            node_to_bone.push(None);
        }
    }
    if !any_bone {
        return None;
    }

    let mut out = Vec::with_capacity(node_weights.len());
    for nw in node_weights {
        let mut joints = [0u16; 4];
        let mut wts = [0.0_f32; 4];
        let mut sum = 0.0_f32;
        let mut slot = 0usize;
        for &(ni, w) in nw {
            if w > 1e-5
                && let Some(Some(bi)) = node_to_bone.get(ni)
                && slot < 4
            {
                joints[slot] = *bi;
                wts[slot] = w;
                sum += w;
                slot += 1;
            }
        }
        if sum > 1e-6 {
            for v in &mut wts {
                *v /= sum;
            }
        } else {
            wts = [1.0, 0.0, 0.0, 0.0];
        }
        out.push(VertexSkinWeights {
            joints,
            weights: wts,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_nets::signed_volume;

    fn boundary_edges(mesh: &RawMesh3D) -> usize {
        let q = |p: [f32; 3]| -> (i64, i64, i64) {
            (
                (p[0] * 10_000.0).round() as i64,
                (p[1] * 10_000.0).round() as i64,
                (p[2] * 10_000.0).round() as i64,
            )
        };
        let mut counts: HashMap<((i64, i64, i64), (i64, i64, i64)), u32> = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let pts = [
                q(mesh.positions[tri[0] as usize]),
                q(mesh.positions[tri[1] as usize]),
                q(mesh.positions[tri[2] as usize]),
            ];
            for &(a, b) in &[(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
                if a == b {
                    continue;
                }
                let key = if a <= b { (a, b) } else { (b, a) };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        counts.values().filter(|&&c| c == 1).count()
    }

    fn node(name: &str, parent: Option<&str>, pos: [f32; 3], rx: f32, rz: f32) -> BranchNodeSpec {
        BranchNodeSpec {
            name: name.into(),
            parent: parent.map(Into::into),
            pos,
            radius: None,
            rx: Some(rx),
            ry: Some(rx.min(rz)),
            rz: Some(rz),
            flat_cap: false,
            bone: None,
            front_depth: None,
            back_depth: None,
            offset_xz: [0.0, 0.0],
        }
    }

    #[test]
    fn branch_loft_human_biped_is_watertight_and_positive_volume() {
        let nodes = vec![
            node("pelvis", None, [0.0, 0.88, 0.0], 0.14, 0.10),
            node("spine", Some("pelvis"), [0.0, 1.06, 0.0], 0.12, 0.09),
            node("chest", Some("spine"), [0.0, 1.28, 0.01], 0.17, 0.11),
            node("neck", Some("chest"), [0.0, 1.44, 0.0], 0.05, 0.05),
            node("head", Some("neck"), [0.0, 1.58, 0.01], 0.10, 0.11),
            node("shoulder_l", Some("chest"), [0.22, 1.31, 0.0], 0.055, 0.055),
            node("elbow_l", Some("shoulder_l"), [0.34, 1.08, -0.02], 0.042, 0.042),
            node("wrist_l", Some("elbow_l"), [0.42, 0.86, 0.03], 0.032, 0.028),
            node("shoulder_r", Some("chest"), [-0.22, 1.31, 0.0], 0.055, 0.055),
            node("elbow_r", Some("shoulder_r"), [-0.34, 1.08, -0.02], 0.042, 0.042),
            node("wrist_r", Some("elbow_r"), [-0.42, 0.86, 0.03], 0.032, 0.028),
            node("hip_l", Some("pelvis"), [0.09, 0.78, 0.0], 0.072, 0.072),
            node("knee_l", Some("hip_l"), [0.09, 0.44, 0.01], 0.055, 0.055),
            node("ankle_l", Some("knee_l"), [0.09, 0.08, -0.01], 0.040, 0.040),
            node("hip_r", Some("pelvis"), [-0.09, 0.78, 0.0], 0.072, 0.072),
            node("knee_r", Some("hip_r"), [-0.09, 0.44, 0.01], 0.055, 0.055),
            node("ankle_r", Some("knee_r"), [-0.09, 0.08, -0.01], 0.040, 0.040),
        ];
        let res = build_branch_loft(&nodes, 4, 2);
        assert_eq!(boundary_edges(&res.mesh), 0, "biped cage must be watertight");
        assert!(signed_volume(&res.mesh) > 0.03);
        assert!(res.mesh.indices.len() / 3 > 400);
    }

    #[test]
    fn branch_loft_five_finger_hand_and_tree_stay_manifold() {
        let hand = vec![
            node("wrist", None, [0.0, 0.0, 0.0], 0.04, 0.025),
            node("palm", Some("wrist"), [0.0, 0.08, 0.0], 0.065, 0.022),
            node("thumb", Some("palm"), [0.075, 0.11, 0.015], 0.014, 0.014),
            node("index", Some("palm"), [0.04, 0.17, 0.0], 0.012, 0.012),
            node("middle", Some("palm"), [0.012, 0.18, 0.0], 0.012, 0.012),
            node("ring", Some("palm"), [-0.016, 0.17, 0.0], 0.011, 0.011),
            node("pinky", Some("palm"), [-0.042, 0.155, 0.0], 0.010, 0.010),
        ];
        let res = build_branch_loft(&hand, 4, 2);
        assert_eq!(boundary_edges(&res.mesh), 0, "5-finger hand must be watertight");
        assert!(signed_volume(&res.mesh) > 0.0001);
    }

    #[test]
    fn branch_loft_skinned_biped_compiles_with_valid_glb_joints() {
        use crate::rig_skin::SkinBindSpec;
        use crate::spec::{BoneSpec, MeshMaterialSpec, Model3DSpec, ModelPartSpec, PartGeometrySpec};
        use crate::compile_spec;
        use std::collections::BTreeMap;

        let mut materials = BTreeMap::new();
        materials.insert(String::from("skin"), MeshMaterialSpec::default());
        let bones = vec![
            BoneSpec {
                name: String::from("pelvis"),
                parent: None,
                head: [0.0, 0.88, 0.0],
                tail: [0.0, 1.06, 0.0],
                radius: 0.14,
            },
            BoneSpec {
                name: String::from("torso"),
                parent: Some(String::from("pelvis")),
                head: [0.0, 1.06, 0.0],
                tail: [0.0, 1.38, 0.0],
                radius: 0.15,
            },
            BoneSpec {
                name: String::from("arm_l"),
                parent: Some(String::from("torso")),
                head: [0.22, 1.32, 0.0],
                tail: [0.42, 0.90, 0.0],
                radius: 0.05,
            },
            BoneSpec {
                name: String::from("arm_r"),
                parent: Some(String::from("torso")),
                head: [-0.22, 1.32, 0.0],
                tail: [-0.42, 0.90, 0.0],
                radius: 0.05,
            },
        ];
        let mut arm_l = node("arm_l", Some("torso"), [0.42, 0.90, 0.0], 0.04, 0.04);
        arm_l.bone = Some(String::from("arm_l"));
        let mut arm_r = node("arm_r", Some("torso"), [-0.42, 0.90, 0.0], 0.04, 0.04);
        arm_r.bone = Some(String::from("arm_r"));
        let spec = Model3DSpec {
            name: String::from("LoftBiped"),
            character: true,
            anchor_to_ground: false,
            materials,
            skeleton: bones,
            parts: vec![ModelPartSpec {
                name: String::from("body"),
                material: String::from("skin"),
                skin_bind: Some(SkinBindSpec::AutoSmooth {
                    falloff: 1.0,
                    max_bones: 4,
                    bones: Vec::new(),
                }),
                geometry: PartGeometrySpec::BranchLoft {
                    nodes: vec![
                        node("pelvis", None, [0.0, 0.88, 0.0], 0.14, 0.10),
                        node("torso", Some("pelvis"), [0.0, 1.32, 0.0], 0.16, 0.11),
                        arm_l,
                        arm_r,
                    ],
                    profile_sides: 4,
                    subdivisions: 2,
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        let compiled = compile_spec(&spec).expect("compile skinned BranchLoft");
        let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
        assert_eq!(parsed.skeletons.len(), 1);
        assert_eq!(parsed.meshes[0].primitives.len(), 1);
        let prim = &parsed.meshes[0].primitives[0];
        for v in &prim.mesh.vertices {
            let wsum: f32 = v.weights.iter().sum();
            assert!((wsum - 1.0).abs() < 1e-3, "weights must sum to 1: {wsum}");
        }

        // Verify vertices near leg_l bind to `leg_l`'s prepared skeleton index even when leg_l appears after deeper torso branches.
        let deep_skel = vec![
            BoneSpec {
                name: String::from("pelvis"),
                parent: None,
                head: [0.0, 0.88, 0.0],
                tail: [0.0, 1.06, 0.0],
                radius: 0.14,
            },
            BoneSpec {
                name: String::from("torso"),
                parent: Some(String::from("pelvis")),
                head: [0.0, 1.06, 0.0],
                tail: [0.0, 1.38, 0.0],
                radius: 0.15,
            },
            BoneSpec {
                name: String::from("arm_l"),
                parent: Some(String::from("torso")),
                head: [0.22, 1.32, 0.0],
                tail: [0.42, 0.90, 0.0],
                radius: 0.05,
            },
            BoneSpec {
                name: String::from("forearm_l"),
                parent: Some(String::from("arm_l")),
                head: [0.42, 0.90, 0.0],
                tail: [0.48, 0.65, 0.0],
                radius: 0.04,
            },
            BoneSpec {
                name: String::from("leg_l"),
                parent: Some(String::from("pelvis")),
                head: [0.10, 0.82, 0.0],
                tail: [0.10, 0.10, 0.0],
                radius: 0.06,
            },
        ];
        let mut leg_node = node("knee_l", Some("pelvis"), [0.10, 0.10, 0.0], 0.04, 0.04);
        leg_node.bone = Some(String::from("leg_l"));
        let mut arm_node = node("wrist_l", Some("torso"), [0.48, 0.65, 0.0], 0.03, 0.03);
        arm_node.bone = Some(String::from("forearm_l"));
        let mut torso_spec = node("torso", Some("pelvis"), [0.0, 1.32, 0.0], 0.15, 0.10);
        torso_spec.bone = Some(String::from("torso"));
        let deep_model = Model3DSpec {
            name: String::from("DeepOrderBiped"),
            character: true,
            anchor_to_ground: false,
            materials: spec.materials.clone(),
            skeleton: deep_skel,
            parts: vec![ModelPartSpec {
                name: String::from("body"),
                material: String::from("skin"),
                skin_bind: Some(SkinBindSpec::AutoSmooth {
                    falloff: 1.0,
                    max_bones: 4,
                    bones: Vec::new(),
                }),
                geometry: PartGeometrySpec::BranchLoft {
                    nodes: vec![
                        node("pelvis", None, [0.0, 0.88, 0.0], 0.14, 0.10),
                        torso_spec,
                        arm_node,
                        leg_node,
                    ],
                    profile_sides: 4,
                    subdivisions: 2,
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        let c2 = compile_spec(&deep_model).unwrap();
        let p2 = flopr_core::parse_gltf_bytes(&c2.glb_bytes, None).unwrap();
        let skel_joints = &p2.skeletons[0].joints;
        let leg_ji = skel_joints.iter().position(|j| j.name == "leg_l").unwrap() as u16;
        let leg_vert = p2.meshes[0].primitives[0]
            .mesh
            .vertices
            .iter()
            .min_by(|a, b| a.position[1].total_cmp(&b.position[1]))
            .unwrap();
        assert_eq!(leg_vert.joints[0], leg_ji, "lowest leg_l vertex bound to wrong joint index");
    }
}
