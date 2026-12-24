use crate::state::EntityMutation;
use crate::state::SharedScriptFrame;
use flopr_core::{
    Animator3D, AudioCommand, EngineWorld, EntityMeta, Light3D, Material3D, MaterialField3D,
    MaterialMergeMode3D, Mesh3D, Nav3DConfig, NodeOverride3D, Transform, Velocity, find_path_3d_with_meshes,
    is_walkable_3d_with_meshes, overlap_sphere_with_meshes_3d, raycast_3d, rotation_deg_looking_at,
    transform_forward, transform_quat, transform_right, transform_up,
};
use glam::Vec3;
use rhai::{Array, Dynamic, Engine, Map};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn vec3_to_map(v: [f32; 3]) -> Map {
    let mut m = Map::new();
    m.insert("x".into(), Dynamic::from(v[0] as f64));
    m.insert("y".into(), Dynamic::from(v[1] as f64));
    m.insert("z".into(), Dynamic::from(v[2] as f64));
    m
}

fn vec3_to_array(v: [f32; 3]) -> Array {
    vec![
        Dynamic::from(v[0] as f64),
        Dynamic::from(v[1] as f64),
        Dynamic::from(v[2] as f64),
    ]
}

fn dyn_to_f32(v: &Dynamic) -> Option<f32> {
    if let Ok(f) = v.as_float() {
        Some(f as f32)
    } else if let Ok(i) = v.as_int() {
        Some(i as f32)
    } else {
        None
    }
}

fn dyn_to_vec3(v: &Dynamic) -> Option<[f32; 3]> {
    if let Some(arr) = v.clone().try_cast::<Array>()
        && arr.len() >= 3
    {
        return Some([
            dyn_to_f32(&arr[0])?,
            dyn_to_f32(&arr[1])?,
            dyn_to_f32(&arr[2])?,
        ]);
    }
    if let Some(map) = v.clone().try_cast::<Map>() {
        let x = map.get("x").and_then(dyn_to_f32)?;
        let y = map.get("y").and_then(dyn_to_f32).unwrap_or(0.0);
        let z = map.get("z").and_then(dyn_to_f32)?;
        return Some([x, y, z]);
    }
    None
}

fn self_transform(frame: &SharedScriptFrame) -> Transform {
    Transform {
        position: frame.pos,
        rotation_deg: frame.rot,
        scale: frame.scale,
    }
}

fn dynamic_array_to_strings(arr: Array) -> Vec<String> {
    arr.into_iter()
        .filter_map(|v| v.into_string().ok())
        .collect()
}

fn set_entity_world_rot_deg(world: &mut EngineWorld, id: u64, world_deg: [f32; 3]) {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    let parent_id = world.ecs.get::<&EntityMeta>(ent).ok().and_then(|m| m.parent);
    let local_deg = if let Some(pid) = parent_id {
        let parent_wt = world.world_transform(pid);
        let parent_q = transform_quat(&parent_wt);
        let world_q = transform_quat(&Transform {
            rotation_deg: world_deg,
            ..Default::default()
        });
        let local_q = parent_q.conjugate() * world_q;
        let (rx, ry, rz) = local_q.to_euler(glam::EulerRot::XYZ);
        [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
    } else {
        world_deg
    };
    if let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent) {
        tr.rotation_deg = local_deg;
    }
}

fn ensure_animator_3d(
    world: &mut EngineWorld,
    id: u64,
    default_playing: bool,
    f: impl FnOnce(&mut Animator3D),
) {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    if let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent) {
        f(&mut anim);
    } else {
        let mut anim = Animator3D {
            playing: default_playing,
            ..Default::default()
        };
        f(&mut anim);
        let _ = world.ecs.insert_one(ent, anim);
    }
}

fn anim_state_3d_for(frame: &SharedScriptFrame, target_id: u64) -> (String, bool) {
    let mut clip = frame
        .snapshot
        .get_by_id(target_id)
        .map(|e| e.anim3d_clip.clone())
        .unwrap_or_default();
    let mut playing = frame
        .snapshot
        .get_by_id(target_id)
        .map(|e| e.anim3d_playing)
        .unwrap_or(false);
    for m in &frame.entity_mutations {
        match m {
            EntityMutation::PlayAnim3D(id, c, _, _)
            | EntityMutation::CrossfadeAnim3D(id, c, _)
                if *id == target_id =>
            {
                clip = c.clone();
                playing = true;
            }
            EntityMutation::StopAnim3D(id) if *id == target_id => {
                playing = false;
            }
            _ => {}
        }
    }
    (clip, playing)
}

pub(crate) fn do_raycast_3d(
    frame: &SharedScriptFrame,
    ox: f64,
    oy: f64,
    oz: f64,
    dx: f64,
    dy: f64,
    dz: f64,
    max_dist: f64,
    mask: u32,
) -> Dynamic {
    let origin = Vec3::new(ox as f32, oy as f32, oz as f32);
    let dir = Vec3::new(dx as f32, dy as f32, dz as f32);
    let Some(hit) = raycast_3d(
        &frame.snapshot.bodies_3d,
        &frame.snapshot.trimeshes_3d,
        origin,
        dir,
        max_dist as f32,
        mask,
        Some(frame.self_id),
        false,
    ) else {
        return Dynamic::UNIT;
    };
    let (name, tag) = frame
        .snapshot
        .get_by_id(hit.entity_id)
        .map(|e| (e.name.clone(), e.tag.clone()))
        .unwrap_or_default();
    let mut map = Map::new();
    map.insert("id".into(), Dynamic::from(hit.entity_id as i64));
    map.insert("name".into(), Dynamic::from(name));
    map.insert("tag".into(), Dynamic::from(tag));
    map.insert("x".into(), Dynamic::from(hit.point[0] as f64));
    map.insert("y".into(), Dynamic::from(hit.point[1] as f64));
    map.insert("z".into(), Dynamic::from(hit.point[2] as f64));
    map.insert("nx".into(), Dynamic::from(hit.normal[0] as f64));
    map.insert("ny".into(), Dynamic::from(hit.normal[1] as f64));
    map.insert("nz".into(), Dynamic::from(hit.normal[2] as f64));
    map.insert("distance".into(), Dynamic::from(hit.distance as f64));
    Dynamic::from_map(map)
}

pub(crate) fn register_api_3d(engine: &mut Engine, shared: Arc<Mutex<SharedScriptFrame>>) {
    macro_rules! reg0 {
        ($name:expr, $body:expr) => {{
            let s = Arc::clone(&shared);
            engine.register_fn($name, move || $body(&s));
        }};
    }

    reg0!("get_position_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        vec3_to_map(s.lock().unwrap().pos)
    });
    reg0!("get_rotation_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        vec3_to_map(s.lock().unwrap().rot)
    });
    reg0!("get_scale_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        vec3_to_map(s.lock().unwrap().scale)
    });
    reg0!("get_velocity_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        vec3_to_map(s.lock().unwrap().vel)
    });
    reg0!("get_forward_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        let tr = self_transform(&s.lock().unwrap());
        vec3_to_map(transform_forward(&tr))
    });
    reg0!("get_right_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        let tr = self_transform(&s.lock().unwrap());
        vec3_to_map(transform_right(&tr))
    });
    reg0!("get_up_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> Map {
        let tr = self_transform(&s.lock().unwrap());
        vec3_to_map(transform_up(&tr))
    });
    reg0!("is_grounded_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().is_grounded_3d
    });
    reg0!("stop_anim_3d", |s: &Arc<Mutex<SharedScriptFrame>>| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.entity_mutations.push(EntityMutation::StopAnim3D(id));
    });

    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_position_3d", move |x: f64, y: f64, z: f64| {
            let mut f = s.lock().unwrap();
            f.pos = [x as f32, y as f32, z as f32];
            f.pos_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_rotation_3d", move |rx: f64, ry: f64, rz: f64| {
            let mut f = s.lock().unwrap();
            f.rot = [rx as f32, ry as f32, rz as f32];
            f.rot_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("rotate_3d", move |dx: f64, dy: f64, dz: f64| {
            let mut f = s.lock().unwrap();
            f.rot[0] += dx as f32;
            f.rot[1] += dy as f32;
            f.rot[2] += dz as f32;
            f.rot_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_scale_3d", move |sx: f64, sy: f64, sz: f64| {
            let mut f = s.lock().unwrap();
            f.scale = [sx as f32, sy as f32, sz as f32];
            f.scale_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("look_at_3d", move |tx: f64, ty: f64, tz: f64| {
            let mut f = s.lock().unwrap();
            let deg = rotation_deg_looking_at(
                f.world_pos,
                [tx as f32, ty as f32, tz as f32],
                [0.0, 1.0, 0.0],
            );
            f.rot = deg;
            f.rot_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("look_at_3d_on", move |id: i64, tx: f64, ty: f64, tz: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::LookAt3D(
                    id as u64,
                    [tx as f32, ty as f32, tz as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_direction_3d", move |dx: f64, dy: f64, dz: f64| {
            let mut f = s.lock().unwrap();
            let deg = rotation_deg_looking_at(
                [0.0, 0.0, 0.0],
                [dx as f32, dy as f32, dz as f32],
                [0.0, 1.0, 0.0],
            );
            f.rot = deg;
            f.rot_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_direction_3d", move |id: i64, dx: f64, dy: f64, dz: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetDirection3D(
                        id as u64,
                        [dx as f32, dy as f32, dz as f32],
                    ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_character_height_3d", move |half_height: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetCharacterSize3D(
                id,
                Some(half_height as f32),
                None,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_character_height_3d_on", move |id: i64, half_height: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetCharacterSize3D(
                        id as u64,
                        Some(half_height as f32),
                        None,
                    ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_character_radius_3d", move |radius: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetCharacterSize3D(
                id,
                None,
                Some(radius as f32),
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_character_radius_3d_on", move |id: i64, radius: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetCharacterSize3D(
                        id as u64,
                        None,
                        Some(radius as f32),
                    ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_character_height_3d", move || -> f64 {
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_id(f.self_id)
                .and_then(|e| e.char3d_size.map(|(hh, _)| hh as f64))
                .unwrap_or(0.0)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_character_radius_3d", move || -> f64 {
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_id(f.self_id)
                .and_then(|e| e.char3d_size.map(|(_, r)| r as f64))
                .unwrap_or(0.0)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("can_stand_up_3d", move |target_half_height: f64| -> bool {
            let f = s.lock().unwrap();
            let Some(me) = f.snapshot.get_by_id(f.self_id) else {
                return false;
            };
            let Some((old_hh, radius)) = me.char3d_size else {
                return false;
            };
            let new_hh = (target_half_height as f32).max(0.05);
            if new_hh <= old_hh {
                return true;
            }
            let old_bottom = me.pos[1] - (old_hh + radius);
            let new_center_y = old_bottom + new_hh + radius;
            let probe_r = (radius - 0.005).max(0.02);
            for py in [
                new_center_y + new_hh,
                new_center_y + new_hh * 0.5,
                new_center_y,
            ] {
                let hits = overlap_sphere_with_meshes_3d(
                    &f.snapshot.bodies_3d,
                    &f.snapshot.trimeshes_3d,
                    Vec3::new(me.pos[0], py, me.pos[2]),
                    probe_r,
                    me.char3d_mask,
                    false,
                );
                if hits.into_iter().any(|hid| hid != f.self_id) {
                    return false;
                }
            }
            true
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_velocity_3d", move |vx: f64, vy: f64, vz: f64| {
            let mut f = s.lock().unwrap();
            f.vel = [vx as f32, vy as f32, vz as f32];
            f.vel_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("apply_impulse_3d", move |ix: f64, iy: f64, iz: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::ApplyImpulse3D(
                id,
                [ix as f32, iy as f32, iz as f32],
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("move_character_3d", move |vx: f64, vy: f64, vz: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            let dt = f.dt.max(1e-4);
            f.entity_mutations.push(EntityMutation::MoveCharacter3D(
                id,
                [vx as f32, vy as f32, vz as f32],
                dt,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_entity_position_3d", move |id: i64| -> Dynamic {
            let f = s.lock().unwrap();
            if id <= 0 {
                return Dynamic::UNIT;
            }
            f.snapshot
                .get_by_id(id as u64)
                .map(|e| Dynamic::from_map(vec3_to_map(e.pos)))
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_position_3d", move |id: i64, x: f64, y: f64, z: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetPos3D(
                    id as u64,
                    [x as f32, y as f32, z as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_rotation_3d", move |id: i64, rx: f64, ry: f64, rz: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetRot3D(
                    id as u64,
                    [rx as f32, ry as f32, rz as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_scale_3d", move |id: i64, sx: f64, sy: f64, sz: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetScale3D(
                    id as u64,
                    [sx as f32, sy as f32, sz as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_velocity_3d", move |id: i64, vx: f64, vy: f64, vz: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetVel3D(
                    id as u64,
                    [vx as f32, vy as f32, vz as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "raycast_3d",
            move |ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, max_dist: f64| -> Dynamic {
                let f = s.lock().unwrap();
                do_raycast_3d(&f, ox, oy, oz, dx, dy, dz, max_dist, u32::MAX)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "raycast_3d_mask",
            move |ox: f64,
                  oy: f64,
                  oz: f64,
                  dx: f64,
                  dy: f64,
                  dz: f64,
                  max_dist: f64,
                  mask: i64|
                  -> Dynamic {
                let f = s.lock().unwrap();
                do_raycast_3d(&f, ox, oy, oz, dx, dy, dz, max_dist, mask.max(0) as u32)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("overlap_sphere_3d", move |cx: f64, cy: f64, cz: f64, radius: f64| -> Array {
            let f = s.lock().unwrap();
            overlap_sphere_with_meshes_3d(
                &f.snapshot.bodies_3d,
                &f.snapshot.trimeshes_3d,
                Vec3::new(cx as f32, cy as f32, cz as f32),
                radius as f32,
                u32::MAX,
                false,
            )
            .into_iter()
            .map(|id| Dynamic::from(id as i64))
            .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "find_path_3d",
            move |sx: f64, sy: f64, sz: f64, gx: f64, gy: f64, gz: f64| -> Array {
                let f = s.lock().unwrap();
                find_path_3d_with_meshes(
                    &f.snapshot.bodies_3d,
                    &f.snapshot.trimeshes_3d,
                    &f.snapshot.terrains_3d,
                    [sx as f32, sy as f32, sz as f32],
                    [gx as f32, gy as f32, gz as f32],
                    Nav3DConfig::default(),
                )
                .unwrap_or_default()
                .into_iter()
                .map(|p| Dynamic::from(vec3_to_map(p)))
                .collect()
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "find_path_3d_ex",
            move |sx: f64,
                  sy: f64,
                  sz: f64,
                  gx: f64,
                  gy: f64,
                  gz: f64,
                  cell_size: f64,
                  radius: f64,
                  height: f64,
                  step_height: f64|
                  -> Array {
                let f = s.lock().unwrap();
                let cfg = Nav3DConfig {
                    cell_size: cell_size as f32,
                    agent_radius: radius as f32,
                    agent_height: height as f32,
                    max_step_height: step_height as f32,
                    ..Default::default()
                };
                find_path_3d_with_meshes(
                    &f.snapshot.bodies_3d,
                    &f.snapshot.trimeshes_3d,
                    &f.snapshot.terrains_3d,
                    [sx as f32, sy as f32, sz as f32],
                    [gx as f32, gy as f32, gz as f32],
                    cfg,
                )
                .unwrap_or_default()
                .into_iter()
                .map(|p| Dynamic::from(vec3_to_map(p)))
                .collect()
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "is_walkable_3d",
            move |x: f64, y: f64, z: f64, radius: f64, height: f64| -> bool {
                let f = s.lock().unwrap();
                let cfg = Nav3DConfig {
                    agent_radius: radius as f32,
                    agent_height: height as f32,
                    ..Default::default()
                };
                is_walkable_3d_with_meshes(
                    &f.snapshot.bodies_3d,
                    &f.snapshot.trimeshes_3d,
                    &f.snapshot.terrains_3d,
                    [x as f32, y as f32, z as f32],
                    cfg,
                )
                .is_some()
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("nav_find_path_3d", move |from: Dynamic, to: Dynamic| -> Array {
            let (Some(a), Some(b)) = (dyn_to_vec3(&from), dyn_to_vec3(&to)) else {
                return Array::new();
            };
            let f = s.lock().unwrap();
            let Some(grid) = f.snapshot.nav_grid_3d.as_ref() else {
                return Array::new();
            };
            grid.find_path_world(a, b)
                .into_iter()
                .map(|p| Dynamic::from(vec3_to_array(p)))
                .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("nav_is_walkable_3d", move |pos: Dynamic| -> bool {
            let Some(p) = dyn_to_vec3(&pos) else {
                return false;
            };
            let f = s.lock().unwrap();
            f.snapshot
                .nav_grid_3d
                .as_ref()
                .is_some_and(|grid| grid.is_walkable_world(p[0], p[2]))
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("nav_nearest_point_3d", move |pos: Dynamic| -> Array {
            let Some(p) = dyn_to_vec3(&pos) else {
                return Array::new();
            };
            let f = s.lock().unwrap();
            let Some(grid) = f.snapshot.nav_grid_3d.as_ref() else {
                return Array::new();
            };
            grid.nearest_walkable_world(p[0], p[2])
                .map(vec3_to_array)
                .unwrap_or_default()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "overlap_sphere_3d_mask",
            move |cx: f64, cy: f64, cz: f64, radius: f64, mask: i64| -> Array {
                let f = s.lock().unwrap();
                overlap_sphere_with_meshes_3d(
                    &f.snapshot.bodies_3d,
                    &f.snapshot.trimeshes_3d,
                    Vec3::new(cx as f32, cy as f32, cz as f32),
                    radius as f32,
                    mask.max(0) as u32,
                    false,
                )
                .into_iter()
                .map(|id| Dynamic::from(id as i64))
                .collect()
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim_3d", move |clip: &str, looping: bool, speed: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::PlayAnim3D(
                id,
                clip.to_string(),
                looping,
                speed as f32,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("crossfade_anim_3d", move |clip: &str, duration: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::CrossfadeAnim3D(
                id,
                clip.to_string(),
                duration as f32,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim_3d_on", move |id: i64, clip: &str, looping: bool, speed: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::PlayAnim3D(
                    id as u64,
                    clip.to_string(),
                    looping,
                    speed as f32,
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("crossfade_anim_3d_on", move |id: i64, clip: &str, duration: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::CrossfadeAnim3D(
                    id as u64,
                    clip.to_string(),
                    duration as f32,
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_anim_3d_on", move |id: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::StopAnim3D(id as u64));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_speed_3d", move |speed: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::SetAnimSpeed3D(id, speed as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_speed_3d_on", move |id: i64, speed: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetAnimSpeed3D(id as u64, speed as f32));
            }
        });
    }
    reg0!("is_anim_playing_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        let f = s.lock().unwrap();
        anim_state_3d_for(&f, f.self_id).1
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_anim_playing_3d_on", move |id: i64| -> bool {
            if id <= 0 {
                return false;
            }
            let f = s.lock().unwrap();
            anim_state_3d_for(&f, id as u64).1
        });
    }
    reg0!("get_anim_clip_3d", |s: &Arc<Mutex<SharedScriptFrame>>| -> String {
        let f = s.lock().unwrap();
        anim_state_3d_for(&f, f.self_id).0
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_anim_clip_3d_on", move |id: i64| -> String {
            if id <= 0 {
                return String::new();
            }
            let f = s.lock().unwrap();
            anim_state_3d_for(&f, id as u64).0
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim_3d_layer",
            move |clip: &str, weight: f64, looping: bool, speed: f64, mask: Array| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::PlayAnim3DLayer(
                    id,
                    clip.to_string(),
                    weight as f32,
                    looping,
                    speed as f32,
                    dynamic_array_to_strings(mask),
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim_3d_layer",
            move |clip: &str, weight: f64, looping: bool, speed: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::PlayAnim3DLayer(
                    id,
                    clip.to_string(),
                    weight as f32,
                    looping,
                    speed as f32,
                    Vec::new(),
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim_3d_layer_on",
            move |id: i64, clip: &str, weight: f64, looping: bool, speed: f64, mask: Array| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(EntityMutation::PlayAnim3DLayer(
                        id as u64,
                        clip.to_string(),
                        weight as f32,
                        looping,
                        speed as f32,
                        dynamic_array_to_strings(mask),
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim_3d_layer_on",
            move |id: i64, clip: &str, weight: f64, looping: bool, speed: f64| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(EntityMutation::PlayAnim3DLayer(
                        id as u64,
                        clip.to_string(),
                        weight as f32,
                        looping,
                        speed as f32,
                        Vec::new(),
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_3d_layer_weight", move |weight: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::SetAnim3DLayerWeight(id, weight as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_3d_layer_weight_on", move |id: i64, weight: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetAnim3DLayerWeight(id as u64, weight as f32));
            }
        });
    }
    reg0!("stop_anim_3d_layer", |s: &Arc<Mutex<SharedScriptFrame>>| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.entity_mutations.push(EntityMutation::StopAnim3DLayer(id));
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_anim_3d_layer_on", move |id: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::StopAnim3DLayer(id as u64));
            }
        });
    }
    for fn_name in ["set_bone_rotation_3d", "set_node_rotation_3d"] {
        let s = Arc::clone(&shared);
        engine.register_fn(fn_name, move |bone: &str, rx: f64, ry: f64, rz: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetBoneRotation3D(
                id,
                bone.to_string(),
                [rx as f32, ry as f32, rz as f32],
            ));
        });
    }
    for fn_name in ["set_bone_rotation_3d_on", "set_node_rotation_3d_on"] {
        let s = Arc::clone(&shared);
        engine.register_fn(fn_name, move |id: i64, bone: &str, rx: f64, ry: f64, rz: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetBoneRotation3D(
                    id as u64,
                    bone.to_string(),
                    [rx as f32, ry as f32, rz as f32],
                ));
            }
        });
    }
    for fn_name in ["set_bone_translation_3d", "set_node_translation_3d"] {
        let s = Arc::clone(&shared);
        engine.register_fn(fn_name, move |bone: &str, tx: f64, ty: f64, tz: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetBoneTranslation3D(
                id,
                bone.to_string(),
                [tx as f32, ty as f32, tz as f32],
            ));
        });
    }
    for fn_name in ["set_bone_translation_3d_on", "set_node_translation_3d_on"] {
        let s = Arc::clone(&shared);
        engine.register_fn(fn_name, move |id: i64, bone: &str, tx: f64, ty: f64, tz: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetBoneTranslation3D(
                        id as u64,
                        bone.to_string(),
                        [tx as f32, ty as f32, tz as f32],
                    ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_bone_override_3d",
            move |bone: &str, rx: f64, ry: f64, rz: f64, additive: bool, weight: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::SetBoneOverride3D(
                    id,
                    bone.to_string(),
                    [rx as f32, ry as f32, rz as f32],
                    additive,
                    weight as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_bone_override_3d_on",
            move |id: i64, bone: &str, rx: f64, ry: f64, rz: f64, additive: bool, weight: f64| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(EntityMutation::SetBoneOverride3D(
                        id as u64,
                        bone.to_string(),
                        [rx as f32, ry as f32, rz as f32],
                        additive,
                        weight as f32,
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_bone_override_3d", move |bone: &str| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::ClearBoneOverride3D(id, bone.to_string()));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_bone_override_3d_on", move |id: i64, bone: &str| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::ClearBoneOverride3D(id as u64, bone.to_string()));
            }
        });
    }
    reg0!("clear_bone_overrides_3d", |s: &Arc<Mutex<SharedScriptFrame>>| {
        let mut f = s.lock().unwrap();
        let id = f.self_id;
        f.entity_mutations
            .push(EntityMutation::ClearBoneOverrides3D(id));
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_bone_overrides_3d_on", move |id: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::ClearBoneOverrides3D(id as u64));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_material_color_3d", move |r: f64, g: f64, b: f64, a: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetMaterialColor3D(
                id,
                [r as f32, g as f32, b as f32, a as f32],
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_material_color_3d_on", move |id: i64, r: f64, g: f64, b: f64, a: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetMaterialColor3D(
                    id as u64,
                    [r as f32, g as f32, b as f32, a as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_material_pbr_3d", move |metallic: f64, roughness: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetMaterialPbr3D(
                id,
                metallic as f32,
                roughness as f32,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_material_pbr_3d_on", move |id: i64, metallic: f64, roughness: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetMaterialPbr3D(
                    id as u64,
                    metallic as f32,
                    roughness as f32,
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_material_surface_3d",
            move |clearcoat: f64, clearcoat_roughness: f64, subsurface: f64, sheen: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::SetMaterialSurface3D(
                    id,
                    clearcoat as f32,
                    clearcoat_roughness as f32,
                    subsurface as f32,
                    sheen as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_material_surface_3d_on",
            move |id: i64, clearcoat: f64, clearcoat_roughness: f64, subsurface: f64, sheen: f64| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(EntityMutation::SetMaterialSurface3D(
                        id as u64,
                        clearcoat as f32,
                        clearcoat_roughness as f32,
                        subsurface as f32,
                        sheen as f32,
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_light_intensity_3d", move |intensity: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::SetLight3DIntensity(id, intensity as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_light_intensity_3d_on", move |id: i64, intensity: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(
                    EntityMutation::SetLight3DIntensity(id as u64, intensity as f32),
                );
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_light_color_3d", move |r: f64, g: f64, b: f64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations.push(EntityMutation::SetLight3DColor(
                id,
                [r as f32, g as f32, b as f32],
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_light_color_3d_on",
            move |id: i64, r: f64, g: f64, b: f64| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(
                        EntityMutation::SetLight3DColor(
                            id as u64,
                            [r as f32, g as f32, b as f32],
                        ),
                    );
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_dof_3d",
            move |enabled: bool, focus_distance: f64, focus_range: f64, bokeh_radius: f64| {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetEnv3DDof {
                    enabled,
                    focus_distance: focus_distance as f32,
                    focus_range: focus_range as f32,
                    bokeh_radius: bokeh_radius as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_volumetric_3d", move |intensity: f64, anisotropy: f64| {
            s.lock().unwrap().entity_mutations.push(EntityMutation::SetEnv3DVolumetric {
                intensity: intensity as f32,
                anisotropy: anisotropy as f32,
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_color_grade_3d",
            move |temperature: f64, tint: f64, saturation: f64, contrast: f64| {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetEnv3DColorGrade {
                    temperature: temperature as f32,
                    tint: tint as f32,
                    saturation: saturation as f32,
                    contrast: contrast as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_fog_3d",
            move |enabled: bool, density: f64, start: f64, end: f64| {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetEnv3DFog {
                    enabled,
                    density: density as f32,
                    start: start as f32,
                    end: end as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_fog_density_3d", move |density: f64| {
            s.lock()
                .unwrap()
                .entity_mutations
                .push(EntityMutation::SetEnv3DFogDensity(density as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_fog_color_3d", move |r: f64, g: f64, b: f64| {
            s.lock().unwrap().entity_mutations.push(EntityMutation::SetEnv3DFogColor([
                r as f32, g as f32, b as f32,
            ]));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_sfx_spatial_3d",
            move |path: &str, volume: f64, pitch: f64, x: f64, y: f64, z: f64, max_dist: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::PlaySfxSpatial3D {
                    path: path.to_string(),
                    volume: volume as f32,
                    pitch: pitch as f32,
                    pos: [x as f32, y as f32, z as f32],
                    max_distance: max_dist as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_listener_3d",
            move |px: f64, py: f64, pz: f64, fx: f64, fy: f64, fz: f64, ux: f64, uy: f64, uz: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::SetListener3D {
                    pos: [px as f32, py as f32, pz as f32],
                    forward: [fx as f32, fy as f32, fz as f32],
                    up: [ux as f32, uy as f32, uz as f32],
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_loop_3d",
            move |channel: &str, path: &str, volume: f64, x: f64, y: f64, z: f64, max_dist: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::PlayLoop3D {
                    channel: channel.to_string(),
                    path: path.to_string(),
                    pos: [x as f32, y as f32, z as f32],
                    volume: volume as f32,
                    max_distance: max_dist as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_loop_3d",
            move |channel: &str, x: f64, y: f64, z: f64, volume: f64, occlusion: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::SetLoop3D {
                    channel: channel.to_string(),
                    pos: [x as f32, y as f32, z as f32],
                    volume: volume as f32,
                    occlusion: occlusion as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_loop_3d", move |channel: &str| {
            s.lock().unwrap().audio_queue.push(AudioCommand::StopLoop3D(channel.to_string()));
        });
    }
}

pub(crate) fn apply_entity_mutation_3d(world: &mut EngineWorld, mutation: EntityMutation) {
    match mutation {
        EntityMutation::SetPos3D(id, p) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent)
            {
                tr.position = p;
            }
        }
        EntityMutation::SetRot3D(id, r) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent)
            {
                tr.rotation_deg = r;
            }
        }
        EntityMutation::SetScale3D(id, sc) => {
            world.set_entity_scale(id, sc);
        }
        EntityMutation::LookAt3D(id, target) => {
            let wt = world.world_transform(id);
            let deg = rotation_deg_looking_at(wt.position, target, [0.0, 1.0, 0.0]);
            set_entity_world_rot_deg(world, id, deg);
        }
        EntityMutation::SetDirection3D(id, dir) => {
            let deg = rotation_deg_looking_at([0.0, 0.0, 0.0], dir, [0.0, 1.0, 0.0]);
            set_entity_world_rot_deg(world, id, deg);
        }
        EntityMutation::SetCharacterSize3D(id, half_height, radius) => {
            world.set_character_size_3d(id, half_height, radius);
        }
        EntityMutation::SetVel3D(id, v) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                if let Ok(mut vel) = world.ecs.get::<&mut Velocity>(ent) {
                    vel.linear = v;
                } else {
                    let _ = world.ecs.insert_one(
                        ent,
                        Velocity {
                            linear: v,
                            angular_deg: [0.0, 0.0, 0.0],
                        },
                    );
                }
            }
        }
        EntityMutation::ApplyImpulse3D(id, imp) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                let mass = world
                    .ecs
                    .get::<&flopr_core::RigidBody3D>(ent)
                    .map(|rb| rb.mass.max(0.01))
                    .unwrap_or(1.0);
                let dv = [imp[0] / mass, imp[1] / mass, imp[2] / mass];
                if let Ok(mut vel) = world.ecs.get::<&mut Velocity>(ent) {
                    vel.linear[0] += dv[0];
                    vel.linear[1] += dv[1];
                    vel.linear[2] += dv[2];
                } else {
                    let _ = world.ecs.insert_one(
                        ent,
                        Velocity {
                            linear: dv,
                            angular_deg: [0.0, 0.0, 0.0],
                        },
                    );
                }
            }
        }
        EntityMutation::MoveCharacter3D(id, vel, dt) => {
            let out_v = world.move_character_3d(id, vel, dt);
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut v) = world.ecs.get::<&mut Velocity>(ent)
            {
                v.linear = out_v;
            }
        }
        EntityMutation::PlayAnim3D(id, clip, looping, speed) => {
            ensure_animator_3d(world, id, true, |anim| {
                anim.looping = looping;
                anim.speed = speed;
                anim.play(&clip);
            });
        }
        EntityMutation::CrossfadeAnim3D(id, clip, dur) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.crossfade(&clip, dur);
            }
        }
        EntityMutation::StopAnim3D(id) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.stop();
            }
        }
        EntityMutation::SetAnimSpeed3D(id, speed) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.speed = speed.max(0.0);
            }
        }
        EntityMutation::PlayAnim3DLayer(id, clip, weight, looping, speed, mask) => {
            ensure_animator_3d(world, id, true, |anim| {
                anim.play_layer(&clip, weight, looping, speed, mask);
            });
        }
        EntityMutation::SetAnim3DLayerWeight(id, weight) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.set_layer_weight(weight);
            }
        }
        EntityMutation::StopAnim3DLayer(id) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.stop_layer();
            }
        }
        EntityMutation::SetBoneRotation3D(id, bone, rot_deg) => {
            ensure_animator_3d(world, id, false, |anim| {
                anim.set_bone_rotation(&bone, rot_deg);
            });
        }
        EntityMutation::SetBoneTranslation3D(id, bone, tr) => {
            ensure_animator_3d(world, id, false, |anim| {
                anim.set_bone_translation(&bone, tr);
            });
        }
        EntityMutation::SetBoneOverride3D(id, bone, rot_deg, additive, weight) => {
            ensure_animator_3d(world, id, false, |anim| {
                anim.set_bone_override(
                    &bone,
                    NodeOverride3D {
                        rotation_deg: Some(rot_deg),
                        additive,
                        weight: weight.clamp(0.0, 1.0),
                        ..Default::default()
                    },
                );
            });
        }
        EntityMutation::ClearBoneOverride3D(id, bone) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.clear_bone_override(&bone);
            }
        }
        EntityMutation::ClearBoneOverrides3D(id) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
            {
                anim.clear_bone_overrides();
            }
        }
        EntityMutation::SetMaterialColor3D(id, col) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                if let Ok(mut mat) = world.ecs.get::<&mut Material3D>(ent) {
                    mat.base_color = col;
                    mat.mark_field_set(MaterialField3D::BaseColor);
                }
                if let Ok(mut mesh) = world.ecs.get::<&mut Mesh3D>(ent) {
                    mesh.color = col;
                }
            }
        }
        EntityMutation::SetMaterialPbr3D(id, metallic, roughness) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                let m = metallic.clamp(0.0, 1.0);
                let r = roughness.clamp(0.04, 1.0);
                if let Ok(mut mat) = world.ecs.get::<&mut Material3D>(ent) {
                    mat.metallic = m;
                    mat.roughness = r;
                    mat.mark_field_set(MaterialField3D::Metallic);
                    mat.mark_field_set(MaterialField3D::Roughness);
                } else {
                    let mut mat = Material3D {
                        metallic: m,
                        roughness: r,
                        merge_mode: MaterialMergeMode3D::Override,
                        ..Default::default()
                    };
                    mat.mark_field_set(MaterialField3D::Metallic);
                    mat.mark_field_set(MaterialField3D::Roughness);
                    let _ = world.ecs.insert_one(ent, mat);
                }
            }
        }
        EntityMutation::SetMaterialSurface3D(id, clearcoat, clearcoat_roughness, subsurface, sheen) => {
            if let Some(&ent) = world.id_to_entity.get(&id) {
                let cc = clearcoat.clamp(0.0, 1.0);
                let ccr = clearcoat_roughness.clamp(0.04, 1.0);
                let sss = subsurface.clamp(0.0, 1.0);
                let sh = sheen.clamp(0.0, 1.0);
                if let Ok(mut mat) = world.ecs.get::<&mut Material3D>(ent) {
                    mat.clearcoat = cc;
                    mat.clearcoat_roughness = ccr;
                    mat.subsurface = sss;
                    mat.sheen = sh;
                    mat.mark_field_set(MaterialField3D::Clearcoat);
                    mat.mark_field_set(MaterialField3D::ClearcoatRoughness);
                    mat.mark_field_set(MaterialField3D::Subsurface);
                    mat.mark_field_set(MaterialField3D::Sheen);
                } else {
                    let mut mat = Material3D {
                        clearcoat: cc,
                        clearcoat_roughness: ccr,
                        subsurface: sss,
                        sheen: sh,
                        merge_mode: MaterialMergeMode3D::Override,
                        ..Default::default()
                    };
                    mat.mark_field_set(MaterialField3D::Clearcoat);
                    mat.mark_field_set(MaterialField3D::ClearcoatRoughness);
                    mat.mark_field_set(MaterialField3D::Subsurface);
                    mat.mark_field_set(MaterialField3D::Sheen);
                    let _ = world.ecs.insert_one(ent, mat);
                }
            }
        }
        EntityMutation::SetMaterial3D(id, patch) => {
            crate::api3d_proc::apply_material_patch_to_entity(world, id, *patch);
        }
        EntityMutation::SetShaderParams3D(id, params) => {
            crate::api3d_proc::apply_shader_params_3d(world, id, params);
        }
        EntityMutation::SetLight3DIntensity(id, intensity) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut l) = world.ecs.get::<&mut Light3D>(ent)
            {
                l.intensity = intensity.max(0.0);
            }
        }
        EntityMutation::SetLight3DColor(id, color) => {
            if let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut l) = world.ecs.get::<&mut Light3D>(ent)
            {
                l.color = [
                    color[0].clamp(0.0, 4.0),
                    color[1].clamp(0.0, 4.0),
                    color[2].clamp(0.0, 4.0),
                ];
            }
        }
        EntityMutation::SetEnv3DDof {
            enabled,
            focus_distance,
            focus_range,
            bokeh_radius,
        } => {
            world.env3d.dof_enabled = enabled;
            world.env3d.dof_focus_distance = focus_distance.max(0.1);
            world.env3d.dof_focus_range = focus_range.max(0.25);
            world.env3d.dof_bokeh_radius = bokeh_radius.clamp(0.0, 24.0);
        }
        EntityMutation::SetEnv3DVolumetric {
            intensity,
            anisotropy,
        } => {
            world.env3d.volumetric_intensity = intensity.clamp(0.0, 5.0);
            world.env3d.volumetric_anisotropy = anisotropy.clamp(-0.85, 0.92);
        }
        EntityMutation::SetEnv3DColorGrade {
            temperature,
            tint,
            saturation,
            contrast,
        } => {
            world.env3d.grade_temperature = temperature.clamp(-1.0, 1.0);
            world.env3d.grade_tint = tint.clamp(-1.0, 1.0);
            world.env3d.grade_saturation = saturation.clamp(0.0, 3.0);
            world.env3d.grade_contrast = contrast.clamp(0.2, 3.0);
        }
        EntityMutation::SetEnv3DFog {
            enabled,
            density,
            start,
            end,
        } => {
            world.env3d.fog_enabled = enabled;
            world.env3d.fog_density = density.clamp(0.0, 1.0);
            world.env3d.fog_start = start.max(0.0);
            world.env3d.fog_end = end.max(world.env3d.fog_start + 0.5);
        }
        EntityMutation::SetEnv3DFogDensity(density) => {
            world.env3d.fog_enabled = density > 0.0001;
            world.env3d.fog_density = density.clamp(0.0, 1.0);
        }
        EntityMutation::SetEnv3DFogColor(col) => {
            world.env3d.fog_color = [col[0].clamp(0.0, 2.0), col[1].clamp(0.0, 2.0), col[2].clamp(0.0, 2.0)];
        }
        _ => {}
    }
}

pub(crate) fn rhai_api_3d_reference() -> Value {
    json!({
        "callbacks_3d": [
            "fn on_collision_3d(other) -> other: #{ id, name, tag, nx, ny, nz, depth }",
            "fn on_collision_enter_3d(other) / fn on_collision_exit_3d(other)",
            "fn on_trigger_3d(other) / fn on_trigger_enter_3d(other) / fn on_trigger_exit_3d(other)"
        ],
        "functions_3d": [
            "get_position_3d() / get_rotation_3d() / get_scale_3d() / get_velocity_3d() -> #{ x, y, z }",
            "set_position_3d(x, y, z) / set_rotation_3d(rx, ry, rz) / rotate_3d(dx, dy, dz) / set_scale_3d(sx, sy, sz)",
            "get_forward_3d() / get_right_3d() / get_up_3d() -> #{ x, y, z } / look_at_3d(tx, ty, tz) / look_at_3d_on(id, tx, ty, tz) / set_direction_3d(dx, dy, dz) / set_entity_direction_3d(id, dx, dy, dz)",
            "get_entity_position_3d(id) / set_entity_position_3d(id, x, y, z) / set_entity_rotation_3d(id, rx, ry, rz) / set_entity_scale_3d(id, sx, sy, sz)",
            "set_velocity_3d(vx, vy, vz) / apply_impulse_3d(ix, iy, iz) / set_entity_velocity_3d(id, vx, vy, vz)",
            "move_character_3d(vx, vy, vz) / is_grounded_3d() -> bool / set_character_height_3d(hh) / set_character_radius_3d(r) (+ _on) / get_character_height_3d() / get_character_radius_3d() / can_stand_up_3d(hh) -> bool",
            "raycast_3d(ox, oy, oz, dx, dy, dz, max_dist) / raycast_3d_mask(..., mask) -> #{ id, name, tag, x, y, z, nx, ny, nz, distance } | ()",
            "overlap_sphere_3d(cx, cy, cz, radius) / overlap_sphere_3d_mask(..., mask) -> [id]",
            "find_path_3d(sx, sy, sz, gx, gy, gz) / find_path_3d_ex(..., cell_size, radius, height, step_height) -> [#{ x, y, z }] / is_walkable_3d(x, y, z, radius, height) -> bool",
            "nav_find_path_3d(from, to) -> [[x, y, z]] / nav_is_walkable_3d(pos) -> bool / nav_nearest_point_3d(pos) -> [x, y, z] | [] (queries baked NavGrid3D; pos accepts [x,y,z] or #{x,y,z})",
            "play_anim_3d(clip, looping, speed) / crossfade_anim_3d(clip, duration) / stop_anim_3d() / set_anim_speed_3d(speed) / is_anim_playing_3d() -> bool / get_anim_clip_3d() -> string (+ _on(id, ...) variants)",
            "play_anim_3d_layer(clip, weight, looping, speed[, mask_arr]) / set_anim_3d_layer_weight(weight) / stop_anim_3d_layer() (+ _on variants)",
            "set_bone_rotation_3d(bone, rx, ry, rz) / set_node_rotation_3d(node, rx, ry, rz) / set_bone_translation_3d(bone, tx, ty, tz) / set_bone_override_3d(bone, rx, ry, rz, additive, weight) / clear_bone_override_3d(bone) / clear_bone_overrides_3d() (+ _on variants)",
            "set_material_color_3d(r, g, b, a) / set_material_pbr_3d(metallic, roughness) / set_material_surface_3d(clearcoat, clearcoat_roughness, subsurface, sheen) / set_light_intensity_3d(intensity) / set_light_color_3d(r, g, b) (+ _on variants)",
            "spawn_primitive_3d(name, shape, pos, rot_deg, scale[, opts_map]) -> id (-1 on invalid shape); shapes: cube/box, sphere, cylinder, capsule, plane/quad, cone, pyramid, torus",
            "spawn_proc_mesh_3d(name, mesh_key, positions, normals, uvs, indices, pos[, opts_map]) -> id (-1 on invalid geometry); registers proc:<mesh_key>, auto-computes normals/UVs if empty",
            "set_material_3d(entity_id, mat_map) / set_shader_params_3d(entity_id, p0, p1, p2, p3); opts/mat_map keys: color/base_color, metallic, roughness, emissive, emissive_strength, pattern, pattern_scale, pattern_strength, shader, shader_params, wetness, double_sided, unlit, alpha_mode, alpha_cutoff, clearcoat, clearcoat_roughness, subsurface, sheen, uv_scale, uv_offset (plus spawn opts: collider, is_static, is_trigger, tag, cast_shadows, receive_shadows)",
            "set_dof_3d(enabled, focus_distance, focus_range, bokeh_radius) / set_volumetric_3d(intensity, anisotropy) / set_color_grade_3d(temperature, tint, saturation, contrast) / set_fog_3d(enabled, density, start, end) / set_fog_density_3d(density) / set_fog_color_3d(r, g, b)",
            "play_sfx_spatial_3d(path, volume, pitch, x, y, z, max_dist) / set_listener_3d(px, py, pz, fx, fy, fz, ux, uy, uz)",
            "play_loop_3d(channel, path, volume, x, y, z, max_dist) / set_loop_3d(channel, x, y, z, volume, occlusion) / stop_loop_3d(channel): persistent spatial SFX; occlusion 0.0 open to 1.0 muffled, 32 named channels reset on scene replacement"
        ]
    })
}

#[cfg(test)]
mod tests {
    use crate::ScriptHost;
    use flopr_core::{
        Animator3D, AudioCommand, CharacterController3D, Collider3D, ColliderShape3D, EngineWorld,
        EntityData, Material3D, Mesh3D, Script,
    };
    use std::fs;

    #[test]
    fn spatial_audio_commands_read_existing_ron_and_default_to_no_occlusion() {
        let listener: AudioCommand = ron::from_str(
            "SetListener3D(pos:(1.0,2.0,3.0),forward:(0.0,0.0,-1.0),up:(0.0,1.0,0.0))",
        ).unwrap();
        assert!(matches!(listener, AudioCommand::SetListener3D { pos: [1.0, 2.0, 3.0], .. }));
        let command: AudioCommand = ron::from_str(
            r#"SetLoop3D(channel:"vent",pos:(1.0,0.0,0.0),volume:0.5)"#,
        ).unwrap();
        assert!(matches!(command, AudioCommand::SetLoop3D { occlusion: 0.0, .. }));
    }

    #[test]
    fn rhai_3d_transform_physics_material_and_audio_work() {
        let dir = std::env::temp_dir().join("flopr_script_3d_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let script_src = r#"
fn on_start() {
    set_material_pbr_3d(0.85, 0.2);
    set_material_surface_3d(0.6, 0.12, 0.25, 0.3);
    set_material_color_3d(0.9, 0.3, 0.2, 1.0);
    set_dof_3d(true, 6.5, 3.0, 8.0);
    set_volumetric_3d(0.45, 0.7);
    set_color_grade_3d(0.15, -0.05, 1.2, 1.1);
    set_fog_3d(true, 0.08, 4.0, 40.0);
    set_fog_color_3d(0.55, 0.65, 0.78);
    set_fog_density_3d(0.02);
    set_listener_3d(0.0, 1.0, 5.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0);
    play_sfx_spatial_3d("assets/audio/hit.wav", 0.8, 1.0, 2.0, 1.0, 0.0, 20.0);
    play_loop_3d("fan", "assets/audio/hum.wav", 0.5, 1.0, 2.0, 3.0, 10.0);
    set_loop_3d("fan", 4.0, 5.0, 6.0, 0.4, 0.8);
    stop_loop_3d("fan");
}
fn on_update(dt) {
    move_character_3d(4.0, -9.8, 0.0);
    let hit = raycast_3d(0.0, 2.0, 0.0, 0.0, -1.0, 0.0, 10.0);
    if hit != () {
        set_global("hit_floor", hit.name);
    }
    look_at_3d(10.0, 1.0, 0.0);
}
"#;
        fs::write(dir.join("scripts/actor3d.rhai"), script_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut floor = EntityData::new_empty(0, "Floor3D");
        floor.transform.position = [0.0, -0.5, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut actor = EntityData::new_empty(0, "Hero3D");
        actor.transform.position = [0.0, 1.0, 0.0];
        actor.mesh = Some(Mesh3D::default());
        actor.material3d = Some(Material3D::default());
        actor.character3d = Some(CharacterController3D::default());
        actor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Capsule {
                radius: 0.38,
                half_height: 0.55,
            },
            ..Default::default()
        });
        actor.script = Some(Script {
            path: String::from("scripts/actor3d.rhai"),
            params: Default::default(),
        });
        let actor_id = world.spawn_from_data(actor);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);

        let ent = world.id_to_entity[&actor_id];
        let mat = world.ecs.get::<&Material3D>(ent).unwrap();
        assert!((mat.metallic - 0.85).abs() < 0.01);
        assert!((mat.clearcoat - 0.6).abs() < 0.01);
        assert!((mat.subsurface - 0.25).abs() < 0.01);
        assert!((mat.sheen - 0.3).abs() < 0.01);
        assert!((mat.base_color[0] - 0.9).abs() < 0.01);
        assert!(world.env3d.dof_enabled);
        assert!((world.env3d.dof_focus_distance - 6.5).abs() < 0.01);
        assert!((world.env3d.volumetric_intensity - 0.45).abs() < 0.01);
        assert!((world.env3d.grade_temperature - 0.15).abs() < 0.01);
        assert!((world.env3d.grade_contrast - 1.1).abs() < 0.01);
        assert!(
            world
                .pending_audio
                .iter()
                .any(|c| matches!(c, AudioCommand::PlaySfxSpatial3D { .. }))
        );
        assert!(matches!(
            &world.pending_audio[..],
            [.., AudioCommand::PlayLoop3D { channel, path, max_distance: 10.0, .. },
                AudioCommand::SetLoop3D { pos: [4.0, 5.0, 6.0], volume: 0.4, occlusion: 0.8, .. },
                AudioCommand::StopLoop3D(name)]
            if channel == "fan" && name == "fan" && path == "assets/audio/hum.wav"
        ));
        assert!(world.get_entity_data(actor_id).unwrap().transform.position[0] > 0.01);
        assert!(matches!(
            world.globals.get("hit_floor"),
            Some(flopr_core::ScriptValue::String(s)) if s == "Floor3D"
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhai_3d_anim_layers_queries_and_bone_overrides_work() {
        let dir = std::env::temp_dir().join("flopr_script_3d_anim_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let script_src = r#"
fn on_start() {
    play_anim_3d("idle", true, 1.0);
    set_global("same_tick_clip", get_anim_clip_3d());
    set_global("same_tick_play", is_anim_playing_3d());
}
fn on_update(dt) {
    let puppet = find_id("Puppet");
    set_global("prev_clip", get_anim_clip_3d());
    set_global("prev_play", is_anim_playing_3d());
    crossfade_anim_3d("walk", 0.2);
    set_anim_speed_3d(1.5);
    play_anim_3d_layer("wave", 0.75, true, 1.2, ["arm_r", "head"]);
    set_bone_rotation_3d("head", 10.0, 25.0, 0.0);
    set_bone_translation_3d("torso", 0.0, 0.05, 0.0);
    if puppet > 0 {
        play_anim_3d_on(puppet, "idle", true, 1.0);
        crossfade_anim_3d_on(puppet, "run", 0.15);
        set_node_rotation_3d_on(puppet, "neck", 0.0, -15.0, 0.0);
        set_anim_3d_layer_weight_on(puppet, 0.5);
    }
}
"#;
        fs::write(dir.join("scripts/anim3d.rhai"), script_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.animator3d = Some(Animator3D::default());
        hero.script = Some(Script {
            path: String::from("scripts/anim3d.rhai"),
            params: Default::default(),
        });
        let hero_id = world.spawn_from_data(hero);

        let mut puppet = EntityData::new_empty(0, "Puppet");
        puppet.animator3d = Some(Animator3D::default());
        let puppet_id = world.spawn_from_data(puppet);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 0.016);
        host.step_world(&mut world, 0.016);

        assert!(matches!(
            world.globals.get("same_tick_clip"),
            Some(flopr_core::ScriptValue::String(s)) if s == "idle"
        ));
        assert!(matches!(
            world.globals.get("same_tick_play"),
            Some(flopr_core::ScriptValue::Bool(true))
        ));
        assert!(matches!(
            world.globals.get("prev_clip"),
            Some(flopr_core::ScriptValue::String(s)) if s == "walk"
        ));
        assert!(matches!(
            world.globals.get("prev_play"),
            Some(flopr_core::ScriptValue::Bool(true))
        ));

        let hero_anim = world
            .ecs
            .get::<&Animator3D>(world.id_to_entity[&hero_id])
            .unwrap();
        assert_eq!(hero_anim.current_clip, "walk");
        assert!((hero_anim.speed - 1.5).abs() < 1e-4);
        assert_eq!(hero_anim.overlay_clip.as_deref(), Some("wave"));
        assert!((hero_anim.overlay_weight - 0.75).abs() < 1e-4);
        assert_eq!(hero_anim.overlay_mask, vec!["arm_r", "head"]);
        assert_eq!(
            hero_anim.bone_overrides.get("head").and_then(|o| o.rotation_deg),
            Some([10.0, 25.0, 0.0])
        );
        assert_eq!(
            hero_anim.bone_overrides.get("torso").and_then(|o| o.translation),
            Some([0.0, 0.05, 0.0])
        );

        let puppet_anim = world
            .ecs
            .get::<&Animator3D>(world.id_to_entity[&puppet_id])
            .unwrap();
        assert_eq!(puppet_anim.current_clip, "run");
        assert!(puppet_anim.blend_from_clip.as_deref() == Some("idle"));
        assert_eq!(
            puppet_anim.bone_overrides.get("neck").and_then(|o| o.rotation_deg),
            Some([0.0, -15.0, 0.0])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhai_3d_direction_look_at_and_character_resize_work() {
        let dir = std::env::temp_dir().join("flopr_script_3d_dir_resize_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let script_src = r#"
fn on_update(dt) {
    let lamp = find_id("Lamp");
    if lamp > 0 {
        set_entity_direction_3d(lamp, 0.6, -0.5, -0.6245);
    }
    let beacon = find_id("Beacon");
    if beacon > 0 {
        look_at_3d_on(beacon, 3.0, 2.0, -4.0);
    }
    set_global("hh_before", get_character_height_3d());
    set_global("r_before", get_character_radius_3d());
    set_global("can_stand_blocked", can_stand_up_3d(0.6));
    set_global("can_stand_ok", can_stand_up_3d(0.35));
    set_character_height_3d(0.35);
    set_character_radius_3d(0.25);
}
"#;
        fs::write(dir.join("scripts/ctrl3d.rhai"), script_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut ceiling = EntityData::new_empty(0, "Ceiling");
        ceiling.transform.position = [0.0, 1.55, 0.0];
        ceiling.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [2.0, 0.2, 2.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(ceiling);

        let mut lamp = EntityData::new_empty(0, "Lamp");
        lamp.transform.position = [1.0, 2.0, 1.0];
        let lamp_id = world.spawn_from_data(lamp);

        let mut beacon = EntityData::new_empty(0, "Beacon");
        beacon.transform.position = [0.0, 2.0, 0.0];
        let beacon_id = world.spawn_from_data(beacon);

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.transform.position = [0.0, 0.6, 0.0];
        hero.character3d = Some(CharacterController3D {
            radius: 0.3,
            half_height: 0.3,
            ..Default::default()
        });
        hero.script = Some(Script {
            path: String::from("scripts/ctrl3d.rhai"),
            params: Default::default(),
        });
        let hero_id = world.spawn_from_data(hero);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);

        assert_eq!(
            world.globals.get("can_stand_blocked"),
            Some(&flopr_core::ScriptValue::Bool(false))
        );
        assert_eq!(
            world.globals.get("can_stand_ok"),
            Some(&flopr_core::ScriptValue::Bool(true))
        );

        let lamp_tr = world.get_entity_data(lamp_id).unwrap().transform;
        let fwd = flopr_core::transform_forward(&lamp_tr);
        let want = glam::Vec3::new(0.6, -0.5, -0.6245).normalize();
        assert!((fwd[0] - want.x).abs() < 0.01 && (fwd[1] - want.y).abs() < 0.01 && (fwd[2] - want.z).abs() < 0.01);

        let beacon_tr = world.get_entity_data(beacon_id).unwrap().transform;
        let bfwd = flopr_core::transform_forward(&beacon_tr);
        let bwant = glam::Vec3::new(3.0, 0.0, -4.0).normalize();
        assert!((bfwd[0] - bwant.x).abs() < 0.01 && (bfwd[1] - bwant.y).abs() < 0.01 && (bfwd[2] - bwant.z).abs() < 0.01);

        let ch = world
            .ecs
            .get::<&CharacterController3D>(world.id_to_entity[&hero_id])
            .unwrap();
        assert!((ch.half_height - 0.35).abs() < 1e-4);
        assert!((ch.radius - 0.25).abs() < 1e-4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhai_3d_find_path_routes_around_wall() {
        let dir = std::env::temp_dir().join("flopr_script_3d_nav_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let script_src = r#"
fn on_update(dt) {
    let path = find_path_3d(-3.0, 0.0, 0.0, 3.0, 0.0, 0.0);
    set_global("nav_len", path.len());
    if path.len() > 0 {
        set_global("nav_end_x", path[path.len() - 1].x);
    }
    set_global("wall_blocked", !is_walkable_3d(0.0, 0.0, 0.0, 0.35, 1.6));
    set_global("open_ok", is_walkable_3d(-3.0, 0.0, 0.0, 0.35, 1.6));
}
"#;
        fs::write(dir.join("scripts/nav3d.rhai"), script_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, -0.5, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut wall = EntityData::new_empty(0, "Wall");
        wall.transform.position = [0.0, 1.0, 0.0];
        wall.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [0.4, 1.0, 2.2],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(wall);

        let mut agent = EntityData::new_empty(0, "Agent");
        agent.script = Some(Script {
            path: String::from("scripts/nav3d.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(agent);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);

        let len = match world.globals.get("nav_len") {
            Some(flopr_core::ScriptValue::Int(n)) => *n,
            other => panic!("unexpected nav_len: {other:?}"),
        };
        assert!(len >= 3, "expected detour around wall, got len={len}");
        assert_eq!(
            world.globals.get("wall_blocked"),
            Some(&flopr_core::ScriptValue::Bool(true))
        );
        assert_eq!(
            world.globals.get("open_ok"),
            Some(&flopr_core::ScriptValue::Bool(true))
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhai_navgrid_3d_queries_work() {
        let dir = std::env::temp_dir().join("flopr_script_navgrid_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let script_src = r#"
fn on_update(dt) {
    set_global("walk_open", nav_is_walkable_3d([1.5, 0.0, 2.0]));
    set_global("walk_wall", nav_is_walkable_3d([5.0, 0.0, 0.5]));
    let near = nav_nearest_point_3d([5.0, 0.0, 0.5]);
    set_global("near_len", near.len());
    if near.len() == 3 {
        set_global("near_ok", nav_is_walkable_3d(near));
    }
    let path = nav_find_path_3d([1.5, 0.0, 2.0], [8.5, 0.0, 2.0]);
    set_global("path_len", path.len());
}
"#;
        fs::write(dir.join("scripts/ng.rhai"), script_src).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let plan = flopr_core::Floorplan3D {
            rooms: vec![
                flopr_core::RoomSpec {
                    id: String::from("a"),
                    rect: [0.0, 0.0, 5.0, 4.0],
                    floor_y: 0.0,
                    height: 3.2,
                    wall_thickness: 0.24,
                    floor_material: None,
                    wall_material: None,
                    ceiling_material: None,
                    open_ceiling: false,
                    label: None,
                },
                flopr_core::RoomSpec {
                    id: String::from("b"),
                    rect: [5.0, 0.0, 10.0, 4.0],
                    floor_y: 0.0,
                    height: 3.2,
                    wall_thickness: 0.24,
                    floor_material: None,
                    wall_material: None,
                    ceiling_material: None,
                    open_ceiling: false,
                    label: None,
                },
            ],
            doors: vec![flopr_core::DoorOpening {
                id: String::from("d1"),
                room_a: String::from("a"),
                room_b: Some(String::from("b")),
                wall: flopr_core::CardinalWall::East,
                offset_m: 0.0,
                width_m: 1.2,
                height_m: 2.2,
                has_frame: true,
                door_hinge: false,
            }],
            ..Default::default()
        };
        let report = flopr_core::solve_and_validate_floorplan(&plan);
        world.nav_grid_3d = Some(report.nav_grid);

        let mut agent = EntityData::new_empty(0, "Agent");
        agent.script = Some(Script {
            path: String::from("scripts/ng.rhai"),
            params: Default::default(),
        });
        world.spawn_from_data(agent);

        let mut host = ScriptHost::new();
        host.step_world(&mut world, 1.0 / 60.0);

        assert_eq!(world.globals.get("walk_open"), Some(&flopr_core::ScriptValue::Bool(true)));
        assert_eq!(world.globals.get("walk_wall"), Some(&flopr_core::ScriptValue::Bool(false)));
        assert_eq!(world.globals.get("near_len"), Some(&flopr_core::ScriptValue::Int(3)));
        assert_eq!(world.globals.get("near_ok"), Some(&flopr_core::ScriptValue::Bool(true)));
        match world.globals.get("path_len") {
            Some(flopr_core::ScriptValue::Int(n)) => assert!(*n >= 2, "expected path, got {n}"),
            other => panic!("unexpected path_len: {other:?}"),
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
