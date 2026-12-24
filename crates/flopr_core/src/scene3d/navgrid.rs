//! Compact bit-packed 2D-XZ navigation grid for baked 3D interiors and floorplans.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

fn default_cell_size() -> f32 {
    0.35
}

/// Bit-packed XZ walkability grid (`1` = walkable, `0` = blocked, LSB-first per byte).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavGrid3D {
    #[serde(default)]
    pub origin: [f32; 2],
    #[serde(default = "default_cell_size")]
    pub cell_size: f32,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub floor_y: f32,
    #[serde(default)]
    pub walkable: Vec<u8>,
}

impl Default for NavGrid3D {
    fn default() -> Self {
        Self {
            origin: [0.0, 0.0],
            cell_size: default_cell_size(),
            width: 0,
            height: 0,
            floor_y: 0.0,
            walkable: Vec::new(),
        }
    }
}

#[derive(Copy, Clone)]
struct OpenNode {
    f: f32,
    g: f32,
    idx: usize,
}

impl PartialEq for OpenNode {
    fn eq(&self, other: &Self) -> bool {
        self.idx == other.idx && self.f.to_bits() == other.f.to_bits()
    }
}

impl Eq for OpenNode {}

impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| self.g.total_cmp(&other.g))
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

const DIRS_8: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

fn octile_dist(ax: i32, az: i32, bx: i32, bz: i32, cell: f32) -> f32 {
    let dx = (ax - bx).abs() as f32;
    let dz = (az - bz).abs() as f32;
    let lo = dx.min(dz);
    let hi = dx.max(dz);
    (lo * std::f32::consts::SQRT_2 + (hi - lo)) * cell
}

impl NavGrid3D {
    pub fn new(
        origin: [f32; 2],
        cell_size: f32,
        width: u32,
        height: u32,
        floor_y: f32,
        default_walkable: bool,
    ) -> Self {
        let total = (width as usize).saturating_mul(height as usize);
        let bytes = total.div_ceil(8);
        let fill = if default_walkable { 0xFF } else { 0x00 };
        let mut walkable = vec![fill; bytes];
        if default_walkable && total % 8 != 0 {
            let rem = total % 8;
            walkable[bytes - 1] = (1u8 << rem) - 1;
        }
        Self {
            origin,
            cell_size: cell_size.max(0.05),
            width,
            height,
            floor_y,
            walkable,
        }
    }

    #[inline]
    pub fn cell_count(&self) -> usize {
        (self.width as usize).saturating_mul(self.height as usize)
    }

    #[inline]
    pub fn in_bounds(&self, cx: i32, cz: i32) -> bool {
        cx >= 0 && cz >= 0 && (cx as u32) < self.width && (cz as u32) < self.height
    }

    #[inline]
    fn idx(&self, cx: u32, cz: u32) -> usize {
        (cz as usize) * (self.width as usize) + (cx as usize)
    }

    #[inline]
    pub fn is_walkable_cell(&self, cx: i32, cz: i32) -> bool {
        if !self.in_bounds(cx, cz) {
            return false;
        }
        let i = self.idx(cx as u32, cz as u32);
        let byte = i >> 3;
        if byte >= self.walkable.len() {
            return false;
        }
        ((self.walkable[byte] >> (i & 7)) & 1) != 0
    }

    #[inline]
    pub fn set_walkable_cell(&mut self, cx: i32, cz: i32, val: bool) {
        if !self.in_bounds(cx, cz) {
            return;
        }
        let i = self.idx(cx as u32, cz as u32);
        let byte = i >> 3;
        if byte >= self.walkable.len() {
            return;
        }
        let mask = 1u8 << (i & 7);
        if val {
            self.walkable[byte] |= mask;
        } else {
            self.walkable[byte] &= !mask;
        }
    }

    pub fn walkable_cell_count(&self) -> usize {
        let total = self.cell_count();
        let mut count = 0usize;
        for cz in 0..self.height {
            for cx in 0..self.width {
                if self.is_walkable_cell(cx as i32, cz as i32) {
                    count += 1;
                }
            }
        }
        count.min(total)
    }

    #[inline]
    pub fn cell_center_world(&self, cx: u32, cz: u32) -> [f32; 3] {
        [
            self.origin[0] + (cx as f32 + 0.5) * self.cell_size,
            self.floor_y,
            self.origin[1] + (cz as f32 + 0.5) * self.cell_size,
        ]
    }

    #[inline]
    pub fn world_to_cell_i32(&self, x: f32, z: f32) -> (i32, i32) {
        let cs = self.cell_size.max(0.05);
        (
            ((x - self.origin[0]) / cs).floor() as i32,
            ((z - self.origin[1]) / cs).floor() as i32,
        )
    }

    #[inline]
    pub fn world_to_cell(&self, x: f32, z: f32) -> Option<(u32, u32)> {
        let (cx, cz) = self.world_to_cell_i32(x, z);
        self.in_bounds(cx, cz).then_some((cx as u32, cz as u32))
    }

    /// Marks every cell whose center lies inside `[min_x..=max_x] x [min_z..=max_z]`,
    /// or every overlapping cell when `conservative_block` is true (`walkable == false`).
    pub fn mark_rect_world(&mut self, min_x: f32, min_z: f32, max_x: f32, max_z: f32, val: bool) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let x0 = min_x.min(max_x);
        let x1 = min_x.max(max_x);
        let z0 = min_z.min(max_z);
        let z1 = min_z.max(max_z);
        let cs = self.cell_size.max(0.05);
        let (cx0, cz0) = self.world_to_cell_i32(x0, z0);
        let (cx1, cz1) = self.world_to_cell_i32(x1, z1);
        let sx = (cx0 - 1).max(0);
        let ex = (cx1 + 1).min(self.width as i32 - 1);
        let sz = (cz0 - 1).max(0);
        let ez = (cz1 + 1).min(self.height as i32 - 1);

        for cz in sz..=ez {
            let cell_z0 = self.origin[1] + cz as f32 * cs;
            let cell_z1 = cell_z0 + cs;
            let cell_zc = cell_z0 + cs * 0.5;
            for cx in sx..=ex {
                let cell_x0 = self.origin[0] + cx as f32 * cs;
                let cell_x1 = cell_x0 + cs;
                let cell_xc = cell_x0 + cs * 0.5;
                let hit = if val {
                    cell_xc >= x0 && cell_xc <= x1 && cell_zc >= z0 && cell_zc <= z1
                } else {
                    cell_x1 > x0 && cell_x0 < x1 && cell_z1 > z0 && cell_z0 < z1
                };
                if hit {
                    self.set_walkable_cell(cx, cz, val);
                }
            }
        }
    }

    /// Shrinks walkable regions by Euclidean `radius_m` from every blocked cell box.
    pub fn erode(&self, radius_m: f32) -> Self {
        let r = radius_m.max(0.0);
        if r <= 1e-4 || self.width == 0 || self.height == 0 {
            return self.clone();
        }
        let cs = self.cell_size.max(0.05);
        let k = (r / cs).ceil() as i32;
        let r2 = r * r;
        let mut out = self.clone();

        for cz in 0..self.height as i32 {
            for cx in 0..self.width as i32 {
                if !self.is_walkable_cell(cx, cz) {
                    continue;
                }
                let mut blocked = false;
                'search: for dz in -k..=k {
                    for dx in -k..=k {
                        if dx == 0 && dz == 0 {
                            continue;
                        }
                        if self.is_walkable_cell(cx + dx, cz + dz) {
                            continue;
                        }
                        // Distance from cell center to nearest point on neighbor blocked cell AABB.
                        let nx = ((dx.abs() as f32) - 0.5).max(0.0) * cs;
                        let nz = ((dz.abs() as f32) - 0.5).max(0.0) * cs;
                        if nx * nx + nz * nz < r2 {
                            blocked = true;
                            break 'search;
                        }
                    }
                }
                if blocked {
                    out.set_walkable_cell(cx, cz, false);
                }
            }
        }
        out
    }

    pub fn is_walkable_world(&self, x: f32, z: f32) -> bool {
        let (cx, cz) = self.world_to_cell_i32(x, z);
        self.is_walkable_cell(cx, cz)
    }

    pub fn nearest_walkable_cell(&self, x: f32, z: f32, max_radius_cells: i32) -> Option<(u32, u32)> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let (bx, bz) = self.world_to_cell_i32(x, z);
        if self.is_walkable_cell(bx, bz) {
            return Some((bx as u32, bz as u32));
        }
        let max_r = max_radius_cells
            .max(0)
            .min(self.width.max(self.height) as i32 + 1);
        let mut best: Option<((u32, u32), f32)> = None;
        for rad in 1..=max_r {
            let mut found_in_ring = false;
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    if dx.abs().max(dz.abs()) != rad {
                        continue;
                    }
                    let cx = bx + dx;
                    let cz = bz + dz;
                    if !self.is_walkable_cell(cx, cz) {
                        continue;
                    }
                    found_in_ring = true;
                    let c = self.cell_center_world(cx as u32, cz as u32);
                    let d2 = (c[0] - x) * (c[0] - x) + (c[2] - z) * (c[2] - z);
                    if best.is_none_or(|b| d2 < b.1) {
                        best = Some(((cx as u32, cz as u32), d2));
                    }
                }
            }
            if found_in_ring && rad > 1 {
                break;
            }
        }
        best.map(|(c, _)| c)
    }

    pub fn nearest_walkable_world(&self, x: f32, z: f32) -> Option<[f32; 3]> {
        if self.is_walkable_world(x, z) {
            return Some([x, self.floor_y, z]);
        }
        let max_r = self.width.max(self.height) as i32 + 1;
        let (cx, cz) = self.nearest_walkable_cell(x, z, max_r)?;
        Some(self.cell_center_world(cx, cz))
    }

    /// Returns a corner-safe BFS reachability mask of length `width * height`.
    pub fn flood_fill_from_cell(&self, start: (u32, u32)) -> Vec<bool> {
        let total = self.cell_count();
        let mut visited = vec![false; total];
        if !self.is_walkable_cell(start.0 as i32, start.1 as i32) {
            return visited;
        }
        let mut q = VecDeque::new();
        let start_idx = self.idx(start.0, start.1);
        visited[start_idx] = true;
        q.push_back(start);

        while let Some((cx, cz)) = q.pop_front() {
            for &(dx, dz) in &DIRS_8 {
                let nx = cx as i32 + dx;
                let nz = cz as i32 + dz;
                if !self.is_walkable_cell(nx, nz) {
                    continue;
                }
                if dx != 0
                    && dz != 0
                    && (!self.is_walkable_cell(cx as i32 + dx, cz as i32)
                        || !self.is_walkable_cell(cx as i32, cz as i32 + dz))
                {
                    continue;
                }
                let ni = self.idx(nx as u32, nz as u32);
                if !visited[ni] {
                    visited[ni] = true;
                    q.push_back((nx as u32, nz as u32));
                }
            }
        }
        visited
    }

    pub fn flood_fill_from_world(&self, x: f32, z: f32) -> (Option<(u32, u32)>, Vec<bool>) {
        let max_r = ((1.25 / self.cell_size.max(0.05)).ceil() as i32).max(2);
        let Some(start) = self.nearest_walkable_cell(x, z, max_r) else {
            return (None, vec![false; self.cell_count()]);
        };
        let mask = self.flood_fill_from_cell(start);
        (Some(start), mask)
    }

    pub fn is_cell_reachable(&self, visited: &[bool], cx: u32, cz: u32) -> bool {
        let i = self.idx(cx, cz);
        visited.get(i).copied().unwrap_or(false)
    }

    pub fn has_line_of_sight_world(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        let dx = b[0] - a[0];
        let dz = b[2] - a[2];
        let dist = (dx * dx + dz * dz).sqrt();
        let step = (self.cell_size * 0.25).max(0.05);
        let steps = (dist / step).ceil().max(1.0) as usize;
        let eps = self.cell_size * 0.12;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let px = a[0] + dx * t;
            let pz = a[2] + dz * t;
            if !self.is_walkable_world(px, pz) {
                return false;
            }
            if i > 0 && i < steps {
                let perp_x = if dist > 1e-4 { -dz / dist * eps } else { 0.0 };
                let perp_z = if dist > 1e-4 { dx / dist * eps } else { 0.0 };
                if !self.is_walkable_world(px + perp_x, pz + perp_z)
                    || !self.is_walkable_world(px - perp_x, pz - perp_z)
                {
                    return false;
                }
            }
        }
        true
    }

    /// 8-directional corner-safe A* with line-of-sight string-pulling smoothing.
    pub fn find_path_world(&self, from: [f32; 3], to: [f32; 3]) -> Vec<[f32; 3]> {
        if self.width == 0 || self.height == 0 {
            return Vec::new();
        }
        let snap_cells = ((1.0 / self.cell_size.max(0.05)).ceil() as i32).max(2);
        let Some(start) = self.nearest_walkable_cell(from[0], from[2], snap_cells) else {
            return Vec::new();
        };
        let Some(goal) = self.nearest_walkable_cell(to[0], to[2], snap_cells) else {
            return Vec::new();
        };

        let start_exact = self.is_walkable_world(from[0], from[2]);
        let goal_exact = self.is_walkable_world(to[0], to[2]);
        let start_pt = if start_exact {
            [from[0], self.floor_y, from[2]]
        } else {
            self.cell_center_world(start.0, start.1)
        };
        let goal_pt = if goal_exact {
            [to[0], self.floor_y, to[2]]
        } else {
            self.cell_center_world(goal.0, goal.1)
        };
        if start == goal {
            return vec![start_pt, goal_pt];
        }

        let total = self.cell_count();
        let w = self.width as usize;
        let start_idx = self.idx(start.0, start.1);
        let goal_idx = self.idx(goal.0, goal.1);

        let mut g_score = vec![f32::INFINITY; total];
        let mut came_from = vec![u32::MAX; total];
        let mut open = BinaryHeap::new();

        g_score[start_idx] = 0.0;
        open.push(OpenNode {
            f: octile_dist(
                start.0 as i32,
                start.1 as i32,
                goal.0 as i32,
                goal.1 as i32,
                self.cell_size,
            ),
            g: 0.0,
            idx: start_idx,
        });

        let mut reached = false;
        while let Some(cur) = open.pop() {
            if cur.idx == goal_idx {
                reached = true;
                break;
            }
            if cur.g > g_score[cur.idx] + 1e-4 {
                continue;
            }
            let cx = (cur.idx % w) as i32;
            let cz = (cur.idx / w) as i32;

            for &(dx, dz) in &DIRS_8 {
                let nx = cx + dx;
                let nz = cz + dz;
                if !self.is_walkable_cell(nx, nz) {
                    continue;
                }
                let is_diag = dx != 0 && dz != 0;
                if is_diag
                    && (!self.is_walkable_cell(cx + dx, cz) || !self.is_walkable_cell(cx, cz + dz))
                {
                    continue;
                }
                let step = if is_diag {
                    self.cell_size * std::f32::consts::SQRT_2
                } else {
                    self.cell_size
                };
                let ni = self.idx(nx as u32, nz as u32);
                let ng = cur.g + step;
                if ng < g_score[ni] - 1e-5 {
                    g_score[ni] = ng;
                    came_from[ni] = cur.idx as u32;
                    let h = octile_dist(nx, nz, goal.0 as i32, goal.1 as i32, self.cell_size);
                    open.push(OpenNode {
                        f: ng + h,
                        g: ng,
                        idx: ni,
                    });
                }
            }
        }

        if !reached {
            return Vec::new();
        }

        let mut raw = Vec::new();
        let mut trace = goal_idx;
        raw.push(trace);
        while trace != start_idx {
            let prev = came_from[trace];
            if prev == u32::MAX {
                return Vec::new();
            }
            trace = prev as usize;
            raw.push(trace);
        }
        raw.reverse();

        let mut path: Vec<[f32; 3]> = raw
            .iter()
            .enumerate()
            .map(|(i, &idx)| {
                if i == 0 {
                    start_pt
                } else if i + 1 == raw.len() {
                    goal_pt
                } else {
                    self.cell_center_world((idx % w) as u32, (idx / w) as u32)
                }
            })
            .collect();

        if path.len() > 2 {
            let mut smoothed = Vec::with_capacity(path.len());
            let mut anchor = 0usize;
            smoothed.push(path[0]);
            while anchor + 1 < path.len() {
                let mut farthest = anchor + 1;
                let mut probe = path.len() - 1;
                while probe > anchor + 1 {
                    if self.has_line_of_sight_world(path[anchor], path[probe]) {
                        farthest = probe;
                        break;
                    }
                    probe -= 1;
                }
                smoothed.push(path[farthest]);
                anchor = farthest;
            }
            path = smoothed;
        }
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navgrid_routes_through_doorway_and_blocks_walls() {
        let mut g = NavGrid3D::new([-5.0, -5.0], 0.5, 20, 20, 0.0, true);
        g.mark_rect_world(-0.25, -5.0, 0.25, 5.0, false);
        g.mark_rect_world(-0.3, -0.75, 0.3, 0.75, true);

        assert!(!g.is_walkable_world(0.0, 3.0));
        assert!(g.is_walkable_world(0.0, 0.0));

        let path = g.find_path_world([-3.0, 0.0, 3.0], [3.0, 0.0, 3.0]);
        assert!(path.len() >= 3, "expected path through doorway, got {path:?}");
        for w in path.windows(2) {
            assert!(g.has_line_of_sight_world(w[0], w[1]), "segment hit wall: {w:?}");
        }
        let nearest = g.nearest_walkable_world(0.0, 3.0).expect("nearest walkable");
        assert!(g.is_walkable_world(nearest[0], nearest[2]));
    }

    #[test]
    fn navgrid_disconnected_returns_empty_and_ron_roundtrips() {
        let mut g = NavGrid3D::new([0.0, 0.0], 0.5, 16, 8, 1.0, true);
        g.mark_rect_world(3.5, 0.0, 4.5, 4.0, false);
        assert!(g.find_path_world([1.0, 1.0, 2.0], [6.5, 1.0, 2.0]).is_empty());

        let encoded = ron::to_string(&g).unwrap();
        let decoded: NavGrid3D = ron::from_str(&encoded).unwrap();
        assert_eq!(decoded, g);
    }

    #[test]
    fn legacy_scene_data_without_nav_grid_deserializes() {
        let legacy = r#"(
            name: "Legacy",
            view_mode: Mode3D,
            ambient_color: (0.2, 0.2, 0.2),
            light_dir: (-0.5, -0.8, -0.4),
            entities: [],
        )"#;
        let scene: crate::SceneData = ron::from_str(legacy).unwrap();
        assert!(scene.nav_grid_3d.is_none());
        let mut world = crate::EngineWorld::new();
        world.load_scene_data(&scene);
        assert!(world.nav_grid_3d.is_none());
    }
}
