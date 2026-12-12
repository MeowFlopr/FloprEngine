use crate::state::EntityMutation;
use crate::state::SharedScriptFrame;
use flopr_core::{
    Animator3D, AudioCommand, EngineWorld, Light3D, Material3D, Mesh3D, NodeOverride3D, Transform,
    Velocity, overlap_sphere_3d, raycast_3d, rotation_deg_looking_at, transform_forward,
    transform_right, transform_up,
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

fn do_raycast_3d(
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
        &[],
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
            overlap_sphere_3d(
                &f.snapshot.bodies_3d,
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
            "overlap_sphere_3d_mask",
            move |cx: f64, cy: f64, cz: f64, radius: f64, mask: i64| -> Array {
                let f = s.lock().unwrap();
                overlap_sphere_3d(
                    &f.snapshot.bodies_3d,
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
                } else {
                    let _ = world.ecs.insert_one(
                        ent,
                        Material3D {
                            metallic: m,
                            roughness: r,
                            ..Default::default()
                        },
                    );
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
                } else {
                    let _ = world.ecs.insert_one(
                        ent,
                        Material3D {
                            clearcoat: cc,
                            clearcoat_roughness: ccr,
                            subsurface: sss,
                            sheen: sh,
                            ..Default::default()
                        },
                    );
                }
            }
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
            "get_forward_3d() / get_right_3d() / get_up_3d() -> #{ x, y, z } / look_at_3d(tx, ty, tz)",
            "get_entity_position_3d(id) / set_entity_position_3d(id, x, y, z) / set_entity_rotation_3d(id, rx, ry, rz) / set_entity_scale_3d(id, sx, sy, sz)",
            "set_velocity_3d(vx, vy, vz) / apply_impulse_3d(ix, iy, iz) / set_entity_velocity_3d(id, vx, vy, vz)",
            "move_character_3d(vx, vy, vz) / is_grounded_3d() -> bool",
            "raycast_3d(ox, oy, oz, dx, dy, dz, max_dist) / raycast_3d_mask(..., mask) -> #{ id, name, tag, x, y, z, nx, ny, nz, distance } | ()",
            "overlap_sphere_3d(cx, cy, cz, radius) / overlap_sphere_3d_mask(..., mask) -> [id]",
            "play_anim_3d(clip, looping, speed) / crossfade_anim_3d(clip, duration) / stop_anim_3d() / set_anim_speed_3d(speed) / is_anim_playing_3d() -> bool / get_anim_clip_3d() -> string (+ _on(id, ...) variants)",
            "play_anim_3d_layer(clip, weight, looping, speed[, mask_arr]) / set_anim_3d_layer_weight(weight) / stop_anim_3d_layer() (+ _on variants)",
            "set_bone_rotation_3d(bone, rx, ry, rz) / set_node_rotation_3d(node, rx, ry, rz) / set_bone_translation_3d(bone, tx, ty, tz) / set_bone_override_3d(bone, rx, ry, rz, additive, weight) / clear_bone_override_3d(bone) / clear_bone_overrides_3d() (+ _on variants)",
            "set_material_color_3d(r, g, b, a) / set_material_pbr_3d(metallic, roughness) / set_material_surface_3d(clearcoat, clearcoat_roughness, subsurface, sheen) / set_light_intensity_3d(intensity) / set_light_color_3d(r, g, b) (+ _on variants)",
            "set_dof_3d(enabled, focus_distance, focus_range, bokeh_radius) / set_volumetric_3d(intensity, anisotropy) / set_color_grade_3d(temperature, tint, saturation, contrast)",
            "play_sfx_spatial_3d(path, volume, pitch, x, y, z, max_dist) / set_listener_3d(px, py, pz, fx, fy, fz, ux, uy, uz)"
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
    set_listener_3d(0.0, 1.0, 5.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0);
    play_sfx_spatial_3d("assets/audio/hit.wav", 0.8, 1.0, 2.0, 1.0, 0.0, 20.0);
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
}
