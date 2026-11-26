use flopr_core::{
    Collider2D, ColliderShape2D, EngineWorld, EntityMeta, Script, ScriptValue, TileMap2D,
    UiElement, Velocity, find_path_in_tilemap_world, intersect_ray_aabb_2d,
    intersect_ray_circle_2d, intersect_ray_obb_2d, overlap_aabb_aabb_2d, overlap_circle_aabb_2d,
    overlap_circle_circle_2d, overlap_circle_obb_2d, overlap_obb_aabb_2d, raycast_tilemap_dda,
};
use rhai::{Array, Dynamic, Map};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct EntitySnapshot {
    pub id: u64,
    pub name: String,
    pub tag: String,
    pub active: bool,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub col: Option<([f32; 2], [f32; 2], bool, u32, Option<f32>, f32, f32, bool)>,
    pub params: BTreeMap<String, ScriptValue>,
}

#[derive(Clone)]
pub(crate) struct TileMapSnapshot {
    pub id: u64,
    pub name: String,
    pub tag: String,
    pub origin: [f32; 2],
    pub tile_size: [f32; 2],
    pub solid: bool,
    pub solid_tiles: BTreeSet<u32>,
    pub tiles: Arc<BTreeMap<(i32, i32), u32>>,
}

#[derive(Default)]
pub(crate) struct SceneSnapshot {
    pub entities: Vec<EntitySnapshot>,
    pub id_index: HashMap<u64, usize>,
    pub name_index: HashMap<String, usize>,
    pub tilemaps: Vec<TileMapSnapshot>,
    pub ui_values: BTreeMap<String, ScriptValue>,
    pub ui_values_by_id: HashMap<u64, ScriptValue>,
    pub focused_ui: Option<String>,
}

impl SceneSnapshot {
    pub fn get_by_id(&self, id: u64) -> Option<&EntitySnapshot> {
        self.id_index.get(&id).and_then(|&idx| self.entities.get(idx))
    }

    pub fn get_by_name(&self, name: &str) -> Option<&EntitySnapshot> {
        self.name_index
            .get(name)
            .and_then(|&idx| self.entities.get(idx))
    }
}

pub(crate) fn collect_snapshots(world: &EngineWorld) -> Arc<SceneSnapshot> {
    let mut entities = Vec::new();
    let mut tilemaps = Vec::new();
    let mut ui_values = BTreeMap::new();
    let mut ui_values_by_id = HashMap::new();
    for (meta, vel, col, tm, ui, sc) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&Velocity>,
            Option<&Collider2D>,
            Option<&TileMap2D>,
            Option<&UiElement>,
            Option<&Script>,
        )>()
        .iter()
    {
        let active = world.is_entity_active_in_hierarchy(meta.id);
        let wt = world.world_transform(meta.id);
        let c = col.map(|c| {
            let rot_rad = wt.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let is_rotated = matches!(c.shape, ColliderShape2D::Box) && rot_rad.abs() > 1e-4;
            let ox = c.offset[0] * wt.scale[0];
            let oy = c.offset[1] * wt.scale[1];
            let world_offset = if rot_rad.abs() > 1e-4 {
                [ox * cos - oy * sin, ox * sin + oy * cos]
            } else {
                [ox, oy]
            };
            let circle_r = match c.shape {
                ColliderShape2D::Box => None,
                ColliderShape2D::Circle { radius } => {
                    Some((radius * wt.scale[0].abs().max(wt.scale[1].abs())).max(0.5))
                }
            };
            (
                world_offset,
                [
                    c.half_extents[0] * wt.scale[0].abs(),
                    c.half_extents[1] * wt.scale[1].abs(),
                ],
                c.is_trigger,
                c.layer,
                circle_r,
                cos,
                sin,
                is_rotated,
            )
        });
        if let Some(tilemap) = tm {
            if active {
                tilemaps.push(TileMapSnapshot {
                    id: meta.id,
                    name: meta.name.clone(),
                    tag: meta.tag.clone(),
                    origin: [wt.position[0], wt.position[1]],
                    tile_size: [
                        tilemap.tile_size[0].abs() * wt.scale[0].abs(),
                        tilemap.tile_size[1].abs() * wt.scale[1].abs(),
                    ],
                    solid: tilemap.solid,
                    solid_tiles: tilemap.solid_tiles.clone(),
                    tiles: Arc::new(tilemap.tiles.clone()),
                });
            }
        }
        if ui.is_some()
            && let Some(val) = world.get_ui_value_by_id(meta.id)
        {
            ui_values.insert(meta.name.clone(), val.clone());
            ui_values_by_id.insert(meta.id, val);
        }
        let params = sc.map(|s| s.params.clone()).unwrap_or_default();
        entities.push(EntitySnapshot {
            id: meta.id,
            name: meta.name.clone(),
            tag: meta.tag.clone(),
            active,
            pos: wt.position,
            vel: vel.map(|v| v.linear).unwrap_or([0.0, 0.0, 0.0]),
            col: c,
            params,
        });
    }
    entities.sort_by_key(|s| s.id);
    let mut id_index = HashMap::with_capacity(entities.len());
    let mut name_index = HashMap::with_capacity(entities.len());
    for (idx, ent) in entities.iter().enumerate() {
        id_index.insert(ent.id, idx);
        name_index.entry(ent.name.clone()).or_insert(idx);
    }
    tilemaps.sort_by_key(|t| t.id);
    let focused_ui = world.focused_ui_name();
    Arc::new(SceneSnapshot {
        entities,
        id_index,
        name_index,
        tilemaps,
        ui_values,
        ui_values_by_id,
        focused_ui,
    })
}

pub(crate) fn snapshot_to_map(s: &EntitySnapshot) -> Map {
    let mut map = Map::new();
    map.insert("id".into(), Dynamic::from(s.id as i64));
    map.insert("name".into(), Dynamic::from(s.name.clone()));
    map.insert("tag".into(), Dynamic::from(s.tag.clone()));
    map.insert("active".into(), Dynamic::from(s.active));
    map.insert("x".into(), Dynamic::from(s.pos[0] as f64));
    map.insert("y".into(), Dynamic::from(s.pos[1] as f64));
    map.insert("z".into(), Dynamic::from(s.pos[2] as f64));
    map.insert("vx".into(), Dynamic::from(s.vel[0] as f64));
    map.insert("vy".into(), Dynamic::from(s.vel[1] as f64));
    map
}

pub(crate) fn script_raycast(
    snap: &SceneSnapshot,
    self_id: u64,
    ox: f64,
    oy: f64,
    dx: f64,
    dy: f64,
    max_dist: f64,
    mask: u32,
) -> Dynamic {
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-6 || max_dist <= 0.0 {
        return Dynamic::UNIT;
    }
    let origin = [ox as f32, oy as f32];
    let dir = [(dx / len) as f32, (dy / len) as f32];
    let mut best_dist = max_dist as f32;
    let mut best: Option<Map> = None;

    for ent in &snap.entities {
        if !ent.active || ent.id == self_id {
            continue;
        }
        let Some((offset, ext, is_trigger, layer, circle_r, cos, sin, is_rotated)) = ent.col else {
            continue;
        };
        if is_trigger || (layer & mask) == 0 {
            continue;
        }
        let cx = ent.pos[0] + offset[0];
        let cy = ent.pos[1] + offset[1];
        let hit = if let Some(r) = circle_r {
            intersect_ray_circle_2d(origin, dir, [cx, cy], r, best_dist)
        } else if is_rotated {
            intersect_ray_obb_2d(origin, dir, [cx, cy], ext, cos, sin, best_dist)
        } else {
            let min_b = [cx - ext[0], cy - ext[1]];
            let max_b = [cx + ext[0], cy + ext[1]];
            intersect_ray_aabb_2d(origin, dir, min_b, max_b, best_dist)
        };
        if let Some((t, normal)) = hit {
            best_dist = t;
            best = Some(ray_hit_map(
                ent.id,
                &ent.name,
                &ent.tag,
                origin,
                dir,
                t,
                normal,
            ));
        }
    }

    for tm in &snap.tilemaps {
        if !tm.solid || tm.id == self_id {
            continue;
        }
        if let Some((t, normal)) = raycast_tilemap_dda(
            origin,
            dir,
            best_dist,
            tm.origin,
            tm.tile_size,
            &tm.tiles,
            tm.solid,
            &tm.solid_tiles,
        ) {
            best_dist = t;
            best = Some(ray_hit_map(
                tm.id,
                &tm.name,
                &tm.tag,
                origin,
                dir,
                t,
                normal,
            ));
        }
    }

    best.map(Dynamic::from_map).unwrap_or(Dynamic::UNIT)
}

fn ray_hit_map(
    id: u64,
    name: &str,
    tag: &str,
    origin: [f32; 2],
    dir: [f32; 2],
    t: f32,
    normal: [f32; 2],
) -> Map {
    let mut m = Map::new();
    m.insert("id".into(), Dynamic::from(id as i64));
    m.insert("name".into(), Dynamic::from(name.to_string()));
    m.insert("tag".into(), Dynamic::from(tag.to_string()));
    m.insert("x".into(), Dynamic::from((origin[0] + dir[0] * t) as f64));
    m.insert("y".into(), Dynamic::from((origin[1] + dir[1] * t) as f64));
    m.insert("nx".into(), Dynamic::from(normal[0] as f64));
    m.insert("ny".into(), Dynamic::from(normal[1] as f64));
    m.insert("distance".into(), Dynamic::from(t as f64));
    m
}

pub(crate) fn script_overlap_circle(
    snap: &SceneSnapshot,
    self_id: u64,
    cx: f64,
    cy: f64,
    radius: f64,
    mask: u32,
) -> Array {
    if radius <= 0.0 {
        return Array::new();
    }
    let center = [cx as f32, cy as f32];
    let r = radius as f32;
    let mut out = Array::new();
    for ent in &snap.entities {
        if !ent.active || ent.id == self_id {
            continue;
        }
        let Some((offset, ext, _, layer, circle_r, cos, sin, is_rotated)) = ent.col else {
            continue;
        };
        if (layer & mask) == 0 {
            continue;
        }
        let ec = [ent.pos[0] + offset[0], ent.pos[1] + offset[1]];
        let hit = if let Some(er) = circle_r {
            overlap_circle_circle_2d(center, r, ec, er)
        } else if is_rotated {
            overlap_circle_obb_2d(center, r, ec, ext, cos, sin)
        } else {
            overlap_circle_aabb_2d(center, r, ec, ext)
        };
        if hit {
            out.push(Dynamic::from_map(snapshot_to_map(ent)));
        }
    }
    out
}

pub(crate) fn script_overlap_box(
    snap: &SceneSnapshot,
    self_id: u64,
    cx: f64,
    cy: f64,
    hw: f64,
    hh: f64,
    mask: u32,
) -> Array {
    let center = [cx as f32, cy as f32];
    let he = [hw.max(0.0) as f32, hh.max(0.0) as f32];
    let mut out = Array::new();
    for ent in &snap.entities {
        if !ent.active || ent.id == self_id {
            continue;
        }
        let Some((offset, ext, _, layer, circle_r, cos, sin, is_rotated)) = ent.col else {
            continue;
        };
        if (layer & mask) == 0 {
            continue;
        }
        let ec = [ent.pos[0] + offset[0], ent.pos[1] + offset[1]];
        let hit = if let Some(er) = circle_r {
            overlap_circle_aabb_2d(ec, er, center, he)
        } else if is_rotated {
            overlap_obb_aabb_2d(ec, ext, cos, sin, center, he)
        } else {
            overlap_aabb_aabb_2d(center, he, ec, ext)
        };
        if hit {
            out.push(Dynamic::from_map(snapshot_to_map(ent)));
        }
    }
    out
}

pub(crate) fn script_point_query(
    snap: &SceneSnapshot,
    self_id: u64,
    px: f64,
    py: f64,
    mask: u32,
) -> Array {
    script_overlap_box(snap, self_id, px, py, 0.001, 0.001, mask)
}

pub(crate) fn script_find_path(
    snap: &SceneSnapshot,
    tilemap_name: &str,
    sx: f64,
    sy: f64,
    gx: f64,
    gy: f64,
    allow_diagonal: bool,
) -> Array {
    let Some(tm_snap) = snap.tilemaps.iter().find(|t| t.name == tilemap_name) else {
        return Array::new();
    };
    find_path_in_tm_snap(tm_snap, sx, sy, gx, gy, allow_diagonal)
}

pub(crate) fn script_find_path_by_id(
    snap: &SceneSnapshot,
    tilemap_id: u64,
    sx: f64,
    sy: f64,
    gx: f64,
    gy: f64,
    allow_diagonal: bool,
) -> Array {
    let Some(tm_snap) = snap.tilemaps.iter().find(|t| t.id == tilemap_id) else {
        return Array::new();
    };
    find_path_in_tm_snap(tm_snap, sx, sy, gx, gy, allow_diagonal)
}

fn find_path_in_tm_snap(
    tm_snap: &TileMapSnapshot,
    sx: f64,
    sy: f64,
    gx: f64,
    gy: f64,
    allow_diagonal: bool,
) -> Array {
    let tm = TileMap2D {
        tile_size: tm_snap.tile_size,
        solid: tm_snap.solid,
        solid_tiles: tm_snap.solid_tiles.clone(),
        tiles: (*tm_snap.tiles).clone(),
        ..Default::default()
    };
    let pts = find_path_in_tilemap_world(
        tm_snap.origin,
        &tm,
        [sx as f32, sy as f32],
        [gx as f32, gy as f32],
        allow_diagonal,
    );
    let mut out = Array::with_capacity(pts.len());
    for p in pts {
        let mut m = Map::new();
        m.insert("x".into(), Dynamic::from(p[0] as f64));
        m.insert("y".into(), Dynamic::from(p[1] as f64));
        out.push(Dynamic::from_map(m));
    }
    out
}
