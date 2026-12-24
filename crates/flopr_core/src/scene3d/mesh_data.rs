use glam::{Vec2, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshVertex3D {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

impl Default for MeshVertex3D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
            joints: [0; 4],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeshData3D {
    pub vertices: Vec<MeshVertex3D>,
    pub indices: Vec<u32>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

impl Default for MeshData3D {
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
        }
    }
}

impl MeshData3D {
    pub fn recompute_bounds(&mut self) {
        let (min_b, max_b) = compute_aabb(&self.vertices);
        self.aabb_min = min_b;
        self.aabb_max = max_b;
    }

    pub fn recompute_normals(&mut self) {
        compute_vertex_normals(&mut self.vertices, &self.indices);
    }

    pub fn recompute_tangents(&mut self) {
        compute_tangents(&mut self.vertices, &self.indices);
    }
}

pub fn compute_vertex_normals(vertices: &mut [MeshVertex3D], indices: &[u32]) {
    let n = vertices.len();
    if n == 0 {
        return;
    }
    let mut accum = vec![Vec3::ZERO; n];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let face = (p1 - p0).cross(p2 - p0);
        if face.length_squared() <= 1e-12 {
            continue;
        }
        accum[i0] += face;
        accum[i1] += face;
        accum[i2] += face;
    }
    for (v, acc) in vertices.iter_mut().zip(accum) {
        v.normal = if acc.length_squared() > 1e-12 {
            acc.normalize().to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
}

pub fn compute_aabb(vertices: &[MeshVertex3D]) -> ([f32; 3], [f32; 3]) {
    if vertices.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    let mut min_v = Vec3::splat(f32::INFINITY);
    let mut max_v = Vec3::splat(f32::NEG_INFINITY);
    for v in vertices {
        let p = Vec3::from_array(v.position);
        min_v = min_v.min(p);
        max_v = max_v.max(p);
    }
    (min_v.to_array(), max_v.to_array())
}

pub fn compute_tangents(vertices: &mut [MeshVertex3D], indices: &[u32]) {
    let n = vertices.len();
    if n == 0 || indices.len() < 3 {
        return;
    }
    let mut tan1 = vec![Vec3::ZERO; n];
    let mut tan2 = vec![Vec3::ZERO; n];

    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let w0 = Vec2::from_array(vertices[i0].uv);
        let w1 = Vec2::from_array(vertices[i1].uv);
        let w2 = Vec2::from_array(vertices[i2].uv);

        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let du1 = w1.x - w0.x;
        let dv1 = w1.y - w0.y;
        let du2 = w2.x - w0.x;
        let dv2 = w2.y - w0.y;

        let denom = du1 * dv2 - du2 * dv1;
        if denom.abs() < 1e-8 {
            continue;
        }
        let r = 1.0 / denom;
        let sdir = (e1 * dv2 - e2 * dv1) * r;
        let tdir = (e2 * du1 - e1 * du2) * r;

        tan1[i0] += sdir;
        tan1[i1] += sdir;
        tan1[i2] += sdir;
        tan2[i0] += tdir;
        tan2[i1] += tdir;
        tan2[i2] += tdir;
    }

    for (i, v) in vertices.iter_mut().enumerate() {
        let norm = Vec3::from_array(v.normal).normalize_or_zero();
        let t = tan1[i];
        let ortho = t - norm * norm.dot(t);
        if ortho.length_squared() > 1e-8 {
            let dir = ortho.normalize();
            let w = if norm.cross(t).dot(tan2[i]) < 0.0 {
                -1.0
            } else {
                1.0
            };
            v.tangent = [dir.x, dir.y, dir.z, w];
        } else {
            let fallback_axis = if norm.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
            let dir = norm.cross(fallback_axis).normalize_or_zero();
            v.tangent = [dir.x, dir.y, dir.z, 1.0];
        }
    }
}

pub fn ray_aabb_intersect(
    origin: Vec3,
    dir: Vec3,
    min: Vec3,
    max: Vec3,
    max_t: f32,
) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;

    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-8 {
            if o < min[axis] || o > max[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min[axis] - o) * inv;
            let mut t2 = (max[axis] - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

pub fn ray_triangle_intersect(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-7 {
        return None;
    }
    let f = 1.0 / a;
    let s = origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > 1e-5 { Some(t) } else { None }
}

pub fn ray_mesh_intersect(
    origin: Vec3,
    dir: Vec3,
    mesh: &MeshData3D,
    max_t: f32,
) -> Option<(f32, [f32; 3])> {
    let min_b = Vec3::from_array(mesh.aabb_min);
    let max_b = Vec3::from_array(mesh.aabb_max);
    ray_aabb_intersect(origin, dir, min_b, max_b, max_t)?;

    let mut best_t = max_t;
    let mut best_normal = [0.0, 1.0, 0.0];
    let mut hit = false;

    for tri in mesh.indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(mesh.vertices[i0].position);
        let p1 = Vec3::from_array(mesh.vertices[i1].position);
        let p2 = Vec3::from_array(mesh.vertices[i2].position);
        if let Some(t) = ray_triangle_intersect(origin, dir, p0, p1, p2)
            && t < best_t
        {
            best_t = t;
            best_normal = (p1 - p0).cross(p2 - p0).normalize_or_zero().to_array();
            hit = true;
        }
    }

    hit.then_some((best_t, best_normal))
}
