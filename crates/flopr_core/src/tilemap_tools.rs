use crate::components::TileMap2D;
use crate::world::EngineWorld;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

pub fn autotile_bitmask(tm: &TileMap2D, col: i32, row: i32, match_tiles: &[u32]) -> u8 {
    let matches_tile = |c: i32, r: i32| -> bool {
        let Some(&tid) = tm.tiles.get(&(c, r)) else {
            return false;
        };
        match_tiles.is_empty() || match_tiles.contains(&tid)
    };
    let mut mask = 0u8;
    if matches_tile(col, row + 1) {
        mask |= 1;
    }
    if matches_tile(col + 1, row) {
        mask |= 2;
    }
    if matches_tile(col, row - 1) {
        mask |= 4;
    }
    if matches_tile(col - 1, row) {
        mask |= 8;
    }
    mask
}

pub fn apply_autotile(tm: &mut TileMap2D, mapping: &[u32; 16], match_tiles: &[u32]) {
    let _ = apply_autotile_with_count(tm, mapping, match_tiles);
}

pub fn apply_autotile_with_count(
    tm: &mut TileMap2D,
    mapping: &[u32; 16],
    match_tiles: &[u32],
) -> usize {
    let mut target_set: Vec<u32> = match_tiles.to_vec();
    for &t in mapping {
        if !target_set.contains(&t) {
            target_set.push(t);
        }
    }
    let coords: Vec<(i32, i32)> = tm
        .tiles
        .iter()
        .filter_map(|(&coord, &tid)| {
            if match_tiles.is_empty() || match_tiles.contains(&tid) || target_set.contains(&tid) {
                Some(coord)
            } else {
                None
            }
        })
        .collect();
    let updates: Vec<((i32, i32), u32)> = coords
        .into_iter()
        .map(|(c, r)| {
            let mask = autotile_bitmask(tm, c, r, &target_set);
            ((c, r), mapping[mask as usize])
        })
        .collect();
    let mut changed = 0usize;
    for (coord, tid) in updates {
        if tm.tiles.insert(coord, tid) != Some(tid) {
            changed += 1;
        }
    }
    changed
}

pub fn apply_autotile_9slice(tm: &mut TileMap2D, tiles: [u32; 9], match_tiles: &[u32]) -> usize {
    let [tl, top, tr, left, center, right, bl, bottom, br] = tiles;
    let mut mapping = [center; 16];
    for mask in 0u8..16 {
        let n = (mask & 1) != 0;
        let e = (mask & 2) != 0;
        let s = (mask & 4) != 0;
        let w = (mask & 8) != 0;
        mapping[mask as usize] = if !n && s {
            if !w && e {
                tl
            } else if w && !e {
                tr
            } else {
                top
            }
        } else if n && !s {
            if !w && e {
                bl
            } else if w && !e {
                br
            } else {
                bottom
            }
        } else if !n && !s {
            if !w && e {
                tl
            } else if w && !e {
                tr
            } else {
                top
            }
        } else if !w && e {
            left
        } else if w && !e {
            right
        } else {
            center
        };
    }
    apply_autotile_with_count(tm, &mapping, match_tiles)
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct AStarNode {
    f: i32,
    g: i32,
    pos: (i32, i32),
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.g.cmp(&self.g))
            .then_with(|| other.pos.cmp(&self.pos))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn heuristic(a: (i32, i32), b: (i32, i32), allow_diagonal: bool) -> i32 {
    let dx = (a.0 - b.0).abs();
    let dy = (a.1 - b.1).abs();
    if allow_diagonal {
        let diag = dx.min(dy);
        let straight = dx.max(dy) - diag;
        diag * 14 + straight * 10
    } else {
        (dx + dy) * 10
    }
}

pub fn find_path_astar_raw(
    tiles: &std::collections::BTreeMap<(i32, i32), u32>,
    solid: bool,
    solid_tiles: &std::collections::BTreeSet<u32>,
    start: (i32, i32),
    goal: (i32, i32),
    allow_diagonal: bool,
    max_nodes: usize,
) -> Option<Vec<(i32, i32)>> {
    let is_tile_solid = |tid: u32| -> bool {
        solid && (solid_tiles.is_empty() || solid_tiles.contains(&tid))
    };
    let is_blocked = |c: i32, r: i32| -> bool {
        tiles.get(&(c, r)).is_some_and(|&tid| is_tile_solid(tid))
    };
    if is_blocked(start.0, start.1) || is_blocked(goal.0, goal.1) {
        return None;
    }
    if start == goal {
        return Some(vec![start]);
    }

    let mut min_c = start.0.min(goal.0) - 16;
    let mut max_c = start.0.max(goal.0) + 16;
    let mut min_r = start.1.min(goal.1) - 16;
    let mut max_r = start.1.max(goal.1) + 16;
    for &(c, r) in tiles.keys() {
        min_c = min_c.min(c - 2);
        max_c = max_c.max(c + 2);
        min_r = min_r.min(r - 2);
        max_r = max_r.max(r + 2);
    }

    let limit = max_nodes.max(1);
    let mut open = BinaryHeap::new();
    let mut came_from: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut g_score: HashMap<(i32, i32), i32> = HashMap::new();
    let mut closed: HashSet<(i32, i32)> = HashSet::new();

    g_score.insert(start, 0);
    open.push(AStarNode {
        f: heuristic(start, goal, allow_diagonal),
        g: 0,
        pos: start,
    });

    let dirs_4: [(i32, i32, i32); 4] = [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10)];
    let dirs_8: [(i32, i32, i32); 8] = [
        (1, 0, 10),
        (-1, 0, 10),
        (0, 1, 10),
        (0, -1, 10),
        (1, 1, 14),
        (1, -1, 14),
        (-1, 1, 14),
        (-1, -1, 14),
    ];

    let mut expanded = 0usize;
    while let Some(curr) = open.pop() {
        if curr.pos == goal {
            let mut path = vec![goal];
            let mut cursor = goal;
            while let Some(&prev) = came_from.get(&cursor) {
                path.push(prev);
                cursor = prev;
                if cursor == start {
                    break;
                }
            }
            path.reverse();
            return Some(path);
        }
        if !closed.insert(curr.pos) {
            continue;
        }
        expanded += 1;
        if expanded >= limit {
            break;
        }
        let dirs: &[(i32, i32, i32)] = if allow_diagonal { &dirs_8 } else { &dirs_4 };
        for &(dc, dr, step_cost) in dirs {
            let nc = curr.pos.0 + dc;
            let nr = curr.pos.1 + dr;
            if nc < min_c || nc > max_c || nr < min_r || nr > max_r {
                continue;
            }
            if is_blocked(nc, nr) {
                continue;
            }
            if dc != 0
                && dr != 0
                && (is_blocked(curr.pos.0 + dc, curr.pos.1)
                    || is_blocked(curr.pos.0, curr.pos.1 + dr))
            {
                continue;
            }
            let tentative_g = curr.g + step_cost;
            if g_score.get(&(nc, nr)).is_none_or(|&prev| tentative_g < prev) {
                g_score.insert((nc, nr), tentative_g);
                came_from.insert((nc, nr), curr.pos);
                open.push(AStarNode {
                    f: tentative_g + heuristic((nc, nr), goal, allow_diagonal),
                    g: tentative_g,
                    pos: (nc, nr),
                });
            }
        }
    }
    None
}

pub fn find_path_astar(
    tm: &TileMap2D,
    start: (i32, i32),
    goal: (i32, i32),
    allow_diagonal: bool,
    max_nodes: usize,
) -> Option<Vec<(i32, i32)>> {
    find_path_astar_raw(
        &tm.tiles,
        tm.solid,
        &tm.solid_tiles,
        start,
        goal,
        allow_diagonal,
        max_nodes,
    )
}

pub fn tile_world_to_cell(origin: [f32; 2], tile_size: [f32; 2], world_pos: [f32; 2]) -> (i32, i32) {
    let tw = tile_size[0].max(1.0);
    let th = tile_size[1].max(1.0);
    let c = ((world_pos[0] - origin[0]) / tw).floor() as i32;
    let r = ((world_pos[1] - origin[1]) / th).floor() as i32;
    (c, r)
}

pub fn cell_to_tile_world(origin: [f32; 2], tile_size: [f32; 2], cell: (i32, i32)) -> [f32; 2] {
    let tw = tile_size[0].max(1.0);
    let th = tile_size[1].max(1.0);
    [
        origin[0] + (cell.0 as f32 + 0.5) * tw,
        origin[1] + (cell.1 as f32 + 0.5) * th,
    ]
}

pub fn find_path_in_tilemap_raw(
    origin: [f32; 2],
    tile_size: [f32; 2],
    solid: bool,
    solid_tiles: &std::collections::BTreeSet<u32>,
    tiles: &std::collections::BTreeMap<(i32, i32), u32>,
    start_world: [f32; 2],
    goal_world: [f32; 2],
    allow_diagonal: bool,
) -> Vec<[f32; 2]> {
    let start_cell = tile_world_to_cell(origin, tile_size, start_world);
    let goal_cell = tile_world_to_cell(origin, tile_size, goal_world);
    let Some(cells) =
        find_path_astar_raw(tiles, solid, solid_tiles, start_cell, goal_cell, allow_diagonal, 8192)
    else {
        return Vec::new();
    };
    cells
        .into_iter()
        .map(|cell| cell_to_tile_world(origin, tile_size, cell))
        .collect()
}

pub fn find_path_in_tilemap_world(
    origin: [f32; 2],
    tm: &TileMap2D,
    start_world: [f32; 2],
    goal_world: [f32; 2],
    allow_diagonal: bool,
) -> Vec<[f32; 2]> {
    find_path_in_tilemap_raw(
        origin,
        tm.tile_size,
        tm.solid,
        &tm.solid_tiles,
        &tm.tiles,
        start_world,
        goal_world,
        allow_diagonal,
    )
}

pub fn find_path_world_by_id(
    world: &EngineWorld,
    tilemap_id: u64,
    start_world: [f32; 2],
    goal_world: [f32; 2],
    allow_diagonal: bool,
) -> Vec<[f32; 2]> {
    let Some(&ent) = world.id_to_entity.get(&tilemap_id) else {
        return Vec::new();
    };
    let Ok(tm) = world.ecs.get::<&TileMap2D>(ent) else {
        return Vec::new();
    };
    let wt = world.world_transform(tilemap_id);
    find_path_in_tilemap_world(
        [wt.position[0], wt.position[1]],
        &tm,
        start_world,
        goal_world,
        allow_diagonal,
    )
}

pub fn find_path_world(
    world: &EngineWorld,
    tilemap_name: &str,
    start_world: [f32; 2],
    goal_world: [f32; 2],
    allow_diagonal: bool,
) -> Vec<[f32; 2]> {
    let Some(id) = world.find_id_by_name(tilemap_name) else {
        return Vec::new();
    };
    find_path_world_by_id(world, id, start_world, goal_world, allow_diagonal)
}

pub fn import_tiled_json(json_str: &str) -> Result<Vec<(String, TileMap2D)>, String> {
    let root: Value = serde_json::from_str(json_str).map_err(|e| format!("Invalid JSON: {e}"))?;
    let tw = root.get("tilewidth").and_then(|v| v.as_f64()).unwrap_or(32.0) as f32;
    let th = root.get("tileheight").and_then(|v| v.as_f64()).unwrap_or(32.0) as f32;
    let firstgid = root
        .get("tilesets")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ts| ts.get("firstgid"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as u32;
    let cols_hint = root
        .get("tilesets")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ts| ts.get("columns"))
        .and_then(|v| v.as_u64())
        .unwrap_or(4) as u32;
    let count_hint = root
        .get("tilesets")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ts| ts.get("tilecount"))
        .and_then(|v| v.as_u64())
        .unwrap_or(16) as u32;
    let rows_hint = count_hint.div_ceil(cols_hint.max(1)).max(1);
    let tileset_img = root
        .get("tilesets")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|ts| ts.get("image"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let layers = root
        .get("layers")
        .and_then(|v| v.as_array())
        .ok_or_else(|| String::from("Tiled JSON missing layers array"))?;

    let mut result = Vec::new();
    for (idx, layer) in layers.iter().enumerate() {
        if layer.get("type").and_then(|v| v.as_str()) != Some("tilelayer") {
            continue;
        }
        let width = layer.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let height = layer.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let Some(data) = layer.get("data").and_then(|v| v.as_array()) else {
            continue;
        };
        let name = layer
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Layer")
            .to_string();
        let mut tm = TileMap2D {
            tile_size: [tw.max(1.0), th.max(1.0)],
            tileset: tileset_img.clone(),
            sheet_grid: [cols_hint.max(1), rows_hint],
            layer: idx as i32,
            ..Default::default()
        };
        for (i, gid_val) in data.iter().enumerate() {
            let raw_gid = gid_val.as_u64().unwrap_or(0) as u32;
            let gid = raw_gid & 0x1FFF_FFFF;
            if gid == 0 || width == 0 {
                continue;
            }
            let c = (i % width) as i32;
            let row_top = i / width;
            let r = if height > 0 {
                (height - 1).saturating_sub(row_top) as i32
            } else {
                -(row_top as i32)
            };
            tm.tiles.insert((c, r), gid.saturating_sub(firstgid));
        }
        result.push((name, tm));
    }
    Ok(result)
}

pub fn import_ldtk_json(json_str: &str) -> Result<Vec<(String, TileMap2D)>, String> {
    let root: Value = serde_json::from_str(json_str).map_err(|e| format!("Invalid JSON: {e}"))?;
    let levels = root
        .get("levels")
        .and_then(|v| v.as_array())
        .ok_or_else(|| String::from("LDtk JSON missing levels array"))?;
    let mut out = Vec::new();
    for (lvl_idx, level) in levels.iter().enumerate() {
        let lvl_name = level
            .get("identifier")
            .and_then(|v| v.as_str())
            .unwrap_or("Level");
        let Some(layers) = level.get("layerInstances").and_then(|v| v.as_array()) else {
            continue;
        };
        for (layer_idx, layer) in layers.iter().enumerate() {
            let grid_size = layer
                .get("__gridSize")
                .and_then(|v| v.as_f64())
                .unwrap_or(16.0) as f32;
            let c_hei = layer.get("__cHei").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let id = layer
                .get("__identifier")
                .and_then(|v| v.as_str())
                .unwrap_or("Layer");
            let tileset = layer
                .get("__tilesetRelPath")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut tm = TileMap2D {
                tile_size: [grid_size.max(1.0), grid_size.max(1.0)],
                tileset,
                layer: (layers.len().saturating_sub(1 + layer_idx)) as i32,
                ..Default::default()
            };
            let tiles_arr = layer
                .get("gridTiles")
                .and_then(|v| v.as_array())
                .filter(|a| !a.is_empty())
                .or_else(|| layer.get("autoLayerTiles").and_then(|v| v.as_array()));
            let Some(tiles) = tiles_arr else {
                continue;
            };
            for tile in tiles {
                let Some(px) = tile.get("px").and_then(|v| v.as_array()) else {
                    continue;
                };
                if px.len() < 2 {
                    continue;
                }
                let x = px[0].as_f64().unwrap_or(0.0) as f32;
                let y = px[1].as_f64().unwrap_or(0.0) as f32;
                let tid = tile.get("t").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let c = (x / grid_size.max(1.0)).floor() as i32;
                let row_top = (y / grid_size.max(1.0)).floor() as i32;
                let r = if c_hei > 0 { c_hei - 1 - row_top } else { -row_top };
                tm.tiles.insert((c, r), tid);
            }
            if !tm.tiles.is_empty() {
                let key = if levels.len() > 1 {
                    format!("{lvl_name}_{id}_{lvl_idx}")
                } else {
                    format!("{lvl_name}_{id}")
                };
                out.push((key, tm));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autotile_9slice_assigns_corners_edges_and_interior() {
        let mut tm = TileMap2D::default();
        for c in 0..=2 {
            for r in 0..=2 {
                tm.tiles.insert((c, r), 99);
            }
        }
        let tiles = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        let changed = apply_autotile_9slice(&mut tm, tiles, &[99]);
        assert_eq!(changed, 9);
        assert_eq!(tm.tiles[&(0, 2)], 1);
        assert_eq!(tm.tiles[&(1, 2)], 2);
        assert_eq!(tm.tiles[&(2, 2)], 3);
        assert_eq!(tm.tiles[&(0, 1)], 4);
        assert_eq!(tm.tiles[&(1, 1)], 5);
        assert_eq!(tm.tiles[&(2, 1)], 6);
        assert_eq!(tm.tiles[&(0, 0)], 7);
        assert_eq!(tm.tiles[&(1, 0)], 8);
        assert_eq!(tm.tiles[&(2, 0)], 9);
    }
}
