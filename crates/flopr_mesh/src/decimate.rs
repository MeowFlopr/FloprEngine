use crate::surface_nets::RawMesh3D;
use glam::Vec3;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

pub fn recompute_normals(mesh: &mut RawMesh3D) {
    let mut acc = vec![Vec3::ZERO; mesh.positions.len()];
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= mesh.positions.len() || b >= mesh.positions.len() || c >= mesh.positions.len() {
            continue;
        }
        let pa = Vec3::from_array(mesh.positions[a]);
        let pb = Vec3::from_array(mesh.positions[b]);
        let pc = Vec3::from_array(mesh.positions[c]);
        let n = (pb - pa).cross(pc - pa);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    mesh.normals.resize(mesh.positions.len(), [0.0, 1.0, 0.0]);
    for (i, sum) in acc.into_iter().enumerate() {
        let len = sum.length();
        mesh.normals[i] = if len > 1e-6 {
            (sum / len).to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
}

pub fn smooth_mesh_taubin(mesh: &mut RawMesh3D, iterations: u32, lambda: f32, mu: f32) {
    let n = mesh.positions.len();
    if n == 0 || iterations == 0 {
        return;
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            if !adj[u].contains(&v) {
                adj[u].push(v);
            }
            if !adj[v].contains(&u) {
                adj[v].push(u);
            }
        }
    }

    let mut cur: Vec<Vec3> = mesh.positions.iter().map(|&p| Vec3::from_array(p)).collect();
    let mut next = cur.clone();
    for _ in 0..iterations {
        for &factor in &[lambda, mu] {
            for (i, nbrs) in adj.iter().enumerate() {
                if nbrs.is_empty() {
                    next[i] = cur[i];
                    continue;
                }
                let mut avg = Vec3::ZERO;
                for &j in nbrs {
                    avg += cur[j];
                }
                avg /= nbrs.len() as f32;
                next[i] = cur[i] + (avg - cur[i]) * factor;
            }
            std::mem::swap(&mut cur, &mut next);
        }
    }
    for (i, p) in cur.into_iter().enumerate() {
        mesh.positions[i] = p.to_array();
    }
    recompute_normals(mesh);
}

#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn from_plane(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self([
            a * a, a * b, a * c, a * d,
            b * b, b * c, b * d,
            c * c, c * d,
            d * d,
        ])
    }

    fn add(&self, other: &Self) -> Self {
        let mut out = [0.0; 10];
        for i in 0..10 {
            out[i] = self.0[i] + other.0[i];
        }
        Self(out)
    }

    fn scale(&self, s: f64) -> Self {
        let mut out = [0.0; 10];
        for i in 0..10 {
            out[i] = self.0[i] * s;
        }
        Self(out)
    }

    fn evaluate(&self, v: [f64; 3]) -> f64 {
        let [x, y, z] = v;
        let m = &self.0;
        let val = m[0] * x * x
            + 2.0 * m[1] * x * y
            + 2.0 * m[2] * x * z
            + 2.0 * m[3] * x
            + m[4] * y * y
            + 2.0 * m[5] * y * z
            + 2.0 * m[6] * y
            + m[7] * z * z
            + 2.0 * m[8] * z
            + m[9];
        val.max(0.0)
    }

    fn optimal_point(&self, p0: [f64; 3], p1: [f64; 3]) -> ([f64; 3], f64) {
        let m = &self.0;
        let a = [
            [m[0], m[1], m[2]],
            [m[1], m[4], m[5]],
            [m[2], m[5], m[7]],
        ];
        let b = [-m[3], -m[6], -m[8]];
        let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        let mid = [
            0.5 * (p0[0] + p1[0]),
            0.5 * (p0[1] + p1[1]),
            0.5 * (p0[2] + p1[2]),
        ];
        if det.abs() > 1e-10 {
            let inv_det = 1.0 / det;
            let x = (b[0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
                - a[0][1] * (b[1] * a[2][2] - a[1][2] * b[2])
                + a[0][2] * (b[1] * a[2][1] - a[1][1] * b[2]))
                * inv_det;
            let y = (a[0][0] * (b[1] * a[2][2] - a[1][2] * b[2])
                - b[0] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
                + a[0][2] * (a[1][0] * b[2] - b[1] * a[2][0]))
                * inv_det;
            let z = (a[0][0] * (a[1][1] * b[2] - b[1] * a[2][1])
                - a[0][1] * (a[1][0] * b[2] - b[1] * a[2][0])
                + b[0] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]))
                * inv_det;
            let cand = [x, y, z];
            let dx = cand[0] - mid[0];
            let dy = cand[1] - mid[1];
            let dz = cand[2] - mid[2];
            let ex = p1[0] - p0[0];
            let ey = p1[1] - p0[1];
            let ez = p1[2] - p0[2];
            let max_dist_sq = 9.0 * (ex * ex + ey * ey + ez * ez).max(1e-8);
            if cand[0].is_finite()
                && cand[1].is_finite()
                && cand[2].is_finite()
                && (dx * dx + dy * dy + dz * dz) <= max_dist_sq
            {
                let err = self.evaluate(cand);
                return (cand, err);
            }
        }
        let mut best = p0;
        let mut best_err = self.evaluate(p0);
        for c in [p1, mid] {
            let e = self.evaluate(c);
            if e < best_err {
                best_err = e;
                best = c;
            }
        }
        (best, best_err)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct EdgeCandidate {
    cost_bits: u64,
    u: usize,
    v: usize,
    ver_u: u32,
    ver_v: u32,
    pos_bits: [u64; 3],
}

impl Ord for EdgeCandidate {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cost_bits
            .cmp(&other.cost_bits)
            .then_with(|| self.u.cmp(&other.u))
            .then_with(|| self.v.cmp(&other.v))
    }
}

impl PartialOrd for EdgeCandidate {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn tri_normal_f64(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3]) -> [f64; 3] {
    let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ]
}

pub fn decimate_qem(mesh: &RawMesh3D, target_triangles: u32) -> RawMesh3D {
    let vcount = mesh.positions.len();
    let initial_tris = mesh.indices.len() / 3;
    if vcount == 0 || initial_tris <= target_triangles as usize || target_triangles == 0 {
        return RawMesh3D {
            positions: mesh.positions.clone(),
            normals: mesh.normals.clone(),
            indices: mesh.indices.clone(),
        };
    }

    let mut pos: Vec<[f64; 3]> = mesh
        .positions
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
        .collect();
    let mut tris: Vec<[usize; 3]> = mesh
        .indices
        .chunks_exact(3)
        .filter_map(|c| {
            let (a, b, d) = (c[0] as usize, c[1] as usize, c[2] as usize);
            if a < vcount && b < vcount && d < vcount && a != b && b != d && a != d {
                Some([a, b, d])
            } else {
                None
            }
        })
        .collect();
    let mut tri_alive = vec![true; tris.len()];
    let mut vert_alive = vec![true; vcount];
    let mut vert_ver = vec![0u32; vcount];
    let mut vert_tris: Vec<Vec<usize>> = vec![Vec::new(); vcount];
    let mut quadrics = vec![Quadric::default(); vcount];
    let mut edge_counts: HashMap<(usize, usize), u32> = HashMap::new();

    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        vert_tris[a].push(ti);
        vert_tris[b].push(ti);
        vert_tris[c].push(ti);
        let n = tri_normal_f64(pos[a], pos[b], pos[c]);
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-12 {
            let nx = n[0] / len;
            let ny = n[1] / len;
            let nz = n[2] / len;
            let d = -(nx * pos[a][0] + ny * pos[a][1] + nz * pos[a][2]);
            let q = Quadric::from_plane(nx, ny, nz, d);
            quadrics[a] = quadrics[a].add(&q);
            quadrics[b] = quadrics[b].add(&q);
            quadrics[c] = quadrics[c].add(&q);
        }
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }

    let mut boundary_edges: Vec<_> = edge_counts
        .iter()
        .filter_map(|(&edge, &count)| (count == 1).then_some(edge))
        .collect();
    boundary_edges.sort_unstable();
    for (u, v) in boundary_edges {
        let e = [pos[v][0] - pos[u][0], pos[v][1] - pos[u][1], pos[v][2] - pos[u][2]];
        let elen = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
        if elen > 1e-10 {
            let mut ref_n = [0.0, 1.0, 0.0];
            for &ti in &vert_tris[u] {
                let t = tris[ti];
                if t.contains(&v) {
                    ref_n = tri_normal_f64(pos[t[0]], pos[t[1]], pos[t[2]]);
                    break;
                }
            }
            let perp = [
                e[1] * ref_n[2] - e[2] * ref_n[1],
                e[2] * ref_n[0] - e[0] * ref_n[2],
                e[0] * ref_n[1] - e[1] * ref_n[0],
            ];
            let plen = (perp[0] * perp[0] + perp[1] * perp[1] + perp[2] * perp[2]).sqrt();
            if plen > 1e-12 {
                let nx = perp[0] / plen;
                let ny = perp[1] / plen;
                let nz = perp[2] / plen;
                let d = -(nx * pos[u][0] + ny * pos[u][1] + nz * pos[u][2]);
                let bq = Quadric::from_plane(nx, ny, nz, d).scale(200.0);
                quadrics[u] = quadrics[u].add(&bq);
                quadrics[v] = quadrics[v].add(&bq);
            }
        }
    }

    let make_candidate = |u: usize,
                          v: usize,
                          pos: &[[f64; 3]],
                          quadrics: &[Quadric],
                          vert_ver: &[u32]|
     -> EdgeCandidate {
        let q = quadrics[u].add(&quadrics[v]);
        let (opt, err) = q.optimal_point(pos[u], pos[v]);
        EdgeCandidate {
            cost_bits: err.max(0.0).to_bits(),
            u,
            v,
            ver_u: vert_ver[u],
            ver_v: vert_ver[v],
            pos_bits: [opt[0].to_bits(), opt[1].to_bits(), opt[2].to_bits()],
        }
    };

    let mut heap = BinaryHeap::with_capacity(edge_counts.len());
    for &(u, v) in edge_counts.keys() {
        heap.push(Reverse(make_candidate(u, v, &pos, &quadrics, &vert_ver)));
    }

    let mut active_tris = tris.len();
    while active_tris > target_triangles as usize {
        let Some(Reverse(cand)) = heap.pop() else {
            break;
        };
        let (u, v) = (cand.u, cand.v);
        if u == v
            || !vert_alive[u]
            || !vert_alive[v]
            || vert_ver[u] != cand.ver_u
            || vert_ver[v] != cand.ver_v
        {
            continue;
        }
        let opt = [
            f64::from_bits(cand.pos_bits[0]),
            f64::from_bits(cand.pos_bits[1]),
            f64::from_bits(cand.pos_bits[2]),
        ];

        let mut nbr_u: HashSet<usize> = HashSet::new();
        for &ti in &vert_tris[u] {
            if !tri_alive[ti] {
                continue;
            }
            for &vi in &tris[ti] {
                if vi != u && vi != v {
                    nbr_u.insert(vi);
                }
            }
        }
        let mut shared_tris = 0usize;
        let mut common_nbrs: HashSet<usize> = HashSet::new();
        for &ti in &vert_tris[v] {
            if !tri_alive[ti] {
                continue;
            }
            let t = tris[ti];
            if t.contains(&u) {
                shared_tris += 1;
            }
            for &vi in &t {
                if vi != u && vi != v && nbr_u.contains(&vi) {
                    common_nbrs.insert(vi);
                }
            }
        }
        if shared_tris == 0 || common_nbrs.len() > shared_tris {
            continue;
        }

        let mut flipped = false;
        let mut touched: HashSet<usize> = HashSet::new();
        for &ti in vert_tris[u].iter().chain(vert_tris[v].iter()) {
            if !tri_alive[ti] || !touched.insert(ti) {
                continue;
            }
            let t = tris[ti];
            let has_u = t.contains(&u);
            let has_v = t.contains(&v);
            if has_u && has_v {
                continue;
            }
            let old_n = tri_normal_f64(pos[t[0]], pos[t[1]], pos[t[2]]);
            let mut np = [pos[t[0]], pos[t[1]], pos[t[2]]];
            for k in 0..3 {
                if t[k] == u || t[k] == v {
                    np[k] = opt;
                }
            }
            let new_n = tri_normal_f64(np[0], np[1], np[2]);
            let dot = old_n[0] * new_n[0] + old_n[1] * new_n[1] + old_n[2] * new_n[2];
            if dot <= 0.0 {
                flipped = true;
                break;
            }
        }
        if flipped {
            continue;
        }

        pos[u] = opt;
        quadrics[u] = quadrics[u].add(&quadrics[v]);
        vert_alive[v] = false;
        vert_ver[u] = vert_ver[u].wrapping_add(1);

        let moved_tris: Vec<usize> = vert_tris[v].drain(..).collect();
        for ti in moved_tris {
            if !tri_alive[ti] {
                continue;
            }
            for k in 0..3 {
                if tris[ti][k] == v {
                    tris[ti][k] = u;
                }
            }
            let [a, b, c] = tris[ti];
            if a == b || b == c || a == c {
                tri_alive[ti] = false;
                active_tris = active_tris.saturating_sub(1);
            } else if !vert_tris[u].contains(&ti) {
                vert_tris[u].push(ti);
            }
        }
        vert_tris[u].retain(|&ti| {
            if !tri_alive[ti] {
                return false;
            }
            let [a, b, c] = tris[ti];
            if a == b || b == c || a == c {
                tri_alive[ti] = false;
                active_tris = active_tris.saturating_sub(1);
                false
            } else {
                true
            }
        });

        let mut neighbors: HashSet<usize> = HashSet::new();
        for &ti in &vert_tris[u] {
            for &vi in &tris[ti] {
                if vi != u && vert_alive[vi] {
                    neighbors.insert(vi);
                }
            }
        }
        for nb in neighbors {
            heap.push(Reverse(make_candidate(
                u.min(nb),
                u.max(nb),
                &pos,
                &quadrics,
                &vert_ver,
            )));
        }
    }

    let mut remap = vec![u32::MAX; vcount];
    let mut out_pos = Vec::new();
    let mut out_idx = Vec::new();
    for (ti, &alive) in tri_alive.iter().enumerate() {
        if !alive {
            continue;
        }
        let [a, b, c] = tris[ti];
        if a == b || b == c || a == c || !vert_alive[a] || !vert_alive[b] || !vert_alive[c] {
            continue;
        }
        for &vi in &[a, b, c] {
            let mapped = if remap[vi] == u32::MAX {
                let idx = out_pos.len() as u32;
                remap[vi] = idx;
                out_pos.push([pos[vi][0] as f32, pos[vi][1] as f32, pos[vi][2] as f32]);
                idx
            } else {
                remap[vi]
            };
            out_idx.push(mapped);
        }
    }

    let mut result = RawMesh3D {
        positions: out_pos,
        normals: Vec::new(),
        indices: out_idx,
    };
    recompute_normals(&mut result);
    result
}

/// Feature-preserving Taubin smoothing: pins vertices on sharp dihedral creases and boundary seams.
pub fn smooth_mesh_taubin_preserving(
    mesh: &mut RawMesh3D,
    iterations: u32,
    crease_angle_deg: f32,
    pinned: &[bool],
) {
    let n = mesh.positions.len();
    if n == 0 || iterations == 0 || mesh.indices.len() < 3 {
        return;
    }
    let cos_thresh = crease_angle_deg.clamp(5.0, 179.0).to_radians().cos();
    let mut is_pinned = vec![false; n];
    for (i, &p) in pinned.iter().take(n).enumerate() {
        is_pinned[i] = p;
    }

    let mut edge_normals: HashMap<(usize, usize), Vec<Vec3>> = HashMap::new();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n || a == b || b == c || a == c {
            continue;
        }
        let pa = Vec3::from_array(mesh.positions[a]);
        let pb = Vec3::from_array(mesh.positions[b]);
        let pc = Vec3::from_array(mesh.positions[c]);
        let fnrm = (pb - pa).cross(pc - pa).normalize_or_zero();
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            if !adj[u].contains(&v) {
                adj[u].push(v);
            }
            if !adj[v].contains(&u) {
                adj[v].push(u);
            }
            if fnrm.length_squared() > 0.25 {
                edge_normals.entry((u.min(v), u.max(v))).or_default().push(fnrm);
            }
        }
    }

    let flat_thresh = 4.0_f32.to_radians().cos();
    for ((u, v), nrms) in &edge_normals {
        if nrms.len() != 2 || nrms[0].dot(nrms[1]) < cos_thresh {
            is_pinned[*u] = true;
            is_pinned[*v] = true;
        }
    }
    let mut vert_min_dot = vec![1.0_f32; n];
    for ((u, v), nrms) in &edge_normals {
        if nrms.len() == 2 {
            let d = nrms[0].dot(nrms[1]);
            vert_min_dot[*u] = vert_min_dot[*u].min(d);
            vert_min_dot[*v] = vert_min_dot[*v].min(d);
        }
    }
    for i in 0..n {
        if vert_min_dot[i] >= flat_thresh {
            is_pinned[i] = true;
        }
    }

    let mut cur: Vec<Vec3> = mesh.positions.iter().map(|&p| Vec3::from_array(p)).collect();
    let mut next = cur.clone();
    for _ in 0..iterations {
        for &factor in &[0.42_f32, -0.44_f32] {
            for (i, nbrs) in adj.iter().enumerate() {
                if is_pinned[i] || nbrs.is_empty() {
                    next[i] = cur[i];
                    continue;
                }
                let mut avg = Vec3::ZERO;
                for &j in nbrs {
                    avg += cur[j];
                }
                avg /= nbrs.len() as f32;
                next[i] = cur[i] + (avg - cur[i]) * factor;
            }
            std::mem::swap(&mut cur, &mut next);
        }
    }
    for (i, p) in cur.into_iter().enumerate() {
        mesh.positions[i] = p.to_array();
    }
    recompute_normals(mesh);
}
