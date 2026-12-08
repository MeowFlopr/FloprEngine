use crate::shapes::Aabb3D;
use glam::Vec3;
use std::sync::Arc;

#[derive(Debug, Clone)]
struct BvhNode {
    aabb: Aabb3D,
    left: usize,
    right: usize,
    tri_start: usize,
    tri_count: usize,
}

#[derive(Debug, Clone)]
pub struct TriMeshBvh {
    pub triangles: Arc<[[Vec3; 3]]>,
    pub bounds: Aabb3D,
    nodes: Arc<[BvhNode]>,
}

impl TriMeshBvh {
    pub fn build(triangles: Vec<[Vec3; 3]>) -> Self {
        if triangles.is_empty() {
            let empty = Aabb3D::from_center_half(Vec3::ZERO, Vec3::splat(0.01));
            return Self {
                triangles: Arc::from([]),
                bounds: empty,
                nodes: Arc::from([]),
            };
        }
        let mut tris = triangles;
        let mut nodes = Vec::with_capacity(tris.len() * 2);
        let root_bounds = tri_slice_aabb(&tris);
        let tri_len = tris.len();
        build_recursive(&mut tris, 0, tri_len, &mut nodes);
        Self {
            triangles: Arc::from(tris),
            bounds: root_bounds,
            nodes: Arc::from(nodes),
        }
    }

    pub fn query_aabb(&self, query: Aabb3D, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = Vec::with_capacity(32);
        stack.push(0usize);
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if !node.aabb.intersects(&query) {
                continue;
            }
            if node.tri_count > 0 {
                for i in node.tri_start..(node.tri_start + node.tri_count) {
                    out.push(i);
                }
            } else {
                if node.left != usize::MAX {
                    stack.push(node.left);
                }
                if node.right != usize::MAX {
                    stack.push(node.right);
                }
            }
        }
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<(f32, Vec3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best_t = max_t;
        let mut best_n = Vec3::Y;
        let mut hit = false;
        let mut stack = Vec::with_capacity(32);
        stack.push(0usize);
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if ray_aabb(origin, dir, node.aabb, best_t).is_none() {
                continue;
            }
            if node.tri_count > 0 {
                for tri in &self.triangles[node.tri_start..(node.tri_start + node.tri_count)] {
                    if let Some(t) = ray_tri(origin, dir, tri[0], tri[1], tri[2])
                        && t < best_t
                    {
                        best_t = t;
                        best_n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
                        hit = true;
                    }
                }
            } else {
                if node.left != usize::MAX {
                    stack.push(node.left);
                }
                if node.right != usize::MAX {
                    stack.push(node.right);
                }
            }
        }
        hit.then_some((best_t, best_n))
    }
}

fn tri_aabb(tri: &[Vec3; 3]) -> Aabb3D {
    Aabb3D {
        min: tri[0].min(tri[1]).min(tri[2]),
        max: tri[0].max(tri[1]).max(tri[2]),
    }
}

fn tri_slice_aabb(tris: &[[Vec3; 3]]) -> Aabb3D {
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for t in tris {
        mn = mn.min(t[0]).min(t[1]).min(t[2]);
        mx = mx.max(t[0]).max(t[1]).max(t[2]);
    }
    Aabb3D { min: mn, max: mx }
}

fn build_recursive(
    tris: &mut [[Vec3; 3]],
    start: usize,
    end: usize,
    nodes: &mut Vec<BvhNode>,
) -> usize {
    let count = end - start;
    let aabb = tri_slice_aabb(&tris[start..end]);
    let idx = nodes.len();
    nodes.push(BvhNode {
        aabb,
        left: usize::MAX,
        right: usize::MAX,
        tri_start: start,
        tri_count: count,
    });
    if count <= 4 {
        return idx;
    }

    let size = aabb.size();
    let axis = if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    };
    let mid_coord = aabb.center()[axis];
    let slice = &mut tris[start..end];
    let mut split = 0usize;
    for i in 0..slice.len() {
        let c = (slice[i][0][axis] + slice[i][1][axis] + slice[i][2][axis]) / 3.0;
        if c < mid_coord {
            slice.swap(i, split);
            split += 1;
        }
    }
    if split == 0 || split == count {
        split = count / 2;
    }
    let mid = start + split;
    let left = build_recursive(tris, start, mid, nodes);
    let right = build_recursive(tris, mid, end, nodes);
    nodes[idx].left = left;
    nodes[idx].right = right;
    nodes[idx].tri_count = 0;
    let _ = tri_aabb(&tris[start]);
    idx
}

pub fn ray_aabb(origin: Vec3, dir: Vec3, aabb: Aabb3D, max_t: f32) -> Option<f32> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_t;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-8 {
            if o < aabb.min[axis] || o > aabb.max[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (aabb.min[axis] - o) * inv;
            let mut t2 = (aabb.max[axis] - o) * inv;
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

pub fn ray_tri(origin: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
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

pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;

    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}
