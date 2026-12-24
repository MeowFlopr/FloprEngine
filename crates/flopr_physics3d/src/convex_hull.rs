//! Pure-Rust QuickHull builder, convex support evaluation, and analytical inertia estimation.

use crate::shapes::{Aabb3D, ColliderShape3D};
use glam::{Mat3, Quat, Vec3};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ConvexHullData {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<[usize; 3]>,
    pub center_of_mass: Vec3,
    pub volume: f32,
    /// Diagonal inverse inertia tensor per unit mass in local space around `center_of_mass`.
    pub inv_inertia_unit_mass: Vec3,
    pub bounds: Aabb3D,
}

impl ConvexHullData {
    pub fn support(&self, dir: Vec3) -> Vec3 {
        if self.vertices.is_empty() {
            return Vec3::ZERO;
        }
        let mut best_v = self.vertices[0];
        let mut best_d = best_v.dot(dir);
        for &v in &self.vertices[1..] {
            let d = v.dot(dir);
            if d > best_d {
                best_d = d;
                best_v = v;
            }
        }
        best_v
    }

    pub fn scaled(&self, scale: Vec3) -> Self {
        let abs_s = scale.abs().max(Vec3::splat(0.01));
        let verts: Vec<Vec3> = self.vertices.iter().map(|&v| v * abs_s).collect();
        let (com, volume, inv_i, bounds) = compute_hull_mass_props(&verts, &self.faces);
        Self {
            vertices: verts,
            faces: self.faces.clone(),
            center_of_mass: com,
            volume,
            inv_inertia_unit_mass: inv_i,
            bounds,
        }
    }

    pub fn support_world(&self, pos: Vec3, rot: Quat, dir: Vec3) -> Vec3 {
        let local_dir = rot.conjugate() * dir;
        pos + rot * self.support(local_dir)
    }

    pub fn bounding_radius(&self) -> f32 {
        self.vertices
            .iter()
            .map(|v| (*v - self.center_of_mass).length())
            .fold(0.0_f32, f32::max)
    }

    pub fn world_aabb(&self, pos: Vec3, rot: Quat) -> Aabb3D {
        if self.vertices.is_empty() {
            return Aabb3D::from_center_half(pos, Vec3::splat(0.01));
        }
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        for &v in &self.vertices {
            let w = pos + rot * v;
            mn = mn.min(w);
            mx = mx.max(w);
        }
        Aabb3D { min: mn, max: mx }
    }
}

#[derive(Clone)]
struct HullFace {
    verts: [usize; 3],
    normal: Vec3,
    offset: f32,
    outside: Vec<usize>,
    alive: bool,
}

impl HullFace {
    fn from_verts(pts: &[Vec3], verts: [usize; 3], interior: Vec3) -> Option<Self> {
        let p0 = pts[verts[0]];
        let p1 = pts[verts[1]];
        let p2 = pts[verts[2]];
        let raw_n = (p1 - p0).cross(p2 - p0);
        let len = raw_n.length();
        if len <= 1e-9 {
            return None;
        }
        let mut normal = raw_n / len;
        let mut v = verts;
        if normal.dot(interior - p0) > 0.0 {
            normal = -normal;
            v.swap(1, 2);
        }
        let offset = normal.dot(pts[v[0]]);
        Some(Self {
            verts: v,
            normal,
            offset,
            outside: Vec::new(),
            alive: true,
        })
    }

    fn signed_dist(&self, p: Vec3) -> f32 {
        self.normal.dot(p) - self.offset
    }
}

pub fn build_convex_hull(points: &[Vec3]) -> ConvexHullData {
    let bounds = points_aabb(points);
    let diag = bounds.size().length().max(1e-4);
    let eps = (diag * 1e-4).max(1e-5);

    let dedup = deduplicate_points(points, eps);
    if dedup.len() < 4 {
        return build_box_hull(bounds, eps.max(1e-3));
    }

    let Some(init) = find_initial_simplex(&dedup, eps) else {
        return build_box_hull(bounds, eps.max(1e-3));
    };

    let interior = (dedup[init[0]] + dedup[init[1]] + dedup[init[2]] + dedup[init[3]]) * 0.25;
    let init_tris = [
        [init[0], init[1], init[2]],
        [init[0], init[2], init[3]],
        [init[0], init[3], init[1]],
        [init[1], init[3], init[2]],
    ];
    let mut faces = Vec::with_capacity(64);
    for tri in init_tris {
        if let Some(f) = HullFace::from_verts(&dedup, tri, interior) {
            faces.push(f);
        }
    }
    if faces.len() < 4 {
        return build_box_hull(bounds, eps.max(1e-3));
    }

    let used_init: HashSet<usize> = init.into_iter().collect();
    for (pi, &p) in dedup.iter().enumerate() {
        if used_init.contains(&pi) {
            continue;
        }
        assign_point_to_best_face(pi, p, &mut faces, eps);
    }

    let mut visited_vis = Vec::new();
    let mut horizon_edges: Vec<(usize, usize)> = Vec::new();
    let mut orphaned_pts: Vec<usize> = Vec::new();
    let mut new_face_indices: Vec<usize> = Vec::new();
    let mut used_vertices: HashSet<usize> = used_init;

    for _iter in 0..512 {
        if used_vertices.len() >= 256 {
            break;
        }
        let Some((seed_fi, apex_idx)) = pick_furthest_outside(&dedup, &faces) else {
            break;
        };
        let apex = dedup[apex_idx];

        visited_vis.clear();
        for (fi, f) in faces.iter().enumerate() {
            if f.alive && f.signed_dist(apex) > eps {
                visited_vis.push(fi);
            }
        }
        if !visited_vis.contains(&seed_fi) {
            if let Some(pos) = faces[seed_fi].outside.iter().position(|&i| i == apex_idx) {
                faces[seed_fi].outside.swap_remove(pos);
            }
            continue;
        }

        let vis_set: HashSet<usize> = visited_vis.iter().copied().collect();
        horizon_edges.clear();
        let mut edge_counts: HashMap<(usize, usize), i32> = HashMap::new();
        for &fi in &visited_vis {
            let v = faces[fi].verts;
            for &(a, b) in &[(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                if let Some(c) = edge_counts.get_mut(&(b, a)) {
                    *c -= 1;
                } else {
                    *edge_counts.entry((a, b)).or_insert(0) += 1;
                }
            }
        }
        for ((a, b), count) in edge_counts {
            if count > 0 {
                horizon_edges.push((a, b));
            }
        }
        if horizon_edges.len() < 3 {
            if let Some(pos) = faces[seed_fi].outside.iter().position(|&i| i == apex_idx) {
                faces[seed_fi].outside.swap_remove(pos);
            }
            continue;
        }

        // Guard against non-manifold horizon caused by floating-point drift.
        let mut out_deg: HashMap<usize, usize> = HashMap::new();
        let mut in_deg: HashMap<usize, usize> = HashMap::new();
        let mut manifold = true;
        for &(a, b) in &horizon_edges {
            let od = out_deg.entry(a).or_insert(0);
            *od += 1;
            let id = in_deg.entry(b).or_insert(0);
            *id += 1;
            if *od > 1 || *id > 1 {
                manifold = false;
                break;
            }
        }
        if !manifold || vis_set.len() == faces.iter().filter(|f| f.alive).count() {
            break;
        }

        orphaned_pts.clear();
        for &fi in &visited_vis {
            faces[fi].alive = false;
            for pi in faces[fi].outside.drain(..) {
                if pi != apex_idx {
                    orphaned_pts.push(pi);
                }
            }
        }

        let current_interior = compute_interior(&dedup, &faces, interior);
        new_face_indices.clear();
        let mut created_all = true;
        for &(a, b) in &horizon_edges {
            if let Some(nf) = HullFace::from_verts(&dedup, [a, b, apex_idx], current_interior) {
                new_face_indices.push(faces.len());
                faces.push(nf);
            } else {
                created_all = false;
                break;
            }
        }
        if !created_all {
            for &nfi in &new_face_indices {
                faces[nfi].alive = false;
            }
            for &fi in &visited_vis {
                faces[fi].alive = true;
            }
            break;
        }

        used_vertices.insert(apex_idx);
        for &pi in &orphaned_pts {
            let p = dedup[pi];
            let mut best_fi: Option<usize> = None;
            let mut best_d = eps;
            for &nfi in &new_face_indices {
                let d = faces[nfi].signed_dist(p);
                if d > best_d {
                    best_d = d;
                    best_fi = Some(nfi);
                }
            }
            if let Some(bfi) = best_fi {
                faces[bfi].outside.push(pi);
            }
        }
    }

    let mut remap: HashMap<usize, usize> = HashMap::new();
    let mut vertices = Vec::new();
    let mut compact_faces = Vec::new();
    for f in faces {
        if !f.alive {
            continue;
        }
        let mut out_tri = [0usize; 3];
        for (k, &vi) in f.verts.iter().enumerate() {
            let next_id = *remap.entry(vi).or_insert_with(|| {
                let id = vertices.len();
                vertices.push(dedup[vi]);
                id
            });
            out_tri[k] = next_id;
        }
        compact_faces.push(out_tri);
    }

    if vertices.len() < 4 || compact_faces.len() < 4 {
        return build_box_hull(bounds, eps.max(1e-3));
    }

    let (center_of_mass, volume, inv_inertia_unit_mass, hull_bounds) =
        compute_hull_mass_props(&vertices, &compact_faces);
    ConvexHullData {
        vertices,
        faces: compact_faces,
        center_of_mass,
        volume,
        inv_inertia_unit_mass,
        bounds: hull_bounds,
    }
}

fn deduplicate_points(points: &[Vec3], eps: f32) -> Vec<Vec3> {
    let eps_sq = eps * eps;
    let mut out = Vec::with_capacity(points.len());
    for &p in points {
        if !p.is_finite() {
            continue;
        }
        if out.iter().all(|&q: &Vec3| (p - q).length_squared() > eps_sq) {
            out.push(p);
        }
    }
    out
}

fn points_aabb(points: &[Vec3]) -> Aabb3D {
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for &p in points {
        if p.is_finite() {
            mn = mn.min(p);
            mx = mx.max(p);
            any = true;
        }
    }
    if !any {
        return Aabb3D::from_center_half(Vec3::ZERO, Vec3::splat(0.05));
    }
    Aabb3D { min: mn, max: mx }
}

fn build_box_hull(bounds: Aabb3D, min_half: f32) -> ConvexHullData {
    let center = bounds.center();
    let half = (bounds.size() * 0.5).max(Vec3::splat(min_half));
    let verts = vec![
        center + Vec3::new(-half.x, -half.y, -half.z),
        center + Vec3::new(half.x, -half.y, -half.z),
        center + Vec3::new(half.x, half.y, -half.z),
        center + Vec3::new(-half.x, half.y, -half.z),
        center + Vec3::new(-half.x, -half.y, half.z),
        center + Vec3::new(half.x, -half.y, half.z),
        center + Vec3::new(half.x, half.y, half.z),
        center + Vec3::new(-half.x, half.y, half.z),
    ];
    let faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
        [0, 1, 5],
        [0, 5, 4],
        [3, 7, 6],
        [3, 6, 2],
    ];
    let (com, volume, inv_i, hull_bounds) = compute_hull_mass_props(&verts, &faces);
    ConvexHullData {
        vertices: verts,
        faces,
        center_of_mass: com,
        volume,
        inv_inertia_unit_mass: inv_i,
        bounds: hull_bounds,
    }
}

fn find_initial_simplex(pts: &[Vec3], eps: f32) -> Option<[usize; 4]> {
    let mut mins = [0usize; 3];
    let mut maxs = [0usize; 3];
    for (i, &p) in pts.iter().enumerate() {
        for a in 0..3 {
            if p[a] < pts[mins[a]][a] {
                mins[a] = i;
            }
            if p[a] > pts[maxs[a]][a] {
                maxs[a] = i;
            }
        }
    }
    let mut p0 = mins[0];
    let mut p1 = maxs[0];
    let mut best_d2 = -1.0_f32;
    for a in 0..3 {
        let d2 = (pts[maxs[a]] - pts[mins[a]]).length_squared();
        if d2 > best_d2 {
            best_d2 = d2;
            p0 = mins[a];
            p1 = maxs[a];
        }
    }
    if best_d2 <= eps * eps {
        return None;
    }

    let line = pts[p1] - pts[p0];
    let line_len2 = line.length_squared();
    let mut p2 = p0;
    let mut max_line_d2 = eps * eps;
    for (i, &p) in pts.iter().enumerate() {
        if i == p0 || i == p1 {
            continue;
        }
        let d2 = (p - pts[p0]).cross(line).length_squared() / line_len2;
        if d2 > max_line_d2 {
            max_line_d2 = d2;
            p2 = i;
        }
    }
    if p2 == p0 {
        return None;
    }

    let plane_n = (pts[p1] - pts[p0]).cross(pts[p2] - pts[p0]).normalize_or_zero();
    if plane_n.length_squared() < 1e-6 {
        return None;
    }
    let mut p3 = p0;
    let mut max_plane_d = eps;
    for (i, &p) in pts.iter().enumerate() {
        if i == p0 || i == p1 || i == p2 {
            continue;
        }
        let d = (p - pts[p0]).dot(plane_n).abs();
        if d > max_plane_d {
            max_plane_d = d;
            p3 = i;
        }
    }
    if p3 == p0 {
        return None;
    }
    Some([p0, p1, p2, p3])
}

fn assign_point_to_best_face(pi: usize, p: Vec3, faces: &mut [HullFace], eps: f32) {
    let mut best_fi: Option<usize> = None;
    let mut best_d = eps;
    for (fi, f) in faces.iter().enumerate() {
        if !f.alive {
            continue;
        }
        let d = f.signed_dist(p);
        if d > best_d {
            best_d = d;
            best_fi = Some(fi);
        }
    }
    if let Some(fi) = best_fi {
        faces[fi].outside.push(pi);
    }
}

fn pick_furthest_outside(pts: &[Vec3], faces: &[HullFace]) -> Option<(usize, usize)> {
    let mut best_fi = None;
    let mut best_pi = 0usize;
    let mut best_d = f32::NEG_INFINITY;
    for (fi, f) in faces.iter().enumerate() {
        if !f.alive || f.outside.is_empty() {
            continue;
        }
        for &pi in &f.outside {
            let d = f.signed_dist(pts[pi]);
            if d > best_d {
                best_d = d;
                best_fi = Some(fi);
                best_pi = pi;
            }
        }
    }
    best_fi.map(|fi| (fi, best_pi))
}

fn compute_interior(pts: &[Vec3], faces: &[HullFace], fallback: Vec3) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut count = 0.0_f32;
    for f in faces {
        if !f.alive {
            continue;
        }
        for &vi in &f.verts {
            sum += pts[vi];
            count += 1.0;
        }
    }
    if count > 0.0 { sum / count } else { fallback }
}

fn compute_hull_mass_props(verts: &[Vec3], faces: &[[usize; 3]]) -> (Vec3, f32, Vec3, Aabb3D) {
    let bounds = points_aabb(verts);
    let ref_pt = bounds.center();

    let mut vol_sum = 0.0_f32;
    let mut com_sum = Vec3::ZERO;
    let mut cov_diag = Vec3::ZERO;
    for tri in faces {
        let v0 = verts[tri[0]] - ref_pt;
        let v1 = verts[tri[1]] - ref_pt;
        let v2 = verts[tri[2]] - ref_pt;
        let det = v0.dot(v1.cross(v2));
        let vol_t = det / 6.0;
        vol_sum += vol_t;
        com_sum += (v0 + v1 + v2) * (vol_t * 0.25);

        let w = det / 120.0;
        for a in 0..3 {
            let x0 = v0[a];
            let x1 = v1[a];
            let x2 = v2[a];
            cov_diag[a] += w * (2.0 * (x0 * x0 + x1 * x1 + x2 * x2 + x0 * x1 + x0 * x2 + x1 * x2));
        }
    }

    if vol_sum.abs() <= 1e-6 {
        let half = (bounds.size() * 0.5).max(Vec3::splat(0.05));
        let ixx = (half.y * half.y + half.z * half.z) / 3.0;
        let iyy = (half.x * half.x + half.z * half.z) / 3.0;
        let izz = (half.x * half.x + half.y * half.y) / 3.0;
        return (
            ref_pt,
            half.x * half.y * half.z * 8.0,
            Vec3::new(1.0 / ixx, 1.0 / iyy, 1.0 / izz),
            bounds,
        );
    }

    let sign = if vol_sum < 0.0 { -1.0 } else { 1.0 };
    let volume = vol_sum * sign;
    let com_rel = (com_sum * sign) / volume;
    let cov = cov_diag * sign;

    // Principal axis shift from `ref_pt` to `com_rel` for unit-density diagonal inertia.
    let i_ref = Vec3::new(cov.y + cov.z, cov.x + cov.z, cov.x + cov.y);
    let r2 = com_rel.length_squared();
    let i_unit = Vec3::new(
        (i_ref.x / volume - (r2 - com_rel.x * com_rel.x)).max(1e-4),
        (i_ref.y / volume - (r2 - com_rel.y * com_rel.y)).max(1e-4),
        (i_ref.z / volume - (r2 - com_rel.z * com_rel.z)).max(1e-4),
    );
    (
        ref_pt + com_rel,
        volume,
        Vec3::new(1.0 / i_unit.x, 1.0 / i_unit.y, 1.0 / i_unit.z),
        bounds,
    )
}

/// Analytical local-space diagonal inverse inertia tensor for a primitive shape.
pub fn compute_local_inv_inertia(shape: &ColliderShape3D, inv_mass: f32) -> Vec3 {
    if inv_mass <= 0.0 {
        return Vec3::ZERO;
    }
    let unit_inv = match shape {
        ColliderShape3D::Box { half_extents } => {
            let hx = half_extents[0].abs().max(0.01);
            let hy = half_extents[1].abs().max(0.01);
            let hz = half_extents[2].abs().max(0.01);
            // Full side lengths s = 2*h -> I_x = (1/12)*m*(sy^2 + sz^2) = (1/3)*m*(hy^2 + hz^2).
            let ixx = ((hy * hy + hz * hz) / 3.0).max(1e-4);
            let iyy = ((hx * hx + hz * hz) / 3.0).max(1e-4);
            let izz = ((hx * hx + hy * hy) / 3.0).max(1e-4);
            Vec3::new(1.0 / ixx, 1.0 / iyy, 1.0 / izz)
        }
        ColliderShape3D::Sphere { radius } => {
            let r = radius.abs().max(0.01);
            let i = (0.4 * r * r).max(1e-4);
            Vec3::splat(1.0 / i)
        }
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => {
            let r = radius.abs().max(0.01);
            let h = (half_height.abs() * 2.0).max(0.0);
            let v_cyl = std::f32::consts::PI * r * r * h;
            let v_sph = (4.0 / 3.0) * std::f32::consts::PI * r * r * r;
            let v_tot = (v_cyl + v_sph).max(1e-6);
            let m_c = v_cyl / v_tot;
            let m_s = v_sph / v_tot;
            let i_y = (m_c * 0.5 * r * r + m_s * 0.4 * r * r).max(1e-4);
            let i_xz = (m_c * (h * h / 12.0 + 0.25 * r * r)
                + m_s * (0.4 * r * r + h * h * 0.25 + 0.375 * h * r))
                .max(1e-4);
            Vec3::new(1.0 / i_xz, 1.0 / i_y, 1.0 / i_xz)
        }
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => {
            let r = radius.abs().max(0.01);
            let h = (half_height.abs() * 2.0).max(0.01);
            let i_y = (0.5 * r * r).max(1e-4);
            let i_xz = ((3.0 * r * r + h * h) / 12.0).max(1e-4);
            Vec3::new(1.0 / i_xz, 1.0 / i_y, 1.0 / i_xz)
        }
        ColliderShape3D::TriMesh => Vec3::splat(1.5),
        ColliderShape3D::ConvexHull(pts) => {
            if pts.is_empty() {
                Vec3::splat(6.0)
            } else {
                build_convex_hull(pts).inv_inertia_unit_mass
            }
        }
        ColliderShape3D::Compound(children) => {
            return compute_compound_inv_inertia(children, inv_mass, 0);
        }
    };
    unit_inv * inv_mass
}

fn compute_compound_inv_inertia(
    children: &[crate::shapes::SubCollider3D],
    inv_mass: f32,
    depth: usize,
) -> Vec3 {
    if children.is_empty() || depth >= crate::shapes::MAX_COMPOUND_DEPTH {
        return Vec3::splat(6.0) * inv_mass;
    }
    let total_mass = 1.0 / inv_mass;
    let weights: Vec<f32> = children
        .iter()
        .map(|c| estimate_shape_volume(&c.shape, depth + 1).max(1e-3))
        .collect();
    let w_sum: f32 = weights.iter().sum::<f32>().max(1e-5);

    let mut i_diag = Vec3::ZERO;
    for (c, w) in children.iter().zip(weights) {
        let child_mass = total_mass * (w / w_sum);
        let child_inv_i = compute_local_inv_inertia(&c.shape, 1.0 / child_mass.max(1e-5));
        let child_i_local = Vec3::new(
            if child_inv_i.x > 1e-6 { 1.0 / child_inv_i.x } else { 0.0 },
            if child_inv_i.y > 1e-6 { 1.0 / child_inv_i.y } else { 0.0 },
            if child_inv_i.z > 1e-6 { 1.0 / child_inv_i.z } else { 0.0 },
        );
        let r_mat = Mat3::from_quat(c.local_rot.normalize());
        let i_rot = r_mat
            * Mat3::from_diagonal(child_i_local)
            * r_mat.transpose();
        let d = c.local_pos;
        let d2 = d.length_squared();
        i_diag.x += i_rot.x_axis.x + child_mass * (d2 - d.x * d.x);
        i_diag.y += i_rot.y_axis.y + child_mass * (d2 - d.y * d.y);
        i_diag.z += i_rot.z_axis.z + child_mass * (d2 - d.z * d.z);
    }
    Vec3::new(
        1.0 / i_diag.x.max(1e-4),
        1.0 / i_diag.y.max(1e-4),
        1.0 / i_diag.z.max(1e-4),
    )
}

fn estimate_shape_volume(shape: &ColliderShape3D, depth: usize) -> f32 {
    match shape {
        ColliderShape3D::Box { half_extents } => {
            (half_extents[0].abs() * half_extents[1].abs() * half_extents[2].abs()) * 8.0
        }
        ColliderShape3D::Sphere { radius } => {
            let r = radius.abs();
            (4.0 / 3.0) * std::f32::consts::PI * r * r * r
        }
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => {
            let r = radius.abs();
            let h = half_height.abs() * 2.0;
            std::f32::consts::PI * r * r * h + (4.0 / 3.0) * std::f32::consts::PI * r * r * r
        }
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => {
            let r = radius.abs();
            std::f32::consts::PI * r * r * (half_height.abs() * 2.0)
        }
        ColliderShape3D::TriMesh => 1.0,
        ColliderShape3D::ConvexHull(pts) => {
            if pts.len() < 4 {
                0.05
            } else {
                build_convex_hull(pts).volume.max(1e-3)
            }
        }
        ColliderShape3D::Compound(children) => {
            if depth >= crate::shapes::MAX_COMPOUND_DEPTH {
                return 0.1;
            }
            children
                .iter()
                .map(|c| estimate_shape_volume(&c.shape, depth + 1))
                .sum::<f32>()
                .max(1e-3)
        }
    }
}

pub fn world_inv_inertia_tensor(local_inv_inertia: Vec3, rot: Quat) -> Mat3 {
    if local_inv_inertia.length_squared() <= 1e-12 {
        return Mat3::ZERO;
    }
    let r = Mat3::from_quat(rot);
    let scaled_cols = Mat3::from_cols(
        r.x_axis * local_inv_inertia.x,
        r.y_axis * local_inv_inertia.y,
        r.z_axis * local_inv_inertia.z,
    );
    scaled_cols * r.transpose()
}

pub fn apply_lock_rotation(inv_inertia_local: Vec3, lock_rotation: [bool; 3]) -> Vec3 {
    Vec3::new(
        if lock_rotation[0] { 0.0 } else { inv_inertia_local.x },
        if lock_rotation[1] { 0.0 } else { inv_inertia_local.y },
        if lock_rotation[2] { 0.0 } else { inv_inertia_local.z },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quickhull_cube_inertia_matches_analytical_box() {
        let pts = vec![
            Vec3::new(-0.5, -0.5, -0.5),
            Vec3::new(0.5, -0.5, -0.5),
            Vec3::new(0.5, 0.5, -0.5),
            Vec3::new(-0.5, 0.5, -0.5),
            Vec3::new(-0.5, -0.5, 0.5),
            Vec3::new(0.5, -0.5, 0.5),
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(-0.5, 0.5, 0.5),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.1, -0.2, 0.15),
        ];
        let hull = build_convex_hull(&pts);
        assert_eq!(hull.vertices.len(), 8);
        assert!((hull.volume - 1.0).abs() < 1e-3, "vol={}", hull.volume);
        assert!(hull.center_of_mass.length() < 1e-3);
        let expected_inv = 6.0;
        assert!((hull.inv_inertia_unit_mass.x - expected_inv).abs() < 0.05);
        assert!((hull.inv_inertia_unit_mass.y - expected_inv).abs() < 0.05);
        assert!((hull.inv_inertia_unit_mass.z - expected_inv).abs() < 0.05);
        assert!((hull.support(Vec3::new(1.0, 1.0, 1.0)) - Vec3::splat(0.5)).length() < 1e-4);
    }

    #[test]
    fn quickhull_handles_octahedron_and_degenerate_inputs() {
        let octa = vec![
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::ZERO,
        ];
        let hull = build_convex_hull(&octa);
        assert_eq!(hull.vertices.len(), 6);
        assert!((hull.volume - (4.0 / 3.0)).abs() < 1e-3, "vol={}", hull.volume);

        let flat = vec![Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::new(1.0, 0.0, 1.0)];
        let flat_hull = build_convex_hull(&flat);
        assert!(flat_hull.vertices.len() >= 4);
        assert!(flat_hull.volume > 0.0);
    }
}
