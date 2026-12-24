//! Read-only per-tick world snapshot built before Rhai callbacks so script queries never alias ECS mutations.

use flopr_core::{
    ActiveInteractableInfo, BodyState3D, CharacterController3D, Collider2D,
    Collider3D, ColliderShape2D, DialogueSnapshot, EngineWorld, EntityMeta, NavGrid3D, PlatformerController2D,
    QuestTracker, RigidBody2D, Script, ScriptValue, Terrain3D, TriMeshBvh,
    ThirdPersonController3D, TileMap2D, TopDownController2D, Transform, UiElement, Velocity,
    collide_aabb_aabb_2d, collide_circle_aabb_2d, collide_circle_circle_2d, collide_circle_obb_2d,
    collide_obb_obb_2d, find_path_in_tilemap_raw, intersect_ray_aabb_2d, intersect_ray_circle_2d,
    intersect_ray_obb_2d, overlap_aabb_aabb_2d, overlap_circle_aabb_2d, overlap_circle_circle_2d,
    overlap_circle_obb_2d, overlap_obb_aabb_2d, raycast_tilemap_dda,
};
use rhai::{Array, Dynamic, Map};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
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
    pub anim3d_clip: String,
    pub anim3d_playing: bool,
    pub char3d_size: Option<(f32, f32)>,
    pub char3d_mask: u32,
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

#[derive(Clone, Default)]
pub(crate) struct ControllerSnapshot {
    pub enabled: bool,
    pub grounded: bool,
    pub facing_right: bool,
    pub just_jumped: bool,
    pub just_landed: bool,
    pub dashing: bool,
    pub camera_yaw_deg: f32,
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
    pub bodies_3d: Vec<BodyState3D>,
    pub trimeshes_3d: Vec<Arc<TriMeshBvh>>,
    pub terrains_3d: Vec<(Transform, Terrain3D)>,
    pub nav_grid_3d: Option<Arc<NavGrid3D>>,
    pub controllers: HashMap<u64, ControllerSnapshot>,
    pub active_interactable: Option<ActiveInteractableInfo>,
    pub dialogue: DialogueSnapshot,
    pub quests: QuestTracker,
    pub cam3d_eye: [f32; 3],
    pub cam3d_target: [f32; 3],
    pub cam3d_up: [f32; 3],
    pub cam3d_fov_deg: f32,
    pub cam3d_ortho_height: Option<f32>,
    pub cam3d_near: f32,
    pub cam3d_far: f32,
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

pub(crate) type TileMapSnapshotCache = HashMap<u64, (u64, Arc<BTreeMap<(i32, i32), u32>>)>;

fn hash_tilemap_tiles(tiles: &BTreeMap<(i32, i32), u32>) -> u64 {
    let mut hasher = DefaultHasher::new();
    tiles.len().hash(&mut hasher);
    for (coord, tid) in tiles {
        coord.hash(&mut hasher);
        tid.hash(&mut hasher);
    }
    hasher.finish()
}

pub(crate) fn collect_snapshots(
    world: &mut EngineWorld,
    tm_cache: &mut TileMapSnapshotCache,
) -> Arc<SceneSnapshot> {
    let mut entities = Vec::new();
    let mut tilemaps = Vec::new();
    let mut seen_tilemaps = BTreeSet::new();
    let mut ui_values = BTreeMap::new();
    let mut ui_values_by_id = HashMap::new();
    for (meta, vel, col, tm, ui, sc, a3d, ch3d, col3d) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&Velocity>,
            Option<&Collider2D>,
            Option<&TileMap2D>,
            Option<&UiElement>,
            Option<&Script>,
            Option<&flopr_core::Animator3D>,
            Option<&CharacterController3D>,
            Option<&Collider3D>,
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
                seen_tilemaps.insert(meta.id);
                let hash = hash_tilemap_tiles(&tilemap.tiles);
                let tiles_arc = match tm_cache.get(&meta.id) {
                    Some((prev_hash, cached)) if *prev_hash == hash => Arc::clone(cached),
                    _ => {
                        let fresh = Arc::new(tilemap.tiles.clone());
                        tm_cache.insert(meta.id, (hash, Arc::clone(&fresh)));
                        fresh
                    }
                };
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
                    tiles: tiles_arc,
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
        let (anim3d_clip, anim3d_playing) = a3d
            .map(|a| (a.current_clip.clone(), a.playing))
            .unwrap_or_default();
        entities.push(EntitySnapshot {
            id: meta.id,
            name: meta.name.clone(),
            tag: meta.tag.clone(),
            active,
            pos: wt.position,
            vel: vel.map(|v| v.linear).unwrap_or([0.0, 0.0, 0.0]),
            col: c,
            params,
            anim3d_clip,
            anim3d_playing,
            char3d_size: ch3d.map(|c3| (c3.half_height, c3.radius)),
            char3d_mask: col3d.map(|c3| c3.mask).unwrap_or(u32::MAX),
        });
    }
    entities.sort_by_key(|s| s.id);
    let (bodies_3d, trimeshes_3d) = flopr_core::collect_world_3d_bodies(world);
    let mut terrains_3d = Vec::new();
    for (meta, ter) in world.ecs.query::<(&EntityMeta, &Terrain3D)>().iter() {
        if ter.collider && world.is_entity_active_in_hierarchy(meta.id) {
            terrains_3d.push((world.world_transform(meta.id), ter.clone()));
        }
    }
    let nav_grid_3d = world.nav_grid_3d.as_ref().map(|g| Arc::new(g.clone()));
    let mut id_index = HashMap::with_capacity(entities.len());
    let mut name_index = HashMap::with_capacity(entities.len());
    for (idx, ent) in entities.iter().enumerate() {
        id_index.insert(ent.id, idx);
        name_index.entry(ent.name.clone()).or_insert(idx);
    }
    tilemaps.sort_by_key(|t| t.id);
    tm_cache.retain(|id, _| seen_tilemaps.contains(id));
    let focused_ui = world.focused_ui_name();
    let (
        cam3d_eye,
        cam3d_target,
        cam3d_up,
        cam3d_fov_deg,
        cam3d_ortho_height,
        cam3d_near,
        cam3d_far,
    ) = if let Some((tr, cam)) = world.active_camera() {
        match cam.mode {
            flopr_core::CameraMode::Perspective3D { fov_deg, target } => {
                let e = tr.position;
                let t = if cam.use_transform_rotation {
                    let fwd = flopr_core::transform_forward(&tr);
                    [e[0] + fwd[0], e[1] + fwd[1], e[2] + fwd[2]]
                } else {
                    target
                };
                let u = if cam.use_transform_rotation {
                    flopr_core::transform_up(&tr)
                } else {
                    [0.0, 1.0, 0.0]
                };
                (e, t, u, fov_deg, None, cam.near, cam.far)
            }
            flopr_core::CameraMode::Ortho3D {
                ortho_height,
                target,
            } => {
                let e = tr.position;
                let t = if cam.use_transform_rotation {
                    let fwd = flopr_core::transform_forward(&tr);
                    [e[0] + fwd[0], e[1] + fwd[1], e[2] + fwd[2]]
                } else {
                    target
                };
                let u = if cam.use_transform_rotation {
                    flopr_core::transform_up(&tr)
                } else {
                    [0.0, 1.0, 0.0]
                };
                (
                    e,
                    t,
                    u,
                    55.0,
                    Some(ortho_height.max(0.2)),
                    cam.near,
                    cam.far,
                )
            }
            flopr_core::CameraMode::Ortho2D { .. } => (
                [6.0, 5.0, 8.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                55.0,
                None,
                0.1,
                500.0,
            ),
        }
    } else {
        (
            [6.0, 5.0, 8.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            55.0,
            None,
            0.1,
            500.0,
        )
    };
    let mut controllers = HashMap::new();
    for (meta, p2, td2, tp3, rb2) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&PlatformerController2D>,
            Option<&TopDownController2D>,
            Option<&ThirdPersonController3D>,
            Option<&RigidBody2D>,
        )>()
        .iter()
    {
        if let Some(c) = p2 {
            controllers.insert(
                meta.id,
                ControllerSnapshot {
                    enabled: c.enabled,
                    grounded: rb2.is_some_and(|r| r.is_grounded),
                    facing_right: c.facing_right,
                    just_jumped: c.just_jumped,
                    just_landed: c.just_landed,
                    dashing: false,
                    camera_yaw_deg: 0.0,
                },
            );
        } else if let Some(c) = td2 {
            controllers.insert(
                meta.id,
                ControllerSnapshot {
                    enabled: c.enabled,
                    grounded: true,
                    facing_right: c.facing_dir[0] >= 0.0,
                    just_jumped: false,
                    just_landed: false,
                    dashing: c.dash_timer > 0.0,
                    camera_yaw_deg: 0.0,
                },
            );
        } else if let Some(c) = tp3 {
            controllers.insert(
                meta.id,
                ControllerSnapshot {
                    enabled: c.enabled,
                    grounded: c.is_grounded,
                    facing_right: true,
                    just_jumped: c.just_jumped,
                    just_landed: c.just_landed,
                    dashing: false,
                    camera_yaw_deg: if c.cam_yaw_initialized {
                        c.current_cam_yaw_deg
                    } else {
                        c.camera_yaw_deg
                    },
                },
            );
        }
    }
    let active_interactable = world.active_interactable.clone();
    let dialogue = world.dialogue_snapshot();
    let quests = world.quests.clone();
    Arc::new(SceneSnapshot {
        entities,
        id_index,
        name_index,
        tilemaps,
        ui_values,
        ui_values_by_id,
        focused_ui,
        bodies_3d,
        trimeshes_3d,
        terrains_3d,
        nav_grid_3d,
        controllers,
        active_interactable,
        dialogue,
        quests,
        cam3d_eye,
        cam3d_target,
        cam3d_up,
        cam3d_fov_deg,
        cam3d_ortho_height,
        cam3d_near,
        cam3d_far,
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
    let pts = find_path_in_tilemap_raw(
        tm_snap.origin,
        tm_snap.tile_size,
        tm_snap.solid,
        &tm_snap.solid_tiles,
        &tm_snap.tiles,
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

#[allow(clippy::too_many_arguments)]
fn depenetrate_mover_step(
    snap: &SceneSnapshot,
    entity_id: u64,
    px: &mut f32,
    py: &mut f32,
    offset: [f32; 2],
    ext: [f32; 2],
    circle_r: Option<f32>,
    cos: f32,
    sin: f32,
    is_rotated: bool,
    mask: u32,
) -> Option<([f32; 2], u64, String)> {
    let mut last_hit: Option<([f32; 2], u64, String)> = None;
    let aabb_he = if let Some(r) = circle_r {
        [r, r]
    } else if is_rotated {
        [
            ext[0] * cos.abs() + ext[1] * sin.abs(),
            ext[0] * sin.abs() + ext[1] * cos.abs(),
        ]
    } else {
        ext
    };

    for _ in 0..4 {
        let mut moved = false;

        for ent in &snap.entities {
            if !ent.active || ent.id == entity_id {
                continue;
            }
            let Some((e_off, e_ext, is_trigger, layer, e_circle_r, e_cos, e_sin, e_rot)) = ent.col
            else {
                continue;
            };
            if is_trigger || (layer & mask) == 0 {
                continue;
            }
            let ca = [*px + offset[0], *py + offset[1]];
            let cb = [ent.pos[0] + e_off[0], ent.pos[1] + e_off[1]];
            let hit = match (circle_r, e_circle_r) {
                (Some(ra), Some(rb)) => collide_circle_circle_2d(ca, ra, cb, rb),
                (Some(ra), None) => {
                    if e_rot {
                        collide_circle_obb_2d(ca, ra, cb, e_ext, e_cos, e_sin)
                    } else {
                        collide_circle_aabb_2d(ca, ra, cb, e_ext)
                    }
                }
                (None, Some(rb)) => {
                    let h = if is_rotated {
                        collide_circle_obb_2d(cb, rb, ca, ext, cos, sin)
                    } else {
                        collide_circle_aabb_2d(cb, rb, ca, ext)
                    };
                    h.map(|(n, d)| ([-n[0], -n[1]], d))
                }
                (None, None) => {
                    if !is_rotated && !e_rot {
                        collide_aabb_aabb_2d(ca, ext, cb, e_ext)
                    } else {
                        collide_obb_obb_2d(ca, ext, cos, sin, cb, e_ext, e_cos, e_sin)
                    }
                }
            };
            if let Some((normal, depth)) = hit
                && depth > 1e-4
            {
                *px += normal[0] * depth;
                *py += normal[1] * depth;
                last_hit = Some((normal, ent.id, ent.name.clone()));
                moved = true;
            }
        }

        for tm in &snap.tilemaps {
            if !tm.solid || tm.id == entity_id || tm.tiles.is_empty() {
                continue;
            }
            let tw = tm.tile_size[0];
            let th = tm.tile_size[1];
            if tw <= 0.01 || th <= 0.01 {
                continue;
            }
            let hw = tw * 0.5;
            let hh = th * 0.5;
            let is_solid_cell = |col: i32, row: i32| -> bool {
                tm.tiles
                    .get(&(col, row))
                    .is_some_and(|&tid| tm.solid && (tm.solid_tiles.is_empty() || tm.solid_tiles.contains(&tid)))
            };
            let ca = [*px + offset[0], *py + offset[1]];
            let min_col = ((ca[0] - aabb_he[0] - tm.origin[0]) / tw).floor() as i32 - 1;
            let max_col = ((ca[0] + aabb_he[0] - tm.origin[0]) / tw).floor() as i32 + 1;
            let min_row = ((ca[1] - aabb_he[1] - tm.origin[1]) / th).floor() as i32 - 1;
            let max_row = ((ca[1] + aabb_he[1] - tm.origin[1]) / th).floor() as i32 + 1;

            let mut candidates: Vec<(f32, i32, i32, [f32; 2])> = Vec::new();
            for col in min_col..=max_col {
                for row in min_row..=max_row {
                    if !is_solid_cell(col, row) {
                        continue;
                    }
                    let tx = tm.origin[0] + (col as f32 + 0.5) * tw;
                    let ty = tm.origin[1] + (row as f32 + 0.5) * th;
                    let dx = ca[0] - tx;
                    let dy = ca[1] - ty;
                    if dx.abs() < aabb_he[0] + hw && dy.abs() < aabb_he[1] + hh {
                        candidates.push((dx * dx + dy * dy, col, row, [tx, ty]));
                    }
                }
            }
            candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

            for (_, col, row, [tx, ty]) in candidates {
                let cb = [*px + offset[0], *py + offset[1]];
                let hit = if let Some(r) = circle_r {
                    collide_circle_aabb_2d(cb, r, [tx, ty], [hw, hh])
                } else if is_rotated {
                    collide_obb_obb_2d(cb, ext, cos, sin, [tx, ty], [hw, hh], 1.0, 0.0)
                } else {
                    collide_aabb_aabb_2d(cb, ext, [tx, ty], [hw, hh])
                };
                let Some((normal, depth)) = hit else {
                    continue;
                };
                if depth <= 1e-4 {
                    continue;
                }
                if normal[0].abs() > 0.9
                    && ((normal[0] > 0.0 && is_solid_cell(col + 1, row))
                        || (normal[0] < 0.0 && is_solid_cell(col - 1, row)))
                {
                    continue;
                }
                if normal[1].abs() > 0.9
                    && ((normal[1] > 0.0 && is_solid_cell(col, row + 1))
                        || (normal[1] < 0.0 && is_solid_cell(col, row - 1)))
                {
                    continue;
                }
                *px += normal[0] * depth;
                *py += normal[1] * depth;
                last_hit = Some((normal, tm.id, tm.name.clone()));
                moved = true;
            }
        }

        if !moved {
            break;
        }
    }
    last_hit
}

pub(crate) fn script_move_and_slide(
    snap: &SceneSnapshot,
    entity_id: u64,
    start_x: f32,
    start_y: f32,
    dx: f32,
    dy: f32,
    mask: u32,
) -> Map {
    let mut px = start_x;
    let mut py = start_y;
    let mut hit_x = false;
    let mut hit_y = false;
    let mut last_normal = [0.0f32, 0.0f32];
    let mut last_hit_id: i64 = -1;
    let mut last_hit_name = String::new();

    if let Some(mover) = snap.get_by_id(entity_id)
        && let Some((offset, ext, _, _, circle_r, cos, sin, is_rotated)) = mover.col
    {
        let min_ext = circle_r.unwrap_or(ext[0].min(ext[1])).max(1.0);
        let disp = dx.hypot(dy);
        let steps = ((disp / (min_ext * 0.45)).ceil() as u32).clamp(1, 16);
        let step_dx = dx / steps as f32;
        let step_dy = dy / steps as f32;
        for _ in 0..steps {
            if step_dx.abs() > 1e-6 {
                px += step_dx;
                if let Some((n, hid, hname)) = depenetrate_mover_step(
                    snap, entity_id, &mut px, &mut py, offset, ext, circle_r, cos, sin, is_rotated, mask,
                ) {
                    hit_x = true;
                    last_normal = n;
                    last_hit_id = hid as i64;
                    last_hit_name = hname;
                }
            }
            if step_dy.abs() > 1e-6 {
                py += step_dy;
                if let Some((n, hid, hname)) = depenetrate_mover_step(
                    snap, entity_id, &mut px, &mut py, offset, ext, circle_r, cos, sin, is_rotated, mask,
                ) {
                    hit_y = true;
                    last_normal = n;
                    last_hit_id = hid as i64;
                    last_hit_name = hname;
                }
            }
            if step_dx.abs() <= 1e-6 && step_dy.abs() <= 1e-6 {
                if let Some((n, hid, hname)) = depenetrate_mover_step(
                    snap, entity_id, &mut px, &mut py, offset, ext, circle_r, cos, sin, is_rotated, mask,
                ) {
                    hit_x = true;
                    hit_y = true;
                    last_normal = n;
                    last_hit_id = hid as i64;
                    last_hit_name = hname;
                }
            }
        }
    } else {
        px += dx;
        py += dy;
    }

    let mut out = Map::new();
    out.insert("x".into(), Dynamic::from(px as f64));
    out.insert("y".into(), Dynamic::from(py as f64));
    out.insert("dx".into(), Dynamic::from((px - start_x) as f64));
    out.insert("dy".into(), Dynamic::from((py - start_y) as f64));
    out.insert("collided".into(), Dynamic::from(hit_x || hit_y));
    out.insert("hit_x".into(), Dynamic::from(hit_x));
    out.insert("hit_y".into(), Dynamic::from(hit_y));
    out.insert("nx".into(), Dynamic::from(last_normal[0] as f64));
    out.insert("ny".into(), Dynamic::from(last_normal[1] as f64));
    out.insert("hit_id".into(), Dynamic::from(last_hit_id));
    out.insert("hit_name".into(), Dynamic::from(last_hit_name));
    out
}
