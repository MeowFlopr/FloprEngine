use crate::components::Transform;
use crate::scene3d::terrain3d::Terrain3D;
use flopr_physics3d::{Aabb3D, BodyState3D, TriMeshBvh, overlap_sphere_with_meshes_3d, raycast_3d};
use std::sync::Arc;
use glam::Vec3;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nav3DConfig {
    pub cell_size: f32,
    pub agent_radius: f32,
    pub agent_height: f32,
    pub max_step_height: f32,
    pub max_slope_deg: f32,
    pub mask: u32,
    pub max_nodes: usize,
    pub allow_diagonal: bool,
    pub smooth: bool,
}

impl Default for Nav3DConfig {
    fn default() -> Self {
        Self {
            cell_size: 0.5,
            agent_radius: 0.35,
            agent_height: 1.6,
            max_step_height: 0.55,
            max_slope_deg: 48.0,
            mask: u32::MAX,
            max_nodes: 4096,
            allow_diagonal: true,
            smooth: true,
        }
    }
}

impl Nav3DConfig {
    fn sanitized(self) -> Self {
        Self {
            cell_size: self.cell_size.clamp(0.15, 4.0),
            agent_radius: self.agent_radius.clamp(0.1, 2.0),
            agent_height: self.agent_height.clamp(0.4, 4.0),
            max_step_height: self.max_step_height.clamp(0.05, 2.5),
            max_slope_deg: self.max_slope_deg.clamp(10.0, 80.0),
            mask: self.mask,
            max_nodes: self.max_nodes.clamp(64, 16384),
            allow_diagonal: self.allow_diagonal,
            smooth: self.smooth,
        }
    }
}

#[derive(Copy, Clone)]
struct OpenNode3D {
    f: f32,
    g: f32,
    coord: (i32, i32),
}

impl PartialEq for OpenNode3D {
    fn eq(&self, other: &Self) -> bool {
        self.coord == other.coord && self.f.to_bits() == other.f.to_bits()
    }
}

impl Eq for OpenNode3D {}

impl Ord for OpenNode3D {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| self.g.total_cmp(&other.g))
            .then_with(|| self.coord.cmp(&other.coord))
    }
}

impl PartialOrd for OpenNode3D {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn octile_dist_xz(a: (i32, i32), b: (i32, i32), cell: f32) -> f32 {
    let dx = (a.0 - b.0).abs() as f32;
    let dz = (a.1 - b.1).abs() as f32;
    let lo = dx.min(dz);
    let hi = dx.max(dz);
    (lo * std::f32::consts::SQRT_2 + (hi - lo)) * cell
}

fn terrain_height_at_world(
    tr: &Transform,
    terrain: &Terrain3D,
    wx: f32,
    wz: f32,
    min_normal_y: f32,
) -> Option<f32> {
    let sx = tr.scale[0].abs().max(0.01);
    let sy = tr.scale[1];
    let sz = tr.scale[2].abs().max(0.01);
    let lx = (wx - tr.position[0]) / sx;
    let lz = (wz - tr.position[2]) / sz;
    let hw = terrain.width.abs() * 0.5;
    let hd = terrain.depth.abs() * 0.5;
    if lx < -hw || lx > hw || lz < -hd || lz > hd {
        return None;
    }
    let h0 = tr.position[1] + terrain.sample_height_local(lx, lz) * sy;
    let eps = 0.25_f32.min(hw.max(0.05)).min(hd.max(0.05));
    let hpx = tr.position[1] + terrain.sample_height_local((lx + eps).min(hw), lz) * sy;
    let hmx = tr.position[1] + terrain.sample_height_local((lx - eps).max(-hw), lz) * sy;
    let hpz = tr.position[1] + terrain.sample_height_local(lx, (lz + eps).min(hd)) * sy;
    let hmz = tr.position[1] + terrain.sample_height_local(lx, (lz - eps).max(-hd)) * sy;
    let dx = (hpx - hmx) / ((2.0 * eps * sx).max(0.01));
    let dz = (hpz - hmz) / ((2.0 * eps * sz).max(0.01));
    let ny = 1.0 / (1.0 + dx * dx + dz * dz).sqrt();
    (ny >= min_normal_y).then_some(h0)
}

fn sample_walkable_ground_3d(
    static_bodies: &NavBodies<'_>,
    terrains: &[(Transform, Terrain3D)],
    wx: f32,
    wz: f32,
    ref_y: f32,
    cfg: &Nav3DConfig,
) -> Option<f32> {
    let min_ny = cfg.max_slope_deg.to_radians().cos();
    let max_diff = cfg.max_step_height + 0.05;
    let mut best_y: Option<f32> = None;

    let origin = Vec3::new(wx, ref_y + cfg.max_step_height + 0.15, wz);
    let ray_len = cfg.max_step_height * 2.0 + 1.5;
    if let Some(hit) = raycast_3d(
        &static_bodies.bodies,
        static_bodies.trimeshes,
        origin,
        Vec3::NEG_Y,
        ray_len,
        cfg.mask,
        None,
        false,
    ) && hit.normal[1] >= min_ny
        && (hit.point[1] - ref_y).abs() <= max_diff
    {
        best_y = Some(hit.point[1]);
    }

    for (tr, terrain) in terrains {
        if let Some(ty) = terrain_height_at_world(tr, terrain, wx, wz, min_ny)
            && (ty - ref_y).abs() <= max_diff
        {
            best_y = Some(match best_y {
                Some(prev) => prev.max(ty),
                None => ty,
            });
        }
    }

    best_y
}

struct NavBodies<'a> {
    bodies: Vec<BodyState3D>,
    trimeshes: &'a [Arc<TriMeshBvh>],
}

fn filter_static_bodies(bodies: &[BodyState3D], mask: u32) -> Vec<BodyState3D> {
    bodies
        .iter()
        .filter(|b| !b.is_dynamic && !b.collider.is_trigger && (b.collider.layer & mask) != 0)
        .cloned()
        .collect()
}

fn has_agent_clearance_3d(
    static_bodies: &NavBodies<'_>,
    wx: f32,
    ground_y: f32,
    wz: f32,
    cfg: &Nav3DConfig,
) -> bool {
    let r = cfg.agent_radius;
    let foot_lift = (cfg.max_step_height * 0.5).clamp(0.12, 0.35);
    let y_low = ground_y + foot_lift + r;
    let y_high = (ground_y + cfg.agent_height - r).max(y_low);
    let min_obstacle_top = ground_y + 0.08;
    let probe_aabb = Aabb3D::from_center_half(
        Vec3::new(wx, (y_low + y_high) * 0.5, wz),
        Vec3::new(r + 0.1, (y_high - y_low) * 0.5 + r + 0.1, r + 0.1),
    );
    let nearby: Vec<BodyState3D> = static_bodies.bodies
        .iter()
        .filter(|b| b.aabb.max.y > min_obstacle_top && b.aabb.intersects(&probe_aabb))
        .cloned()
        .collect();
    if nearby.is_empty() {
        return true;
    }

    let mut heights = [y_low, y_high, 0.0];
    let mut count = if (y_high - y_low).abs() > 0.02 { 2 } else { 1 };
    if y_high - y_low > r * 1.5 {
        heights[2] = (y_low + y_high) * 0.5;
        count = 3;
    }
    for &py in &heights[..count] {
        if !overlap_sphere_with_meshes_3d(
            &nearby,
            static_bodies.trimeshes,
            Vec3::new(wx, py, wz),
            r,
            cfg.mask,
            false,
        ).is_empty() {
            return false;
        }
    }
    true
}

fn evaluate_cell_3d(
    static_bodies: &NavBodies<'_>,
    terrains: &[(Transform, Terrain3D)],
    wx: f32,
    wz: f32,
    ref_y: f32,
    require_ground: bool,
    cfg: &Nav3DConfig,
) -> Option<f32> {
    let ground_y = if require_ground {
        sample_walkable_ground_3d(static_bodies, terrains, wx, wz, ref_y, cfg)?
    } else {
        ref_y
    };
    has_agent_clearance_3d(static_bodies, wx, ground_y, wz, cfg).then_some(ground_y)
}

pub fn is_walkable_3d_raw(
    bodies: &[BodyState3D],
    terrains: &[(Transform, Terrain3D)],
    pos: [f32; 3],
    config: Nav3DConfig,
) -> Option<f32> {
    is_walkable_3d_with_meshes(bodies, &[], terrains, pos, config)
}

pub fn is_walkable_3d_with_meshes(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    terrains: &[(Transform, Terrain3D)],
    pos: [f32; 3],
    config: Nav3DConfig,
) -> Option<f32> {
    let cfg = config.sanitized();
    let static_bodies = NavBodies {
        bodies: filter_static_bodies(bodies, cfg.mask),
        trimeshes,
    };
    let ground_y = sample_walkable_ground_3d(&static_bodies, terrains, pos[0], pos[2], pos[1], &cfg)
        .unwrap_or(pos[1]);
    has_agent_clearance_3d(&static_bodies, pos[0], ground_y, pos[2], &cfg).then_some(ground_y)
}

fn has_line_of_sight_3d(
    static_bodies: &NavBodies<'_>,
    terrains: &[(Transform, Terrain3D)],
    a: [f32; 3],
    b: [f32; 3],
    require_ground: bool,
    cfg: &Nav3DConfig,
) -> bool {
    let dx = b[0] - a[0];
    let dz = b[2] - a[2];
    let dist_xz = (dx * dx + dz * dz).sqrt();
    let step = (cfg.cell_size * 0.5).max(0.12);
    let steps = (dist_xz / step).ceil().max(1.0) as usize;
    let max_tan = cfg.max_slope_deg.to_radians().tan();
    let mut prev_y = a[1];

    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let wx = a[0] + dx * t;
        let wz = a[2] + dz * t;
        let Some(next_y) =
            evaluate_cell_3d(static_bodies, terrains, wx, wz, prev_y, require_ground, cfg)
        else {
            return false;
        };
        let step_dist = dist_xz / steps as f32;
        if (next_y - prev_y).abs() > cfg.max_step_height
            || (step_dist > 1e-4 && (next_y - prev_y).abs() / step_dist > max_tan)
        {
            return false;
        }
        prev_y = next_y;
    }
    true
}

pub fn find_path_3d_raw(
    bodies: &[BodyState3D],
    terrains: &[(Transform, Terrain3D)],
    start: [f32; 3],
    goal: [f32; 3],
    config: Nav3DConfig,
) -> Option<Vec<[f32; 3]>> {
    find_path_3d_with_meshes(bodies, &[], terrains, start, goal, config)
}

pub fn find_path_3d_with_meshes(
    bodies: &[BodyState3D],
    trimeshes: &[Arc<TriMeshBvh>],
    terrains: &[(Transform, Terrain3D)],
    start: [f32; 3],
    goal: [f32; 3],
    config: Nav3DConfig,
) -> Option<Vec<[f32; 3]>> {
    let cfg = config.sanitized();
    let static_bodies = NavBodies {
        bodies: filter_static_bodies(bodies, cfg.mask),
        trimeshes,
    };

    let start_ground =
        sample_walkable_ground_3d(&static_bodies, terrains, start[0], start[2], start[1], &cfg);
    let goal_ground =
        sample_walkable_ground_3d(&static_bodies, terrains, goal[0], goal[2], goal[1], &cfg);
    let require_ground = start_ground.is_some() || goal_ground.is_some();
    let start_y = start_ground.unwrap_or(start[1]);

    if !has_agent_clearance_3d(&static_bodies, start[0], start_y, start[2], &cfg) {
        return None;
    }

    let cell = cfg.cell_size;
    let cell_center = |c: (i32, i32)| -> (f32, f32) {
        (start[0] + c.0 as f32 * cell, start[2] + c.1 as f32 * cell)
    };
    let raw_goal = (
        ((goal[0] - start[0]) / cell).round() as i32,
        ((goal[2] - start[2]) / cell).round() as i32,
    );
    if raw_goal == (0, 0) {
        let end_y = goal_ground.unwrap_or(start_y);
        return Some(vec![[start[0], start_y, start[2]], [goal[0], end_y, goal[2]]]);
    }

    let goal_ref_y = goal_ground.unwrap_or(goal[1]);
    let mut goal_cell = raw_goal;
    let mut goal_snapped = false;
    let (gx, gz) = cell_center(goal_cell);
    if evaluate_cell_3d(
        &static_bodies,
        terrains,
        gx,
        gz,
        goal_ref_y,
        require_ground,
        &cfg,
    )
    .is_none()
    {
        let mut best: Option<((i32, i32), f32)> = None;
        for rad in 1..=2_i32 {
            for dx in -rad..=rad {
                for dz in -rad..=rad {
                    if dx.abs().max(dz.abs()) != rad {
                        continue;
                    }
                    let cand = (raw_goal.0 + dx, raw_goal.1 + dz);
                    let (cx, cz) = cell_center(cand);
                    if evaluate_cell_3d(
                        &static_bodies,
                        terrains,
                        cx,
                        cz,
                        goal_ref_y,
                        require_ground,
                        &cfg,
                    )
                    .is_some()
                    {
                        let d2 = (cx - goal[0]).powi(2) + (cz - goal[2]).powi(2);
                        if best.is_none_or(|b| d2 < b.1) {
                            best = Some((cand, d2));
                        }
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        goal_cell = best?.0;
        goal_snapped = true;
    }

    let pad = 24_i32;
    let min_x = 0.min(goal_cell.0) - pad;
    let max_x = 0.max(goal_cell.0) + pad;
    let min_z = 0.min(goal_cell.1) - pad;
    let max_z = 0.max(goal_cell.1) + pad;

    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<(i32, i32), f32> = HashMap::new();
    let mut came_from: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut cell_y: HashMap<(i32, i32), f32> = HashMap::new();
    let mut walk_cache: HashMap<(i32, i32, i32), Option<f32>> = HashMap::new();

    g_score.insert((0, 0), 0.0);
    cell_y.insert((0, 0), start_y);
    open.push(OpenNode3D {
        f: octile_dist_xz((0, 0), goal_cell, cell),
        g: 0.0,
        coord: (0, 0),
    });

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
    let dirs = if cfg.allow_diagonal {
        &DIRS_8[..]
    } else {
        &DIRS_8[..4]
    };
    let max_tan = cfg.max_slope_deg.to_radians().tan();
    let mut expanded = 0usize;
    let mut reached = false;

    while let Some(cur) = open.pop() {
        if cur.coord == goal_cell {
            reached = true;
            break;
        }
        if cur.g > g_score.get(&cur.coord).copied().unwrap_or(f32::INFINITY) + 1e-4 {
            continue;
        }
        expanded += 1;
        if expanded >= cfg.max_nodes {
            break;
        }
        let cur_y = cell_y.get(&cur.coord).copied().unwrap_or(start_y);
        let cur_yb = (cur_y * 4.0).round() as i32;

        for &(dx, dz) in dirs {
            let nb = (cur.coord.0 + dx, cur.coord.1 + dz);
            if nb.0 < min_x || nb.0 > max_x || nb.1 < min_z || nb.1 > max_z {
                continue;
            }
            let step_dist = if dx != 0 && dz != 0 {
                cell * std::f32::consts::SQRT_2
            } else {
                cell
            };
            let is_diag = dx != 0 && dz != 0;

            let mut probe = |coord: (i32, i32)| -> Option<f32> {
                let key = (coord.0, coord.1, cur_yb);
                if let Some(&cached) = walk_cache.get(&key) {
                    return cached;
                }
                let (wx, wz) = cell_center(coord);
                let res = evaluate_cell_3d(
                    &static_bodies,
                    terrains,
                    wx,
                    wz,
                    cur_y,
                    require_ground,
                    &cfg,
                );
                walk_cache.insert(key, res);
                res
            };

            if is_diag {
                let Some(ya) = probe((cur.coord.0 + dx, cur.coord.1)) else {
                    continue;
                };
                let Some(yb) = probe((cur.coord.0, cur.coord.1 + dz)) else {
                    continue;
                };
                if (ya - cur_y).abs() > cfg.max_step_height
                    || (yb - cur_y).abs() > cfg.max_step_height
                {
                    continue;
                }
            }

            let Some(next_y) = probe(nb) else {
                continue;
            };
            let dy = (next_y - cur_y).abs();
            if dy > cfg.max_step_height || (step_dist > 1e-4 && dy / step_dist > max_tan) {
                continue;
            }

            let ng = cur.g + step_dist + dy * 0.25;
            if ng < g_score.get(&nb).copied().unwrap_or(f32::INFINITY) - 1e-5 {
                g_score.insert(nb, ng);
                came_from.insert(nb, cur.coord);
                cell_y.insert(nb, next_y);
                open.push(OpenNode3D {
                    f: ng + octile_dist_xz(nb, goal_cell, cell),
                    g: ng,
                    coord: nb,
                });
            }
        }
    }

    if !reached {
        return None;
    }

    let mut coords = Vec::new();
    let mut trace = goal_cell;
    coords.push(trace);
    while trace != (0, 0) {
        trace = *came_from.get(&trace)?;
        coords.push(trace);
    }
    coords.reverse();

    let mut path: Vec<[f32; 3]> = coords
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let (wx, wz) = cell_center(c);
            let wy = cell_y.get(&c).copied().unwrap_or(start_y);
            if i == 0 {
                [start[0], wy, start[2]]
            } else if i + 1 == coords.len() && !goal_snapped {
                [goal[0], wy, goal[2]]
            } else {
                [wx, wy, wz]
            }
        })
        .collect();

    if cfg.smooth && path.len() > 2 {
        let mut smoothed = Vec::with_capacity(path.len());
        let mut anchor = 0usize;
        smoothed.push(path[0]);
        while anchor + 1 < path.len() {
            let mut farthest = anchor + 1;
            let mut probe = path.len() - 1;
            while probe > anchor + 1 {
                if has_line_of_sight_3d(
                    &static_bodies,
                    terrains,
                    path[anchor],
                    path[probe],
                    require_ground,
                    &cfg,
                ) {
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

    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_physics3d::{Collider3D, ColliderShape3D};
    use glam::Quat;

    fn static_box(id: u64, pos: [f32; 3], half: [f32; 3]) -> BodyState3D {
        let p = Vec3::from_array(pos);
        let mut b = BodyState3D {
            id,
            pos: p,
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            vel: Vec3::ZERO,
            ang_vel: Vec3::ZERO,
            collider: Collider3D {
                shape: ColliderShape3D::Box {
                    half_extents: half,
                },
                is_static: true,
                ..Default::default()
            },
            inv_mass: 0.0,
            inv_inertia_local: Vec3::ZERO,
            inv_inertia_world: glam::Mat3::ZERO,
            gravity_scale: 0.0,
            damping: 0.0,
            angular_damping: 0.0,
            max_speed: 0.0,
            lock_rotation: [true; 3],
            allow_sleep: false,
            is_sleeping: false,
            sleep_timer: 0.0,
            is_dynamic: false,
            is_kinematic: false,
            is_grounded: true,
            trimesh_idx: None,
            aabb: Aabb3D::from_center_half(p, Vec3::from_array(half)),
        };
        b.recompute_aabb(None);
        b
    }

    #[test]
    fn nav3d_routes_around_solid_wall_cleanly() {
        let bodies = vec![
            static_box(1, [0.0, -0.5, 0.0], [12.0, 0.5, 12.0]),
            static_box(2, [0.0, 1.0, 0.0], [0.4, 1.0, 2.5]),
        ];
        let path = find_path_3d_raw(
            &bodies,
            &[],
            [-3.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            Nav3DConfig::default(),
        )
        .expect("should find path around wall");

        assert!(path.len() >= 3, "expected detour around wall, got {path:?}");
        assert!((path[0][0] - (-3.0)).abs() < 1e-3);
        assert!((path.last().unwrap()[0] - 3.0).abs() < 1e-3);
        let max_abs_z = path.iter().map(|p| p[2].abs()).fold(0.0_f32, f32::max);
        assert!(max_abs_z > 2.4, "expected detour beyond wall half-extent 2.5: {path:?}");
        for w in path.windows(2) {
            let mid_x = (w[0][0] + w[1][0]) * 0.5;
            let mid_z = (w[0][2] + w[1][2]) * 0.5;
            assert!(
                mid_x.abs() > 0.35 || mid_z.abs() > 2.45,
                "segment clipped wall: {w:?}"
            );
        }
    }

    #[test]
    fn nav3d_climbs_low_step_and_blocks_tall_wall() {
        let bodies = vec![
            static_box(1, [0.0, -0.5, 0.0], [10.0, 0.5, 10.0]),
            static_box(2, [3.0, 0.15, 0.0], [2.5, 0.15, 4.0]),
        ];
        let path = find_path_3d_raw(
            &bodies,
            &[],
            [-2.0, 0.0, 0.0],
            [3.5, 0.3, 0.0],
            Nav3DConfig::default(),
        )
        .expect("should step onto 0.3m platform");
        assert!((path.last().unwrap()[1] - 0.3).abs() < 0.05);

        let sealed_bodies = vec![
            static_box(1, [0.0, -0.5, 0.0], [10.0, 0.5, 10.0]),
            static_box(2, [0.0, 1.5, 10.0], [10.0, 1.5, 0.4]),
            static_box(3, [0.0, 1.5, -10.0], [10.0, 1.5, 0.4]),
            static_box(4, [0.0, 1.5, 0.0], [0.4, 1.5, 10.0]),
            static_box(5, [10.0, 1.5, 0.0], [0.4, 1.5, 10.0]),
            static_box(6, [-10.0, 1.5, 0.0], [0.4, 1.5, 10.0]),
        ];
        assert!(
            find_path_3d_raw(
                &sealed_bodies,
                &[],
                [-3.0, 0.0, 0.0],
                [3.0, 0.0, 0.0],
                Nav3DConfig::default(),
            )
            .is_none()
        );
    }

    #[test]
    fn nav3d_follows_terrain3d_elevation_around_obstacle() {
        let terrain = Terrain3D {
            width: 20.0,
            depth: 20.0,
            height_scale: 1.5,
            resolution_x: 32,
            resolution_z: 32,
            noise_frequency: 0.15,
            octaves: 2,
            ..Default::default()
        };
        let tr = Transform::default();
        let obstacle_y = terrain.sample_height_local(0.0, 0.0);
        let bodies = vec![static_box(1, [0.0, obstacle_y + 1.0, 0.0], [0.5, 1.2, 1.8])];
        let start_y = terrain.sample_height_local(-4.0, 0.0);
        let goal_y = terrain.sample_height_local(4.0, 0.0);

        let path = find_path_3d_raw(
            &bodies,
            &[(tr, terrain)],
            [-4.0, start_y, 0.0],
            [4.0, goal_y, 0.0],
            Nav3DConfig::default(),
        )
        .expect("should navigate terrain around rock");
        assert!(path.iter().any(|p| p[2].abs() > 1.7));
        assert!((path.last().unwrap()[1] - goal_y).abs() < 0.25);
    }
}
