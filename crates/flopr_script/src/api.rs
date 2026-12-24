use crate::convert::{
    dynamic_to_json, dynamic_to_script_map, dynamic_to_script_value, json_to_dynamic,
    ron_value_to_dynamic, script_value_to_dynamic,
};
use crate::snapshot::{
    script_find_path, script_find_path_by_id, script_move_and_slide, script_overlap_box,
    script_overlap_circle, script_point_query, script_raycast, snapshot_to_map,
};
use crate::state::{
    EntityMutation, ParticleMutation, PendingScriptEvent, SharedScriptFrame, SpawnPrefabReq,
    TimerMutation, TweenMutation, UiMutation,
};
use flopr_core::{
    AssetPack, AudioCommand, BlendMode2D, EasingKind, EntityData, LogLevel, ParticleEmitter2D,
    Sprite2D, TweenProperty, WindowCommand, normalize_rel_path,
};
use rhai::{Array, Dynamic, Engine, Map};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub(crate) fn register_api(
    engine: &mut Engine,
    shared: Arc<Mutex<SharedScriptFrame>>,
    entity_states: Arc<Mutex<HashMap<(u64, usize), Map>>>,
) {
    macro_rules! reg {
        ($name:expr, $body:expr) => {{
            let s = Arc::clone(&shared);
            engine.register_fn($name, move || $body(&s));
        }};
    }

    reg!("self_id", |s: &Arc<Mutex<SharedScriptFrame>>| -> i64 {
        s.lock().unwrap().self_id as i64
    });
    reg!("self_name", |s: &Arc<Mutex<SharedScriptFrame>>| -> String {
        s.lock().unwrap().self_name.clone()
    });
    reg!("self_tag", |s: &Arc<Mutex<SharedScriptFrame>>| -> String {
        s.lock().unwrap().self_tag.clone()
    });
    reg!("get_x", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().pos[0] as f64
    });
    reg!("get_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().pos[1] as f64
    });
    reg!("get_z", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().pos[2] as f64
    });
    reg!("get_world_x", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().world_pos[0] as f64
    });
    reg!("get_world_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().world_pos[1] as f64
    });
    reg!("get_vx", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().vel[0] as f64
    });
    reg!("get_vy", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().vel[1] as f64
    });
    reg!("get_vz", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().vel[2] as f64
    });
    reg!("get_rot_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().rot[1] as f64
    });
    reg!("get_rot_z", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().rot[2] as f64
    });
    reg!("is_grounded", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().is_grounded
    });
    reg!("dt", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().dt as f64
    });
    reg!("time", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().elapsed
    });
    reg!("mouse_x", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().input.mouse_pos[0] as f64
    });
    reg!("mouse_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().input.mouse_pos[1] as f64
    });
    reg!("mouse_delta_x", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().input.mouse_delta[0] as f64
    });
    reg!("mouse_delta_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().input.mouse_delta[1] as f64
    });
    reg!("is_window_focused", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().input.window_focused
    });
    reg!("is_focus_just_lost", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().input.focus_just_lost
    });
    reg!("is_focus_just_gained", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().input.focus_just_gained
    });
    reg!(
        "mouse_world_x",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
            s.lock().unwrap().input.mouse_world[0] as f64
        }
    );
    reg!(
        "mouse_world_y",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
            s.lock().unwrap().input.mouse_world[1] as f64
        }
    );
    reg!(
        "mouse_wheel",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
            s.lock().unwrap().input.mouse_wheel as f64
        }
    );
    reg!("despawn_self", |s: &Arc<Mutex<SharedScriptFrame>>| {
        s.lock().unwrap().despawn_self = true;
    });
    reg!("stop_music", |s: &Arc<Mutex<SharedScriptFrame>>| {
        s.lock().unwrap().audio_queue.push(AudioCommand::StopMusic);
    });

    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_position", move |x: f64, y: f64, z: f64| {
            let mut f = s.lock().unwrap();
            f.pos = [x as f32, y as f32, z as f32];
            f.pos_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_position_2d", move |x: f64, y: f64| {
            let mut f = s.lock().unwrap();
            f.pos[0] = x as f32;
            f.pos[1] = y as f32;
            f.pos_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_velocity", move |vx: f64, vy: f64, vz: f64| {
            let mut f = s.lock().unwrap();
            f.vel = [vx as f32, vy as f32, vz as f32];
            f.vel_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_vx", move |vx: f64| {
            let mut f = s.lock().unwrap();
            f.vel[0] = vx as f32;
            f.vel_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_vy", move |vy: f64| {
            let mut f = s.lock().unwrap();
            f.vel[1] = vy as f32;
            f.vel_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_rotation", move |rx: f64, ry: f64, rz: f64| {
            let mut f = s.lock().unwrap();
            f.rot = [rx as f32, ry as f32, rz as f32];
            f.rot_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_scale", move |sx: f64, sy: f64, sz: f64| {
            let mut f = s.lock().unwrap();
            f.scale = [sx as f32, sy as f32, sz as f32];
            f.scale_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_color", move |r: f64, g: f64, b: f64, a: f64| {
            let mut f = s.lock().unwrap();
            f.color = [r as f32, g as f32, b as f32, a as f32];
            f.color_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_flip_x", move |flip: bool| {
            let mut f = s.lock().unwrap();
            f.flip_x = flip;
            f.flip_x_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_flip_y", move |flip: bool| {
            let mut f = s.lock().unwrap();
            f.flip_y = flip;
            f.flip_y_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_frame", move |frame_idx: i64| {
            let mut f = s.lock().unwrap();
            f.frame = frame_idx.max(0) as u32;
            f.frame_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim",
            move |start: i64, end: i64, fps: f64, looping: bool| {
                let mut f = s.lock().unwrap();
                f.anim_start = start.max(0) as u32;
                f.anim_end = end.max(start).max(0) as u32;
                f.anim_fps = fps.max(0.0) as f32;
                f.anim_looping = looping;
                f.anim_playing = true;
                f.anim_clip = None;
                f.anim_clip_request = None;
                f.anim_stop_request = false;
                f.anim_dirty = true;
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim", move |name: &str| {
            let mut f = s.lock().unwrap();
            if let Some(clip) = f.anim_clips.get(name).copied() {
                f.anim_start = clip.start_frame;
                f.anim_end = clip.end_frame;
                f.anim_fps = clip.fps;
                f.anim_looping = clip.looping;
                f.anim_playing = true;
                f.anim_clip = Some(name.to_string());
                f.anim_clip_request = Some(name.to_string());
                f.anim_stop_request = false;
                f.anim_dirty = true;
            } else {
                f.logs.push((
                    LogLevel::Warn,
                    format!("Animation clip '{name}' not found"),
                ));
            }
        });
    }
    reg!("stop_anim", |s: &Arc<Mutex<SharedScriptFrame>>| {
        let mut f = s.lock().unwrap();
        f.anim_playing = false;
        f.anim_stop_request = true;
        f.anim_clip_request = None;
    });
    reg!("get_anim", |s: &Arc<Mutex<SharedScriptFrame>>| -> String {
        s.lock().unwrap().anim_clip.clone().unwrap_or_default()
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_param", move |name: &str| -> Dynamic {
            let f = s.lock().unwrap();
            f.params
                .get(name)
                .map(script_value_to_dynamic)
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "get_param_or",
            move |name: &str, fallback: Dynamic| -> Dynamic {
                let f = s.lock().unwrap();
                f.params
                    .get(name)
                    .map(script_value_to_dynamic)
                    .unwrap_or(fallback)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_state", move |key: &str| -> Dynamic {
            s.lock()
                .unwrap()
                .entity_state
                .get(key)
                .cloned()
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "get_state_or",
            move |key: &str, fallback: Dynamic| -> Dynamic {
                s.lock()
                    .unwrap()
                    .entity_state
                    .get(key)
                    .cloned()
                    .unwrap_or(fallback)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_state", move |key: &str, val: Dynamic| {
            let mut f = s.lock().unwrap();
            f.entity_state.insert(key.into(), val);
            f.entity_state_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("has_state", move |key: &str| -> bool {
            s.lock().unwrap().entity_state.contains_key(key)
        });
    }
    reg!("clear_state", |s: &Arc<Mutex<SharedScriptFrame>>| {
        let mut f = s.lock().unwrap();
        f.entity_state.clear();
        f.entity_state_dirty = true;
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_key_down", move |key: &str| -> bool {
            s.lock().unwrap().input.is_key_down(key)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_key_just_pressed", move |key: &str| -> bool {
            s.lock().unwrap().input.is_key_just_pressed(key)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_key_just_released", move |key: &str| -> bool {
            s.lock().unwrap().input.is_key_just_released(key)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_action_down", move |action: &str| -> bool {
            let f = s.lock().unwrap();
            f.input.is_action_down(action, &f.input_map)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_action_just_pressed", move |action: &str| -> bool {
            let f = s.lock().unwrap();
            f.input.is_action_just_pressed(action, &f.input_map)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_action_just_released", move |action: &str| -> bool {
            let f = s.lock().unwrap();
            f.input.is_action_just_released(action, &f.input_map)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_mouse_down", move |btn: &str| -> bool {
            s.lock().unwrap().input.is_mouse_down(btn)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_mouse_just_pressed", move |btn: &str| -> bool {
            s.lock().unwrap().input.is_mouse_just_pressed(btn)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_mouse_just_released", move |btn: &str| -> bool {
            s.lock().unwrap().input.is_mouse_just_released(btn)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_ui_button_clicked", move |name: &str| -> bool {
            s.lock().unwrap().clicked_ui_buttons.contains(name)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_text", move |name: &str, text: Dynamic| {
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetText(name.to_string(), text.to_string()));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_ui_value", move |name: &str| -> Dynamic {
            let f = s.lock().unwrap();
            f.snapshot
                .ui_values
                .get(name)
                .map(script_value_to_dynamic)
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_value", move |name: &str, val: Dynamic| {
            let sv = dynamic_to_script_value(val);
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetValue(name.to_string(), sv));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_focused_ui", move || -> String {
            s.lock()
                .unwrap()
                .snapshot
                .focused_ui
                .clone()
                .unwrap_or_default()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_focused_ui", move |name: &str| {
            let target = if name.trim().is_empty() {
                None
            } else {
                Some(name.to_string())
            };
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetFocused(target));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("gamepad_axis", move |axis: &str| -> f64 {
            s.lock().unwrap().input.gamepad_axis(axis) as f64
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_gamepad_down", move |pad_id: i64, btn: &str| -> bool {
            if pad_id < 0 {
                return false;
            }
            s.lock()
                .unwrap()
                .input
                .is_gamepad_button_down(pad_id as usize, btn)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "is_gamepad_just_pressed",
            move |pad_id: i64, btn: &str| -> bool {
                if pad_id < 0 {
                    return false;
                }
                s.lock()
                    .unwrap()
                    .input
                    .is_gamepad_button_just_pressed(pad_id as usize, btn)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("gamepad_axis_id", move |pad_id: i64, axis: &str| -> f64 {
            if pad_id < 0 {
                return 0.0;
            }
            s.lock()
                .unwrap()
                .input
                .gamepad_axis_for(pad_id as usize, axis) as f64
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_action_bindings", move |action: &str| -> Array {
            let f = s.lock().unwrap();
            f.input_map
                .get(action)
                .map(|keys| keys.iter().map(|k| Dynamic::from(k.clone())).collect())
                .unwrap_or_default()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_action_bindings",
            move |action: &str, keys: Array| {
                let list: Vec<String> = keys
                    .into_iter()
                    .map(|v| v.to_string().trim().to_ascii_lowercase())
                    .filter(|v| !v.is_empty())
                    .collect();
                let mut f = s.lock().unwrap();
                f.input_map.insert(action.trim().to_string(), list.clone());
                f.action_binding_mutations
                    .push((action.to_string(), list));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("touch_count", move || -> i64 {
            s.lock().unwrap().input.touch_count() as i64
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("touches", move || -> Array {
            let f = s.lock().unwrap();
            f.input
                .active_touches()
                .iter()
                .map(|t| Dynamic::from_map(touch_to_map(t)))
                .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("touches_just_started", move || -> Array {
            let f = s.lock().unwrap();
            f.input
                .just_started_touches
                .iter()
                .map(|t| Dynamic::from_map(touch_to_map(t)))
                .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("touches_just_ended", move || -> Array {
            let f = s.lock().unwrap();
            f.input
                .just_ended_touches
                .iter()
                .map(|t| Dynamic::from_map(touch_to_map(t)))
                .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_touch", move |id: i64| -> Dynamic {
            if id < 0 {
                return Dynamic::UNIT;
            }
            let f = s.lock().unwrap();
            if let Some(t) = f.input.touch_by_id(id as u64) {
                Dynamic::from_map(touch_to_map(t))
            } else {
                Dynamic::UNIT
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_touch_down", move |id: i64| -> bool {
            if id < 0 {
                return false;
            }
            s.lock().unwrap().input.touch_by_id(id as u64).is_some()
        });
    }
    engine.register_fn("is_mobile", || -> bool {
        cfg!(any(target_os = "android", target_os = "ios"))
    });
    engine.register_fn("platform", || -> String {
        if cfg!(target_os = "android") {
            String::from("android")
        } else if cfg!(target_os = "ios") {
            String::from("ios")
        } else if cfg!(target_arch = "wasm32") {
            String::from("wasm")
        } else if cfg!(target_os = "windows") {
            String::from("windows")
        } else if cfg!(target_os = "macos") {
            String::from("macos")
        } else if cfg!(target_os = "linux") {
            String::from("linux")
        } else {
            String::from("unknown")
        }
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim_player", move |clip: &str| {
            let mut f = s.lock().unwrap();
            f.anim_player_play_request = Some(clip.to_string());
            f.anim_player_blend_request = None;
            f.anim_player_stop_request = false;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "crossfade_anim_player",
            move |clip: &str, duration: f64| {
                let mut f = s.lock().unwrap();
                f.anim_player_blend_request = Some((clip.to_string(), duration.max(0.0) as f32));
                f.anim_player_play_request = None;
                f.anim_player_stop_request = false;
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_anim_player", move || {
            let mut f = s.lock().unwrap();
            f.anim_player_stop_request = true;
            f.anim_player_play_request = None;
            f.anim_player_blend_request = None;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_player_speed", move |speed: f64| {
            s.lock().unwrap().anim_player_speed_request = Some(speed as f32);
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_progress",
            move |name: &str, value: f64, max_val: f64| {
                s.lock().unwrap().ui_mutations.push(UiMutation::SetProgress(
                    name.to_string(),
                    value as f32,
                    max_val as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_visible", move |name: &str, visible: bool| {
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetVisible(name.to_string(), visible));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_visible_chars", move |name: &str, count: i64| {
            let val = if count < 0 { None } else { Some(count as u32) };
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetVisibleChars(name.to_string(), val));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_alpha", move |name: &str, alpha: f64| {
            s.lock().unwrap().ui_mutations.push(UiMutation::SetAlpha(
                name.to_string(),
                (alpha as f32).clamp(0.0, 1.0),
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_text_by_id", move |id: i64, text: Dynamic| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetTextById(id as u64, text.to_string()));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_progress_by_id",
            move |id: i64, value: f64, max_val: f64| {
                if id > 0 {
                    s.lock().unwrap().ui_mutations.push(UiMutation::SetProgressById(
                        id as u64,
                        value as f32,
                        max_val as f32,
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_progress_trail",
            move |name: &str, value: f64, max_val: f64, trail_val: f64| {
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetProgressTrail(
                        name.to_string(),
                        value as f32,
                        max_val as f32,
                        trail_val as f32,
                    ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_progress_trail_by_id",
            move |id: i64, value: f64, max_val: f64, trail_val: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .ui_mutations
                        .push(UiMutation::SetProgressTrailById(
                            id as u64,
                            value as f32,
                            max_val as f32,
                            trail_val as f32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_punch_scale",
            move |name: &str, scale: f64, duration: f64| {
                s.lock().unwrap().ui_mutations.push(UiMutation::PunchScale(
                    name.to_string(),
                    scale as f32,
                    duration as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_punch_scale_by_id",
            move |id: i64, scale: f64, duration: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .ui_mutations
                        .push(UiMutation::PunchScaleById(
                            id as u64,
                            scale as f32,
                            duration as f32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("ui_shake", move |name: &str, amp_px: f64, duration: f64| {
            s.lock().unwrap().ui_mutations.push(UiMutation::Shake(
                name.to_string(),
                amp_px as f32,
                duration as f32,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_shake_by_id",
            move |id: i64, amp_px: f64, duration: f64| {
                if id > 0 {
                    s.lock().unwrap().ui_mutations.push(UiMutation::ShakeById(
                        id as u64,
                        amp_px as f32,
                        duration as f32,
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_flash",
            move |name: &str, r: f64, g: f64, b: f64, a: f64, duration: f64| {
                s.lock().unwrap().ui_mutations.push(UiMutation::Flash(
                    name.to_string(),
                    [
                        (r as f32).clamp(0.0, 1.0),
                        (g as f32).clamp(0.0, 1.0),
                        (b as f32).clamp(0.0, 1.0),
                        (a as f32).clamp(0.0, 1.0),
                    ],
                    duration as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_flash",
            move |name: &str, color: rhai::Array, duration: f64| {
                let chan = |i: usize, d: f32| -> f32 {
                    color
                        .get(i)
                        .and_then(|v| v.as_float().ok().or_else(|| v.as_int().ok().map(|n| n as f64)))
                        .map(|f| (f as f32).clamp(0.0, 1.0))
                        .unwrap_or(d)
                };
                s.lock().unwrap().ui_mutations.push(UiMutation::Flash(
                    name.to_string(),
                    [chan(0, 1.0), chan(1, 1.0), chan(2, 1.0), chan(3, 1.0)],
                    duration as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "ui_flash_by_id",
            move |id: i64, r: f64, g: f64, b: f64, a: f64, duration: f64| {
                if id > 0 {
                    s.lock().unwrap().ui_mutations.push(UiMutation::FlashById(
                        id as u64,
                        [
                            (r as f32).clamp(0.0, 1.0),
                            (g as f32).clamp(0.0, 1.0),
                            (b as f32).clamp(0.0, 1.0),
                            (a as f32).clamp(0.0, 1.0),
                        ],
                        duration as f32,
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_visible_by_id", move |id: i64, visible: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetVisibleById(id as u64, visible));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_group_visible", move |name: &str, visible: bool| {
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetGroupVisible(name.to_string(), visible));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_group_visible_by_id", move |id: i64, visible: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetGroupVisibleById(id as u64, visible));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_visible_chars_by_id", move |id: i64, count: i64| {
            if id > 0 {
                let val = if count < 0 { None } else { Some(count as u32) };
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetVisibleCharsById(id as u64, val));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_alpha_by_id", move |id: i64, alpha: f64| {
            if id > 0 {
                s.lock().unwrap().ui_mutations.push(UiMutation::SetAlphaById(
                    id as u64,
                    (alpha as f32).clamp(0.0, 1.0),
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_ui_hovered", move |name: &str| -> bool {
            s.lock().unwrap().hovered_ui_elements.contains(name)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_ui_hovered_by_id", move |id: i64| -> bool {
            id > 0 && s.lock().unwrap().hovered_ui_ids.contains(&(id as u64))
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_color",
            move |name: &str, r: f64, g: f64, b: f64, a: f64| {
                s.lock().unwrap().ui_mutations.push(UiMutation::SetColor(
                    name.to_string(),
                    [
                        (r as f32).clamp(0.0, 1.0),
                        (g as f32).clamp(0.0, 1.0),
                        (b as f32).clamp(0.0, 1.0),
                        (a as f32).clamp(0.0, 1.0),
                    ],
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_ui_color_by_id",
            move |id: i64, r: f64, g: f64, b: f64, a: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .ui_mutations
                        .push(UiMutation::SetColorById(
                            id as u64,
                            [
                                (r as f32).clamp(0.0, 1.0),
                                (g as f32).clamp(0.0, 1.0),
                                (b as f32).clamp(0.0, 1.0),
                                (a as f32).clamp(0.0, 1.0),
                            ],
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_offset", move |name: &str, x: f64, y: f64| {
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetOffset(name.to_string(), [x as f32, y as f32]));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_offset_by_id", move |id: i64, x: f64, y: f64| {
            if id > 0 {
                s.lock().unwrap().ui_mutations.push(UiMutation::SetOffsetById(
                    id as u64,
                    [x as f32, y as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_size", move |name: &str, w: f64, h: f64| {
            s.lock().unwrap().ui_mutations.push(UiMutation::SetSize(
                name.to_string(),
                [(w as f32).max(0.0), (h as f32).max(0.0)],
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_size_by_id", move |id: i64, w: f64, h: f64| {
            if id > 0 {
                s.lock().unwrap().ui_mutations.push(UiMutation::SetSizeById(
                    id as u64,
                    [(w as f32).max(0.0), (h as f32).max(0.0)],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_ui_value_by_id", move |id: i64| -> Dynamic {
            if id <= 0 {
                return Dynamic::UNIT;
            }
            let f = s.lock().unwrap();
            f.snapshot
                .ui_values_by_id
                .get(&(id as u64))
                .map(script_value_to_dynamic)
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_ui_value_by_id", move |id: i64, val: Dynamic| {
            if id > 0 {
                let sv = dynamic_to_script_value(val);
                s.lock()
                    .unwrap()
                    .ui_mutations
                    .push(UiMutation::SetValueById(id as u64, sv));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_focused_ui_by_id", move |id: i64| {
            let target = if id > 0 { Some(id as u64) } else { None };
            s.lock()
                .unwrap()
                .ui_mutations
                .push(UiMutation::SetFocusedById(target));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_sfx", move |path: &str| {
            s.lock().unwrap().audio_queue.push(AudioCommand::PlaySfx {
                path: path.to_string(),
                volume: 1.0,
                pitch: 1.0,
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_sfx", move |path: &str, volume: f64| {
            s.lock().unwrap().audio_queue.push(AudioCommand::PlaySfx {
                path: path.to_string(),
                volume: volume as f32,
                pitch: 1.0,
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_sfx", move |path: &str, volume: f64, pitch: f64| {
            s.lock().unwrap().audio_queue.push(AudioCommand::PlaySfx {
                path: path.to_string(),
                volume: volume as f32,
                pitch: pitch as f32,
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_music",
            move |path: &str, volume: f64, looping: bool| {
                s.lock().unwrap().audio_queue.push(AudioCommand::PlayMusic {
                    path: path.to_string(),
                    volume: volume as f32,
                    looping,
                });
            },
        );
    }
    reg!("pause_music", |s: &Arc<Mutex<SharedScriptFrame>>| {
        s.lock().unwrap().audio_queue.push(AudioCommand::PauseMusic);
    });
    reg!("resume_music", |s: &Arc<Mutex<SharedScriptFrame>>| {
        s.lock().unwrap().audio_queue.push(AudioCommand::ResumeMusic);
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_master_volume", move |volume: f64| {
            s.lock()
                .unwrap()
                .audio_queue
                .push(AudioCommand::SetMasterVolume(volume as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_sfx_volume", move |volume: f64| {
            s.lock()
                .unwrap()
                .audio_queue
                .push(AudioCommand::SetSfxVolume(volume as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_music_volume", move |volume: f64| {
            s.lock()
                .unwrap()
                .audio_queue
                .push(AudioCommand::SetMusicVolume(volume as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "crossfade_music",
            move |path: &str, volume: f64, looping: bool, duration: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::CrossfadeMusic {
                    path: path.to_string(),
                    volume: volume as f32,
                    looping,
                    duration: duration as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_ambient",
            move |channel: &str, path: &str, volume: f64, looping: bool| {
                s.lock().unwrap().audio_queue.push(AudioCommand::PlayAmbient {
                    channel: channel.to_string(),
                    path: path.to_string(),
                    volume: volume as f32,
                    looping,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_ambient", move |channel: &str| {
            s.lock().unwrap().audio_queue.push(AudioCommand::StopAmbient {
                channel: channel.to_string(),
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_sfx_at",
            move |path: &str, x: f64, y: f64, volume: f64, max_dist: f64| {
                s.lock().unwrap().audio_queue.push(AudioCommand::PlaySfxSpatial {
                    path: path.to_string(),
                    volume: volume as f32,
                    pitch: 1.0,
                    pos: [x as f32, y as f32],
                    max_distance: max_dist as f32,
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_audio_listener", move |x: f64, y: f64| {
            s.lock()
                .unwrap()
                .audio_queue
                .push(AudioCommand::SetListenerPos([x as f32, y as f32]));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_parent", move |child_id: i64, parent_id: i64| {
            if child_id > 0 {
                let p = if parent_id > 0 {
                    Some(parent_id as u64)
                } else {
                    None
                };
                s.lock()
                    .unwrap()
                    .parent_mutations
                    .push((child_id as u64, p));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_parent", move |child_id: i64| {
            if child_id > 0 {
                s.lock()
                    .unwrap()
                    .parent_mutations
                    .push((child_id as u64, None));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_tile",
            move |name: &str, col: i64, row: i64, tile_id: i64| {
                if tile_id >= 0 {
                    s.lock().unwrap().tile_mutations.push((
                        name.to_string(),
                        col as i32,
                        row as i32,
                        Some(tile_id as u32),
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_tile", move |name: &str, col: i64, row: i64| {
            s.lock().unwrap().tile_mutations.push((
                name.to_string(),
                col as i32,
                row as i32,
                None,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_tile", move |name: &str, col: i64, row: i64| -> i64 {
            let f = s.lock().unwrap();
            f.snapshot
                .tilemaps
                .iter()
                .find(|tm| tm.name == name)
                .and_then(|tm| tm.tiles.get(&(col as i32, row as i32)))
                .map(|&id| id as i64)
                .unwrap_or(-1)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_tile_by_id",
            move |id: i64, col: i64, row: i64, tile_id: i64| {
                if id > 0 && tile_id >= 0 {
                    s.lock().unwrap().tile_id_mutations.push((
                        id as u64,
                        col as i32,
                        row as i32,
                        Some(tile_id as u32),
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("clear_tile_by_id", move |id: i64, col: i64, row: i64| {
            if id > 0 {
                s.lock().unwrap().tile_id_mutations.push((
                    id as u64,
                    col as i32,
                    row as i32,
                    None,
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_tile_by_id", move |id: i64, col: i64, row: i64| -> i64 {
            if id <= 0 {
                return -1;
            }
            let f = s.lock().unwrap();
            f.snapshot
                .tilemaps
                .iter()
                .find(|tm| tm.id == id as u64)
                .and_then(|tm| tm.tiles.get(&(col as i32, row as i32)))
                .map(|&tid| tid as i64)
                .unwrap_or(-1)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("find_position", move |name: &str| -> Dynamic {
            let f = s.lock().unwrap();
            if let Some(ent) = f.snapshot.get_by_name(name).filter(|e| e.active) {
                let mut map = Map::new();
                map.insert("x".into(), Dynamic::from(ent.pos[0] as f64));
                map.insert("y".into(), Dynamic::from(ent.pos[1] as f64));
                map.insert("z".into(), Dynamic::from(ent.pos[2] as f64));
                Dynamic::from_map(map)
            } else {
                Dynamic::UNIT
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("find_id", move |name: &str| -> i64 {
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_name(name)
                .map(|e| e.id as i64)
                .unwrap_or(-1)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("find_by_name", move |name: &str| -> Dynamic {
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_name(name)
                .map(|e| Dynamic::from_map(snapshot_to_map(e)))
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("find_by_tag", move |tag: &str| -> Array {
            let f = s.lock().unwrap();
            f.snapshot
                .entities
                .iter()
                .filter(|e| e.active && e.tag == tag)
                .map(|e| Dynamic::from_map(snapshot_to_map(e)))
                .collect()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_entity", move |id: i64| -> Dynamic {
            if id <= 0 {
                return Dynamic::UNIT;
            }
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_id(id as u64)
                .map(|e| Dynamic::from_map(snapshot_to_map(e)))
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_pos", move |id: i64, x: f64, y: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetPos(id as u64, [x as f32, y as f32]));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_vel", move |id: i64, vx: f64, vy: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetVel(id as u64, [vx as f32, vy as f32]));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_active", move |id: i64, active: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetActive(id as u64, active));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_entity_color",
            move |id: i64, r: f64, g: f64, b: f64, a: f64| {
                if id > 0 {
                    s.lock().unwrap().entity_mutations.push(EntityMutation::SetColor(
                        id as u64,
                        [r as f32, g as f32, b as f32, a as f32],
                    ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_scale", move |id: i64, sx: f64, sy: f64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetScale(
                    id as u64,
                    [sx as f32, sy as f32],
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_rot_z", move |id: i64, deg: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetRotZ(id as u64, deg as f32));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_frame", move |id: i64, frame: i64| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetFrame(
                    id as u64,
                    frame.max(0) as u32,
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_flip_x", move |id: i64, flip: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetFlipX(id as u64, flip));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_flip_y", move |id: i64, flip: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetFlipY(id as u64, flip));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_texture", move |id: i64, path: &str| {
            if id > 0 {
                let tex = (!path.trim().is_empty()).then(|| path.to_string());
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetTexture(id as u64, tex));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_layer", move |id: i64, layer: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetLayer(id as u64, layer as i32));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_entity_uv",
            move |id: i64, u: f64, v: f64, su: f64, sv: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetUv(
                            id as u64,
                            [u as f32, v as f32],
                            [su as f32, sv as f32],
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim_on", move |id: i64, clip: &str| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::PlayAnimClip(id as u64, clip.to_string()));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "play_anim_on",
            move |id: i64, start: i64, end: i64, fps: f64, looping: bool| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::PlayAnimRange(
                            id as u64,
                            start.max(0) as u32,
                            end.max(0) as u32,
                            fps.max(0.1) as f32,
                            looping,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_anim_on", move |id: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::StopAnim(id as u64));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("play_anim_player_on", move |id: i64, clip: &str| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::PlayAnimPlayer(id as u64, clip.to_string()));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "crossfade_anim_player_on",
            move |id: i64, clip: &str, duration: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::CrossfadeAnimPlayer(
                            id as u64,
                            clip.to_string(),
                            duration.max(0.0) as f32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("stop_anim_player_on", move |id: i64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::StopAnimPlayer(id as u64));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_anim_player_speed_on", move |id: i64, speed: f64| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetAnimPlayerSpeed(id as u64, speed as f32));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_param", move |id: i64, key: &str, val: Dynamic| {
            if id > 0 {
                s.lock().unwrap().entity_mutations.push(EntityMutation::SetParam(
                    id as u64,
                    key.to_string(),
                    dynamic_to_script_value(val),
                ));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_persistent", move |persistent: bool| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::SetPersistent(id, persistent));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_persistent", move |id: i64, persistent: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetPersistent(id as u64, persistent));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_entity_param", move |id: i64, key: &str| -> Dynamic {
            if id <= 0 {
                return Dynamic::UNIT;
            }
            let f = s.lock().unwrap();
            f.snapshot
                .get_by_id(id as u64)
                .and_then(|e| e.params.get(key))
                .map(script_value_to_dynamic)
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        let es = Arc::clone(&entity_states);
        engine.register_fn("get_entity_state", move |id: i64, key: &str| -> Dynamic {
            if id <= 0 {
                return Dynamic::UNIT;
            }
            let tid = id as u64;
            {
                let f = s.lock().unwrap();
                if tid == f.self_id
                    && let Some(val) = f.entity_state.get(key)
                {
                    return val.clone();
                }
            }
            let states = es.lock().unwrap();
            if let Some(val) = states.get(&(tid, 0)).and_then(|m| m.get(key)) {
                return val.clone();
            }
            let mut matching_slots: Vec<usize> = states
                .keys()
                .filter_map(|&(eid, slot)| (eid == tid && slot > 0).then_some(slot))
                .collect();
            matching_slots.sort_unstable();
            for slot in matching_slots {
                if let Some(val) = states.get(&(tid, slot)).and_then(|m| m.get(key)) {
                    return val.clone();
                }
            }
            Dynamic::UNIT
        });
    }
    {
        let s = Arc::clone(&shared);
        let es = Arc::clone(&entity_states);
        engine.register_fn(
            "set_entity_state",
            move |id: i64, key: &str, val: Dynamic| {
                if id <= 0 {
                    return;
                }
                let tid = id as u64;
                let target_slot = {
                    let mut states = es.lock().unwrap();
                    let slot = if states
                        .get(&(tid, 0))
                        .is_some_and(|m| m.contains_key(key))
                    {
                        0
                    } else {
                        let mut matching_slots: Vec<usize> = states
                            .keys()
                            .filter_map(|&(eid, sl)| (eid == tid && sl > 0).then_some(sl))
                            .collect();
                        matching_slots.sort_unstable();
                        matching_slots
                            .into_iter()
                            .find(|&sl| states.get(&(tid, sl)).is_some_and(|m| m.contains_key(key)))
                            .unwrap_or(0)
                    };
                    states
                        .entry((tid, slot))
                        .or_default()
                        .insert(key.into(), val.clone());
                    slot
                };
                let mut f = s.lock().unwrap();
                if tid == f.self_id && target_slot == f.self_slot {
                    f.entity_state.insert(key.into(), val);
                    f.entity_state_dirty = true;
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        let es = Arc::clone(&entity_states);
        engine.register_fn(
            "get_entity_state_slot",
            move |id: i64, slot: i64, key: &str| -> Dynamic {
                if id <= 0 || slot < 0 {
                    return Dynamic::UNIT;
                }
                let tid = id as u64;
                let tslot = slot as usize;
                {
                    let f = s.lock().unwrap();
                    if tid == f.self_id && tslot == f.self_slot {
                        return f.entity_state.get(key).cloned().unwrap_or(Dynamic::UNIT);
                    }
                }
                es.lock()
                    .unwrap()
                    .get(&(tid, tslot))
                    .and_then(|m| m.get(key))
                    .cloned()
                    .unwrap_or(Dynamic::UNIT)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        let es = Arc::clone(&entity_states);
        engine.register_fn(
            "set_entity_state_slot",
            move |id: i64, slot: i64, key: &str, val: Dynamic| {
                if id <= 0 || slot < 0 {
                    return;
                }
                let tid = id as u64;
                let tslot = slot as usize;
                es.lock()
                    .unwrap()
                    .entry((tid, tslot))
                    .or_default()
                    .insert(key.into(), val.clone());
                let mut f = s.lock().unwrap();
                if tid == f.self_id && tslot == f.self_slot {
                    f.entity_state.insert(key.into(), val);
                    f.entity_state_dirty = true;
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_shader_params",
            move |x: f64, y: f64, z: f64, w: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::SetShaderParams(
                    id,
                    [x as f32, y as f32, z as f32, w as f32],
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_entity_shader_params",
            move |id: i64, x: f64, y: f64, z: f64, w: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetShaderParams(
                            id as u64,
                            [x as f32, y as f32, z as f32, w as f32],
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_light",
            move |r: f64, g: f64, b: f64, intensity: f64, radius: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::SetLight(
                    id,
                    [r as f32, g as f32, b as f32],
                    intensity as f32,
                    radius as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_light_enabled", move |enabled: bool| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.entity_mutations
                .push(EntityMutation::SetLightEnabled(id, enabled));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_entity_light",
            move |id: i64, r: f64, g: f64, b: f64, intensity: f64, radius: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetLight(
                            id as u64,
                            [r as f32, g as f32, b as f32],
                            intensity as f32,
                            radius as f32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_entity_light_enabled", move |id: i64, enabled: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetLightEnabled(id as u64, enabled));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_light_cone",
            move |direction_deg: f64, cone_angle_deg: f64, softness: f64| {
                let mut f = s.lock().unwrap();
                let id = f.self_id;
                f.entity_mutations.push(EntityMutation::SetLightCone(
                    id,
                    direction_deg as f32,
                    cone_angle_deg as f32,
                    softness as f32,
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_entity_light_cone",
            move |id: i64, direction_deg: f64, cone_angle_deg: f64, softness: f64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetLightCone(
                            id as u64,
                            direction_deg as f32,
                            cone_angle_deg as f32,
                            softness as f32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "set_collider_layer",
            move |id: i64, layer: i64, mask: i64| {
                if id > 0 {
                    s.lock()
                        .unwrap()
                        .entity_mutations
                        .push(EntityMutation::SetColliderLayer(
                            id as u64,
                            layer.max(0) as u32,
                            mask.max(0) as u32,
                        ));
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_collider_trigger", move |id: i64, is_trigger: bool| {
            if id > 0 {
                s.lock()
                    .unwrap()
                    .entity_mutations
                    .push(EntityMutation::SetColliderTrigger(id as u64, is_trigger));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "overlap_circle",
            move |x: f64, y: f64, radius: f64| -> Array {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_overlap_circle(&snap, self_id, x, y, radius, u32::MAX)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "overlap_circle_mask",
            move |x: f64, y: f64, radius: f64, mask: i64| -> Array {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_overlap_circle(&snap, self_id, x, y, radius, mask.max(0) as u32)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "overlap_box",
            move |x: f64, y: f64, hw: f64, hh: f64| -> Array {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_overlap_box(&snap, self_id, x, y, hw, hh, u32::MAX)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "overlap_box_mask",
            move |x: f64, y: f64, hw: f64, hh: f64, mask: i64| -> Array {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_overlap_box(&snap, self_id, x, y, hw, hh, mask.max(0) as u32)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("point_query", move |x: f64, y: f64| -> Array {
            let (snap, self_id) = {
                let f = s.lock().unwrap();
                (Arc::clone(&f.snapshot), f.self_id)
            };
            script_point_query(&snap, self_id, x, y, u32::MAX)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("point_query_mask", move |x: f64, y: f64, mask: i64| -> Array {
            let (snap, self_id) = {
                let f = s.lock().unwrap();
                (Arc::clone(&f.snapshot), f.self_id)
            };
            script_point_query(&snap, self_id, x, y, mask.max(0) as u32)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "raycast",
            move |ox: f64, oy: f64, dx: f64, dy: f64, max_dist: f64| -> Dynamic {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_raycast(&snap, self_id, ox, oy, dx, dy, max_dist, u32::MAX)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "raycast_mask",
            move |ox: f64, oy: f64, dx: f64, dy: f64, max_dist: f64, mask: i64| -> Dynamic {
                let (snap, self_id) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id)
                };
                script_raycast(
                    &snap,
                    self_id,
                    ox,
                    oy,
                    dx,
                    dy,
                    max_dist,
                    mask.max(0) as u32,
                )
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("move_and_slide", move |dx: f64, dy: f64| -> Map {
            let (snap, self_id, sx, sy) = {
                let f = s.lock().unwrap();
                (Arc::clone(&f.snapshot), f.self_id, f.pos[0], f.pos[1])
            };
            let res = script_move_and_slide(&snap, self_id, sx, sy, dx as f32, dy as f32, u32::MAX);
            if let (Some(nx), Some(ny)) = (
                res.get("x").and_then(dyn_to_f32),
                res.get("y").and_then(dyn_to_f32),
            ) {
                let mut f = s.lock().unwrap();
                f.pos[0] = nx;
                f.pos[1] = ny;
                f.pos_dirty = true;
            }
            res
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "move_and_slide_mask",
            move |dx: f64, dy: f64, mask: i64| -> Map {
                let (snap, self_id, sx, sy) = {
                    let f = s.lock().unwrap();
                    (Arc::clone(&f.snapshot), f.self_id, f.pos[0], f.pos[1])
                };
                let res = script_move_and_slide(
                    &snap,
                    self_id,
                    sx,
                    sy,
                    dx as f32,
                    dy as f32,
                    mask.max(0) as u32,
                );
                if let (Some(nx), Some(ny)) = (
                    res.get("x").and_then(dyn_to_f32),
                    res.get("y").and_then(dyn_to_f32),
                ) {
                    let mut f = s.lock().unwrap();
                    f.pos[0] = nx;
                    f.pos[1] = ny;
                    f.pos_dirty = true;
                }
                res
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "move_entity_and_slide",
            move |id: i64, dx: f64, dy: f64| -> Map {
                move_entity_and_slide_impl(&s, id, dx, dy, u32::MAX)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "move_entity_and_slide_mask",
            move |id: i64, dx: f64, dy: f64, mask: i64| -> Map {
                move_entity_and_slide_impl(&s, id, dx, dy, mask.max(0) as u32)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_particle_burst",
            move |x: f64, y: f64, count: i64| -> i64 {
                spawn_particle_burst_impl(&s, x, y, count, None)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_particle_burst",
            move |x: f64, y: f64, count: i64, opts: Map| -> i64 {
                spawn_particle_burst_impl(&s, x, y, count, Some(opts))
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_sprite",
            move |name: &str, x: f64, y: f64, w: f64, h: f64, r: f64, g: f64, b: f64| -> i64 {
                let mut f = s.lock().unwrap();
                let id = f.next_spawn_id.max(1);
                f.next_spawn_id = id + 1;
                let mut ent = EntityData::new_empty(id, name);
                ent.transform.position = [x as f32, y as f32, 0.0];
                ent.sprite = Some(Sprite2D {
                    size: [w as f32, h as f32],
                    color: [r as f32, g as f32, b as f32, 1.0],
                    layer: 0,
                    ..Default::default()
                });
                f.spawn_queue.push(ent);
                id as i64
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("spawn_prefab", move |path: &str, x: f64, y: f64| -> i64 {
            let mut f = s.lock().unwrap();
            let id = f.next_spawn_id.max(1);
            f.next_spawn_id = id + 1;
            f.spawn_prefabs.push(SpawnPrefabReq {
                id,
                path: path.to_string(),
                pos: [x as f32, y as f32, 0.0],
                name_override: None,
                params: None,
            });
            id as i64
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_prefab",
            move |path: &str, x: f64, y: f64, params: Map| -> i64 {
                let mut f = s.lock().unwrap();
                let id = f.next_spawn_id.max(1);
                f.next_spawn_id = id + 1;
                f.spawn_prefabs.push(SpawnPrefabReq {
                    id,
                    path: path.to_string(),
                    pos: [x as f32, y as f32, 0.0],
                    name_override: None,
                    params: Some(dynamic_to_script_map(&params)),
                });
                id as i64
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_prefab",
            move |path: &str, x: f64, y: f64, name: &str| -> i64 {
                let mut f = s.lock().unwrap();
                let id = f.next_spawn_id.max(1);
                f.next_spawn_id = id + 1;
                let name_override = (!name.trim().is_empty()).then(|| name.to_string());
                f.spawn_prefabs.push(SpawnPrefabReq {
                    id,
                    path: path.to_string(),
                    pos: [x as f32, y as f32, 0.0],
                    name_override,
                    params: None,
                });
                id as i64
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "spawn_prefab",
            move |path: &str, x: f64, y: f64, name: &str, params: Map| -> i64 {
                let mut f = s.lock().unwrap();
                let id = f.next_spawn_id.max(1);
                f.next_spawn_id = id + 1;
                let name_override = (!name.trim().is_empty()).then(|| name.to_string());
                f.spawn_prefabs.push(SpawnPrefabReq {
                    id,
                    path: path.to_string(),
                    pos: [x as f32, y as f32, 0.0],
                    name_override,
                    params: Some(dynamic_to_script_map(&params)),
                });
                id as i64
            },
        );
    }
    reg!("rand", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        let mut f = s.lock().unwrap();
        next_rand_f64(&mut f.rng_state)
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("rand_range", move |min: f64, max: f64| -> f64 {
            let mut f = s.lock().unwrap();
            if max <= min {
                min
            } else {
                min + (max - min) * next_rand_f64(&mut f.rng_state)
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("rand_int", move |min: i64, max: i64| -> i64 {
            let mut f = s.lock().unwrap();
            if max <= min {
                return min;
            }
            let span = (max as i128 - min as i128 + 1) as u128;
            let r = (next_rand_u64(&mut f.rng_state) as u128) % span;
            (min as i128 + r as i128) as i64
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("seed_rng", move |seed: i64| {
            let mut f = s.lock().unwrap();
            let u = seed as u64;
            f.rng_state = if u == 0 { 0x9E37_79B9_7F4A_7C15 } else { u };
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_camera_pos", move |x: f64, y: f64| {
            let mut f = s.lock().unwrap();
            f.camera_pos = [x as f32, y as f32];
            f.camera_pos_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_camera_zoom", move |zoom: f64| {
            let mut f = s.lock().unwrap();
            f.camera_zoom = zoom.max(0.05) as f32;
            f.camera_zoom_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("camera_shake", move |intensity: f64, duration: f64| {
            let mut f = s.lock().unwrap();
            f.camera_shake = Some((intensity as f32, duration as f32));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_time_scale", move |scale: f64| {
            let mut f = s.lock().unwrap();
            f.time_scale = scale.max(0.0) as f32;
            f.time_scale_dirty = true;
        });
    }
    reg!("get_time_scale", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().time_scale as f64
    });
    reg!("quit_game", |s: &Arc<Mutex<SharedScriptFrame>>| {
        s.lock().unwrap().quit_requested = true;
    });
    reg!("get_camera_x", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().camera_pos[0] as f64
    });
    reg!("get_camera_y", |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 {
        s.lock().unwrap().camera_pos[1] as f64
    });
    reg!(
        "get_camera_zoom",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 { s.lock().unwrap().camera_zoom as f64 }
    );
    reg!(
        "viewport_width",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 { s.lock().unwrap().viewport_size[0] as f64 }
    );
    reg!(
        "viewport_height",
        |s: &Arc<Mutex<SharedScriptFrame>>| -> f64 { s.lock().unwrap().viewport_size[1] as f64 }
    );
    reg!("is_fullscreen", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().fullscreen
    });
    reg!("is_vsync", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().vsync
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_fullscreen", move |on: bool| {
            let mut f = s.lock().unwrap();
            f.fullscreen = on;
            f.window_queue.push(WindowCommand::SetFullscreen(on));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_window_size", move |w: i64, h: i64| {
            let mut f = s.lock().unwrap();
            f.window_queue.push(WindowCommand::SetWindowSize(
                w.max(320) as u32,
                h.max(240) as u32,
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_vsync", move |on: bool| {
            let mut f = s.lock().unwrap();
            f.vsync = on;
            f.window_queue.push(WindowCommand::SetVsync(on));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_cursor_visible", move |vis: bool| {
            let mut f = s.lock().unwrap();
            f.cursor_visible = vis;
            f.window_queue.push(WindowCommand::SetCursorVisible(vis));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_cursor_locked", move |locked: bool| {
            let mut f = s.lock().unwrap();
            f.cursor_locked = locked;
            f.window_queue.push(WindowCommand::SetCursorLocked(locked));
        });
    }
    reg!("is_cursor_visible", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().cursor_visible
    });
    reg!("is_cursor_locked", |s: &Arc<Mutex<SharedScriptFrame>>| -> bool {
        s.lock().unwrap().cursor_locked
    });
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "find_path",
            move |tilemap_name: &str,
                  sx: f64,
                  sy: f64,
                  gx: f64,
                  gy: f64,
                  allow_diagonal: bool|
                  -> Array {
                let snap = Arc::clone(&s.lock().unwrap().snapshot);
                script_find_path(&snap, tilemap_name, sx, sy, gx, gy, allow_diagonal)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "find_path_by_id",
            move |tilemap_id: i64,
                  sx: f64,
                  sy: f64,
                  gx: f64,
                  gy: f64,
                  allow_diagonal: bool|
                  -> Array {
                if tilemap_id <= 0 {
                    return Array::new();
                }
                let snap = Arc::clone(&s.lock().unwrap().snapshot);
                script_find_path_by_id(&snap, tilemap_id as u64, sx, sy, gx, gy, allow_diagonal)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("save_data", move |slot: &str, data: Map| -> bool {
            let (root, pack, game_name, override_dir) = {
                let f = s.lock().unwrap();
                (
                    f.project_root.clone(),
                    f.asset_pack.clone(),
                    f.project_name.clone(),
                    f.user_data_dir.clone(),
                )
            };
            let path = if pack.is_some() || root.is_none() {
                user_save_slot_path(override_dir.as_deref(), &game_name, slot)
            } else {
                root.as_deref().and_then(|r| save_slot_path(r, slot))
            };
            let Some(path) = path else {
                return false;
            };
            if let Some(parent) = path.parent()
                && fs::create_dir_all(parent).is_err()
            {
                return false;
            }
            let val = dynamic_to_json(Dynamic::from_map(data));
            let Ok(text) = serde_json::to_string_pretty(&val) else {
                return false;
            };
            fs::write(path, text).is_ok()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_data", move |slot: &str| -> Dynamic {
            let (root, pack, game_name, override_dir) = {
                let f = s.lock().unwrap();
                (
                    f.project_root.clone(),
                    f.asset_pack.clone(),
                    f.project_name.clone(),
                    f.user_data_dir.clone(),
                )
            };
            let path = if pack.is_some() || root.is_none() {
                user_save_slot_path(override_dir.as_deref(), &game_name, slot)
            } else {
                root.as_deref().and_then(|r| save_slot_path(r, slot))
            };
            let Some(path) = path else {
                return Dynamic::UNIT;
            };
            let Ok(text) = fs::read_to_string(&path).or_else(|e| {
                if pack.is_some() || root.is_none() {
                    legacy_user_save_slot_path(override_dir.as_deref(), &game_name, slot)
                        .ok_or(e)
                        .and_then(fs::read_to_string)
                } else {
                    Err(e)
                }
            }) else {
                return Dynamic::UNIT;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                return Dynamic::UNIT;
            };
            json_to_dynamic(&val)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("save_user_data", move |slot: &str, data: Map| -> bool {
            let (game_name, override_dir) = {
                let f = s.lock().unwrap();
                (f.project_name.clone(), f.user_data_dir.clone())
            };
            let Some(path) = user_save_slot_path(override_dir.as_deref(), &game_name, slot) else {
                return false;
            };
            if let Some(parent) = path.parent()
                && fs::create_dir_all(parent).is_err()
            {
                return false;
            }
            let val = dynamic_to_json(Dynamic::from_map(data));
            let Ok(text) = serde_json::to_string_pretty(&val) else {
                return false;
            };
            fs::write(path, text).is_ok()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_user_data", move |slot: &str| -> Dynamic {
            let (game_name, override_dir) = {
                let f = s.lock().unwrap();
                (f.project_name.clone(), f.user_data_dir.clone())
            };
            let Some(path) = user_save_slot_path(override_dir.as_deref(), &game_name, slot) else {
                return Dynamic::UNIT;
            };
            let Ok(text) = fs::read_to_string(&path).or_else(|e| {
                legacy_user_save_slot_path(override_dir.as_deref(), &game_name, slot)
                    .ok_or(e)
                    .and_then(fs::read_to_string)
            }) else {
                return Dynamic::UNIT;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                return Dynamic::UNIT;
            };
            json_to_dynamic(&val)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_json", move |rel: &str| -> Dynamic {
            let (root, pack) = {
                let f = s.lock().unwrap();
                (f.project_root.clone(), f.asset_pack.clone())
            };
            let Some(text) = read_project_asset_string(root.as_deref(), pack.as_deref(), rel)
            else {
                return Dynamic::UNIT;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                return Dynamic::UNIT;
            };
            json_to_dynamic(&val)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_ron", move |rel: &str| -> Dynamic {
            let (root, pack) = {
                let f = s.lock().unwrap();
                (f.project_root.clone(), f.asset_pack.clone())
            };
            let Some(text) = read_project_asset_string(root.as_deref(), pack.as_deref(), rel)
            else {
                return Dynamic::UNIT;
            };
            let Ok(val) = ron::from_str::<ron::Value>(&text) else {
                return Dynamic::UNIT;
            };
            ron_value_to_dynamic(&val)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_scene", move |path: &str| {
            s.lock().unwrap().pending_scene_load = Some(path.to_string());
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("load_scene_additive", move |path: &str| {
            s.lock()
                .unwrap()
                .pending_additive_scenes
                .push(path.to_string());
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("unload_scene", move |path: &str| {
            s.lock()
                .unwrap()
                .pending_scene_unloads
                .push(path.to_string());
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("transition_to_scene", move |path: &str| {
            s.lock().unwrap().pending_scene_transition =
                Some((path.to_owned(), 0.4, [0.0, 0.0, 0.0, 1.0]));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("transition_to_scene", move |path: &str, duration: f64| {
            s.lock().unwrap().pending_scene_transition = Some((
                path.to_string(),
                duration.max(0.02) as f32,
                [0.0, 0.0, 0.0, 1.0],
            ));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "transition_to_scene",
            move |path: &str, duration: f64, r: f64, g: f64, b: f64| {
                s.lock().unwrap().pending_scene_transition = Some((
                    path.to_string(),
                    duration.max(0.02) as f32,
                    [
                        (r as f32).clamp(0.0, 1.0),
                        (g as f32).clamp(0.0, 1.0),
                        (b as f32).clamp(0.0, 1.0),
                        1.0,
                    ],
                ));
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("skip_scene_transition", move || {
            s.lock().unwrap().skip_scene_transition = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("is_transitioning", move || -> bool {
            let frame = s.lock().unwrap();
            frame.is_transitioning || frame.pending_scene_transition.is_some()
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("despawn_by_id", move |id: i64| {
            if id > 0 {
                s.lock().unwrap().despawn_ids.push(id as u64);
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("despawn_by_name", move |name: &str| {
            s.lock().unwrap().despawn_names.push(name.to_string());
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("emit", move |name: &str, data: Dynamic| {
            s.lock().unwrap().emitted_events.push(PendingScriptEvent {
                target_id: None,
                name: name.to_string(),
                data: dynamic_to_script_value(data),
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "emit_to",
            move |target_id: i64, name: &str, data: Dynamic| {
                if target_id > 0 {
                    s.lock().unwrap().emitted_events.push(PendingScriptEvent {
                        target_id: Some(target_id as u64),
                        name: name.to_string(),
                        data: dynamic_to_script_value(data),
                    });
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("get_global", move |key: &str| -> Dynamic {
            let f = s.lock().unwrap();
            f.globals
                .get(key)
                .map(script_value_to_dynamic)
                .unwrap_or(Dynamic::UNIT)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "get_global_or",
            move |key: &str, fallback: Dynamic| -> Dynamic {
                let f = s.lock().unwrap();
                f.globals
                    .get(key)
                    .map(script_value_to_dynamic)
                    .unwrap_or(fallback)
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_global", move |key: &str, val: Dynamic| {
            let mut f = s.lock().unwrap();
            f.globals
                .insert(key.to_string(), dynamic_to_script_value(val));
            f.globals_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("log", move |msg: Dynamic| {
            s.lock()
                .unwrap()
                .logs
                .push((LogLevel::Info, msg.to_string()));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("log_warn", move |msg: Dynamic| {
            s.lock()
                .unwrap()
                .logs
                .push((LogLevel::Warn, msg.to_string()));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_uv_offset", move |u: f64, v: f64| {
            let mut f = s.lock().unwrap();
            f.uv_offset = [u as f32, v as f32];
            f.uv_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_uv_scale", move |u: f64, v: f64| {
            let mut f = s.lock().unwrap();
            f.uv_scale = [u as f32, v as f32];
            f.uv_dirty = true;
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("emit_particles", move |count: i64| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            if count > 0 {
                f.particle_mutations
                    .push(ParticleMutation::Emit(id, count as u32));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("emit_particles_on", move |target_id: i64, count: i64| {
            if target_id > 0 && count > 0 {
                s.lock()
                    .unwrap()
                    .particle_mutations
                    .push(ParticleMutation::Emit(target_id as u64, count as u32));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_emitting", move |on: bool| {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.particle_mutations
                .push(ParticleMutation::SetEmitting(id, on));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("set_emitting_on", move |target_id: i64, on: bool| {
            if target_id > 0 {
                s.lock()
                    .unwrap()
                    .particle_mutations
                    .push(ParticleMutation::SetEmitting(target_id as u64, on));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "start_timer",
            move |name: &str, seconds: f64, event_name: &str| {
                let mut f = s.lock().unwrap();
                let owner_id = f.self_id;
                f.active_timers.insert(name.to_string());
                f.timer_mutations.push(TimerMutation::Start {
                    owner_id,
                    name: name.to_string(),
                    duration: seconds as f32,
                    repeating: false,
                    event_name: event_name.to_string(),
                    event_data: name.to_string(),
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "start_timer_repeat",
            move |name: &str, seconds: f64, event_name: &str| {
                let mut f = s.lock().unwrap();
                let owner_id = f.self_id;
                f.active_timers.insert(name.to_string());
                f.timer_mutations.push(TimerMutation::Start {
                    owner_id,
                    name: name.to_string(),
                    duration: seconds as f32,
                    repeating: true,
                    event_name: event_name.to_string(),
                    event_data: name.to_string(),
                });
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("cancel_timer", move |name: &str| {
            let mut f = s.lock().unwrap();
            let owner_id = f.self_id;
            f.active_timers.remove(name);
            f.timer_mutations.push(TimerMutation::Cancel {
                owner_id,
                name: name.to_string(),
            });
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("has_timer", move |name: &str| -> bool {
            s.lock().unwrap().active_timers.contains(name)
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "tween",
            move |property: &str, target: f64, duration: f64, easing: &str| {
                if let Some(prop) = TweenProperty::from_name(property) {
                    let mut f = s.lock().unwrap();
                    let id = f.self_id;
                    f.tween_mutations.push(TweenMutation::Start {
                        entity_id: id,
                        property: prop,
                        to: target as f32,
                        duration: duration as f32,
                        easing: EasingKind::from_name(easing),
                    });
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "tween_entity",
            move |entity_id: i64, property: &str, target: f64, duration: f64, easing: &str| {
                if entity_id > 0
                    && let Some(prop) = TweenProperty::from_name(property)
                {
                    s.lock().unwrap().tween_mutations.push(TweenMutation::Start {
                        entity_id: entity_id as u64,
                        property: prop,
                        to: target as f32,
                        duration: duration as f32,
                        easing: EasingKind::from_name(easing),
                    });
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("cancel_tweens", move || {
            let mut f = s.lock().unwrap();
            let id = f.self_id;
            f.tween_mutations.push(TweenMutation::Cancel(id));
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("cancel_tweens_on", move |entity_id: i64| {
            if entity_id > 0 {
                s.lock()
                    .unwrap()
                    .tween_mutations
                    .push(TweenMutation::Cancel(entity_id as u64));
            }
        });
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "tween_ui",
            move |name: &str, property: &str, target: f64, duration: f64, easing: &str| {
                if let Some(prop) = TweenProperty::from_name(property) {
                    let mut f = s.lock().unwrap();
                    if let Some(ent) = f.snapshot.get_by_name(name) {
                        let id = ent.id;
                        f.tween_mutations.push(TweenMutation::Start {
                            entity_id: id,
                            property: prop,
                            to: target as f32,
                            duration: duration as f32,
                            easing: EasingKind::from_name(easing),
                        });
                    }
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn(
            "tween_ui_by_id",
            move |id: i64, property: &str, target: f64, duration: f64, easing: &str| {
                if id > 0
                    && let Some(prop) = TweenProperty::from_name(property)
                {
                    s.lock().unwrap().tween_mutations.push(TweenMutation::Start {
                        entity_id: id as u64,
                        property: prop,
                        to: target as f32,
                        duration: duration as f32,
                        easing: EasingKind::from_name(easing),
                    });
                }
            },
        );
    }
    {
        let s = Arc::clone(&shared);
        engine.register_fn("cancel_ui_tweens", move |name: &str| {
            let mut f = s.lock().unwrap();
            if let Some(ent) = f.snapshot.get_by_name(name) {
                let id = ent.id;
                f.tween_mutations.push(TweenMutation::Cancel(id));
            }
        });
    }
    engine.register_fn("ease", |kind: &str, t: f64| -> f64 {
        EasingKind::from_name(kind).eval(t as f32) as f64
    });
    engine.register_fn("clamp", |v: f64, lo: f64, hi: f64| -> f64 {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        v.clamp(a, b)
    });
    engine.register_fn("clamp", |v: i64, lo: i64, hi: i64| -> i64 {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        v.clamp(a, b)
    });
    engine.register_fn("lerp", |a: f64, b: f64, t: f64| -> f64 {
        a + (b - a) * t
    });
    engine.register_fn("move_toward", |cur: f64, target: f64, max_delta: f64| -> f64 {
        let step = max_delta.abs();
        let diff = target - cur;
        if diff.abs() <= step {
            target
        } else {
            cur + diff.signum() * step
        }
    });
    engine.register_fn("smoothstep", |edge0: f64, edge1: f64, x: f64| -> f64 {
        let span = edge1 - edge0;
        if span.abs() < 1e-9 {
            return if x >= edge1 { 1.0 } else { 0.0 };
        }
        let t = ((x - edge0) / span).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    });
    engine.register_fn("atan2", |y: f64, x: f64| -> f64 { y.atan2(x) });
    engine.register_fn("sign", |v: f64| -> f64 {
        if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            0.0
        }
    });
    engine.register_fn("sign", |v: i64| -> i64 { v.signum() });
    engine.register_fn("angle_lerp_deg", |cur: f64, target: f64, t: f64| -> f64 {
        let diff = (target - cur + 540.0).rem_euclid(360.0) - 180.0;
        cur + diff * t.clamp(0.0, 1.0)
    });
}

fn dyn_to_f32(d: &Dynamic) -> Option<f32> {
    if let Ok(v) = d.as_float() {
        Some(v as f32)
    } else if let Ok(v) = d.as_int() {
        Some(v as f32)
    } else {
        None
    }
}

fn dyn_to_color4(d: &Dynamic) -> Option<[f32; 4]> {
    let arr = d.clone().try_cast::<Array>()?;
    if arr.len() < 3 {
        return None;
    }
    let r = dyn_to_f32(&arr[0])?;
    let g = dyn_to_f32(&arr[1])?;
    let b = dyn_to_f32(&arr[2])?;
    let a = arr.get(3).and_then(dyn_to_f32).unwrap_or(1.0);
    Some([r, g, b, a])
}

fn move_entity_and_slide_impl(
    s: &Arc<Mutex<SharedScriptFrame>>,
    id: i64,
    dx: f64,
    dy: f64,
    mask: u32,
) -> Map {
    if id <= 0 {
        let mut out = Map::new();
        out.insert("x".into(), Dynamic::from(0.0f64));
        out.insert("y".into(), Dynamic::from(0.0f64));
        out.insert("dx".into(), Dynamic::from(0.0f64));
        out.insert("dy".into(), Dynamic::from(0.0f64));
        out.insert("collided".into(), Dynamic::from(false));
        out.insert("hit_x".into(), Dynamic::from(false));
        out.insert("hit_y".into(), Dynamic::from(false));
        out.insert("nx".into(), Dynamic::from(0.0f64));
        out.insert("ny".into(), Dynamic::from(0.0f64));
        out.insert("hit_id".into(), Dynamic::from(-1i64));
        out.insert("hit_name".into(), Dynamic::from(""));
        return out;
    }
    let tid = id as u64;
    let (snap, sx, sy) = {
        let f = s.lock().unwrap();
        let (x, y) = if tid == f.self_id {
            (f.pos[0], f.pos[1])
        } else if let Some(ent) = f.snapshot.get_by_id(tid) {
            (ent.pos[0], ent.pos[1])
        } else {
            (0.0, 0.0)
        };
        (Arc::clone(&f.snapshot), x, y)
    };
    let res = script_move_and_slide(&snap, tid, sx, sy, dx as f32, dy as f32, mask);
    if let (Some(nx), Some(ny)) = (
        res.get("x").and_then(dyn_to_f32),
        res.get("y").and_then(dyn_to_f32),
    ) {
        let mut f = s.lock().unwrap();
        if tid == f.self_id {
            f.pos[0] = nx;
            f.pos[1] = ny;
            f.pos_dirty = true;
        } else {
            f.entity_mutations.push(EntityMutation::SetPos(tid, [nx, ny]));
        }
    }
    res
}

fn spawn_particle_burst_impl(
    s: &Arc<Mutex<SharedScriptFrame>>,
    x: f64,
    y: f64,
    count: i64,
    opts: Option<Map>,
) -> i64 {
    let mut f = s.lock().unwrap();
    let id = f.next_spawn_id.max(1);
    f.next_spawn_id = id + 1;
    let n = count.clamp(1, 512) as u32;
    let mut em = ParticleEmitter2D {
        emitting: false,
        one_shot: true,
        auto_despawn: true,
        rate: 0.0,
        max_particles: n,
        burst_queue: n,
        ..Default::default()
    };
    if let Some(map) = opts {
        if let Some(v) = map.get("color").and_then(dyn_to_color4) {
            em.color_start = v;
        }
        if let Some(v) = map.get("color_end").and_then(dyn_to_color4) {
            em.color_end = v;
        }
        if let Some(v) = map.get("speed_min").and_then(dyn_to_f32) {
            em.speed[0] = v;
            em.speed[1] = em.speed[1].max(v);
        }
        if let Some(v) = map.get("speed_max").and_then(dyn_to_f32) {
            em.speed[1] = v.max(em.speed[0]);
        }
        if let Some(v) = map.get("life_min").and_then(dyn_to_f32) {
            em.lifetime[0] = v.max(0.02);
            em.lifetime[1] = em.lifetime[1].max(em.lifetime[0]);
        }
        if let Some(v) = map.get("life_max").and_then(dyn_to_f32) {
            em.lifetime[1] = v.max(em.lifetime[0]);
        }
        if let Some(v) = map.get("size_start").and_then(dyn_to_f32) {
            em.size_start = v.max(0.1);
        }
        if let Some(v) = map.get("size_end").and_then(dyn_to_f32) {
            em.size_end = v.max(0.0);
        }
        if let Some(v) = map.get("gravity_x").and_then(dyn_to_f32) {
            em.gravity[0] = v;
        }
        if let Some(v) = map.get("gravity_y").and_then(dyn_to_f32) {
            em.gravity[1] = v;
        }
        if let Some(v) = map.get("direction").and_then(dyn_to_f32) {
            em.direction_deg = v;
        }
        if let Some(v) = map.get("spread").and_then(dyn_to_f32) {
            em.spread_deg = v;
        }
        if let Some(v) = map.get("layer").and_then(|d| d.as_int().ok()) {
            em.layer = v as i32;
        }
        if let Some(v) = map.get("texture").and_then(|d| d.clone().into_string().ok()) {
            em.texture = (!v.trim().is_empty()).then_some(v);
        }
        if let Some(v) = map.get("pixel_art").and_then(|d| d.as_bool().ok()) {
            em.pixel_art = v;
        }
        if let Some(v) = map.get("additive").and_then(|d| d.as_bool().ok()) {
            em.blend_mode = if v {
                BlendMode2D::Additive
            } else {
                BlendMode2D::Alpha
            };
        }
    }
    let mut ent = EntityData::new_empty(id, format!("ParticleBurst_{id}"));
    ent.transform.position = [x as f32, y as f32, 0.0];
    ent.particles = Some(em);
    f.spawn_queue.push(ent);
    id as i64
}

fn read_project_asset_string(
    project_root: Option<&Path>,
    pack: Option<&AssetPack>,
    rel: &str,
) -> Option<String> {
    let norm = normalize_rel_path(rel);
    if norm.is_empty()
        || norm
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    if let Some(p) = pack
        && let Some(txt) = p.read_string(&norm)
    {
        return Some(txt);
    }
    let root = project_root?;
    fs::read_to_string(root.join(norm)).ok()
}

fn next_rand_u64(state: &mut u64) -> u64 {
    let mut x = if *state == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        *state
    };
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn next_rand_f64(state: &mut u64) -> f64 {
    let bits = next_rand_u64(state) >> 11;
    (bits as f64) / ((1u64 << 53) as f64)
}

fn save_slot_path(root: &Path, slot: &str) -> Option<PathBuf> {
    let trimmed = slot.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(root.join("saves").join(format!("{trimmed}.json")))
}

fn touch_to_map(t: &flopr_core::TouchPoint) -> Map {
    let mut m = Map::new();
    m.insert("id".into(), Dynamic::from(t.id as i64));
    m.insert("x".into(), Dynamic::from(t.pos[0] as f64));
    m.insert("y".into(), Dynamic::from(t.pos[1] as f64));
    m.insert("world_x".into(), Dynamic::from(t.world[0] as f64));
    m.insert("world_y".into(), Dynamic::from(t.world[1] as f64));
    m.insert("start_x".into(), Dynamic::from(t.start_pos[0] as f64));
    m.insert("start_y".into(), Dynamic::from(t.start_pos[1] as f64));
    m.insert("dx".into(), Dynamic::from(t.delta[0] as f64));
    m.insert("dy".into(), Dynamic::from(t.delta[1] as f64));
    m
}

fn user_save_slot_path_for(
    override_dir: Option<&std::path::Path>,
    game_name: &str,
    slot: &str,
    app_folder: &str,
) -> Option<PathBuf> {
    let trimmed = slot.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    let clean_game: String = game_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let game_dir = if clean_game.trim_matches('_').is_empty() {
        "default"
    } else {
        clean_game.trim_matches('_')
    };
    if let Some(dir) = override_dir {
        return Some(
            dir.join("saves")
                .join(game_dir)
                .join(format!("{trimmed}.json")),
        );
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }?;
    Some(
        base.join(app_folder)
            .join("saves")
            .join(game_dir)
            .join(format!("{trimmed}.json")),
    )
}

fn user_save_slot_path(
    override_dir: Option<&std::path::Path>,
    game_name: &str,
    slot: &str,
) -> Option<PathBuf> {
    user_save_slot_path_for(override_dir, game_name, slot, "Flopr")
}

fn legacy_user_save_slot_path(
    override_dir: Option<&std::path::Path>,
    game_name: &str,
    slot: &str,
) -> Option<PathBuf> {
    if override_dir.is_some() {
        return None;
    }
    user_save_slot_path_for(None, game_name, slot, "FloprEngine")
}

pub fn rhai_api_reference() -> Value {
    let mut base = json!({
        "callbacks": [
            "fn on_start()",
            "fn on_update(dt)",
            "fn on_destroy()",
            "fn on_collision(other) -> other: #{ id, name, tag, nx, ny, depth }",
            "fn on_collision_enter(other) -> other: #{ id, name, tag, nx, ny, depth }",
            "fn on_collision_exit(other) -> other: #{ id, name, tag }",
            "fn on_trigger(other) -> other: #{ id, name, tag }",
            "fn on_trigger_enter(other) -> other: #{ id, name, tag }",
            "fn on_trigger_exit(other) -> other: #{ id, name, tag }",
            "fn on_event(name, data)"
        ],
        "modules": [
            "import \"lib/helpers\" as h; (resolves scripts/*.rhai and AssetPack)"
        ],
        "self_functions": [
            "self_id() -> int",
            "self_name() -> string",
            "self_tag() -> string",
            "get_x() / get_y() / get_z() -> float",
            "get_world_x() / get_world_y() -> float",
            "set_position(x, y, z) / set_position_2d(x, y)",
            "get_vx() / get_vy() / get_vz() -> float",
            "set_velocity(vx, vy, vz) / set_vx(vx) / set_vy(vy)",
            "set_rotation(rx, ry, rz) / get_rot_y() / get_rot_z()",
            "set_scale(sx, sy, sz) / set_color(r, g, b, a)",
            "set_flip_x(bool) / set_flip_y(bool)",
            "set_frame(index) / play_anim(start, end, fps, looping) / play_anim(clip_name) / stop_anim() / get_anim() -> string",
            "play_anim_player(clip) / crossfade_anim_player(clip, duration) / stop_anim_player() / set_anim_player_speed(speed)",
            "set_uv_offset(u, v) / set_uv_scale(u, v) / set_shader_params(x, y, z, w)",
            "set_light(r, g, b, intensity, radius) / set_light_enabled(bool) / set_light_cone(dir_deg, angle_deg, softness)",
            "emit_particles(count) / emit_particles_on(id, count) / set_emitting(bool) / set_emitting_on(id, bool)",
            "is_grounded() -> bool",
            "get_param(name) / get_param_or(name, fallback)",
            "get_state(key) / get_state_or(key, fallback) / set_state(key, val) / has_state(key) -> bool / clear_state()",
            "despawn_self()"
        ],
        "timers_and_tweens": [
            "start_timer(name, seconds, event_name) / start_timer_repeat(name, seconds, event_name)",
            "cancel_timer(name) / has_timer(name) -> bool",
            "tween(prop, target, duration, easing) / tween_entity(id, prop, target, duration, easing)",
            "tween_ui(name, prop, target, duration, easing) / tween_ui_by_id(id, prop, target, duration, easing)",
            "cancel_tweens() / cancel_tweens_on(id) / cancel_ui_tweens(name) / ease(kind, t) -> float"
        ],
        "math_functions": [
            "clamp(v, lo, hi) -> float|int",
            "lerp(a, b, t) -> float / angle_lerp_deg(cur, target, t) -> float",
            "move_toward(cur, target, max_delta) -> float / smoothstep(edge0, edge1, x) -> float",
            "atan2(y, x) -> float / sign(v) -> float|int"
        ],
        "hierarchy_functions": [
            "set_parent(child_id, parent_id)",
            "clear_parent(child_id)"
        ],
        "tilemap_functions": [
            "set_tile(name, col, row, tile_id) / set_tile_by_id(id, col, row, tile_id)",
            "clear_tile(name, col, row) / clear_tile_by_id(id, col, row)",
            "get_tile(name, col, row) -> int / get_tile_by_id(id, col, row) -> int",
            "find_path(tilemap_name, sx, sy, gx, gy, allow_diagonal) -> [#{ x, y }] / find_path_by_id(id, sx, sy, gx, gy, allow_diagonal)"
        ],
        "ui_functions": [
            "set_ui_text(name, text) / set_ui_text_by_id(id, text)",
            "set_ui_progress(name, value, max) / set_ui_progress_by_id(id, value, max)",
            "set_ui_progress_trail(name, value, max, trail_01) / set_ui_progress_trail_by_id(id, value, max, trail_01)",
            "ui_punch_scale(name, scale, duration) / ui_punch_scale_by_id(id, scale, duration) (peak multiplier, e.g. 1.25)",
            "ui_shake(name, amp_px, duration) / ui_shake_by_id(id, amp_px, duration)",
            "ui_flash(name, r, g, b, a, duration) / ui_flash(name, [r,g,b,a], duration) / ui_flash_by_id(id, r, g, b, a, duration)",
            "set_ui_visible(name, visible) / set_ui_visible_by_id(id, visible)",
            "set_ui_group_visible(name, visible) / set_ui_group_visible_by_id(id, visible)",
            "set_ui_visible_chars(name, count) / set_ui_visible_chars_by_id(id, count) -> negative count resets to show all",
            "set_ui_alpha(name, alpha) / set_ui_alpha_by_id(id, alpha)",
            "set_ui_color(name, r, g, b, a) / set_ui_color_by_id(id, r, g, b, a)",
            "set_ui_offset(name, x, y) / set_ui_offset_by_id(id, x, y)",
            "set_ui_size(name, w, h) / set_ui_size_by_id(id, w, h)",
            "get_ui_value(name) / get_ui_value_by_id(id) / set_ui_value(name, value) / set_ui_value_by_id(id, value)",
            "get_focused_ui() -> string / set_focused_ui(name) / set_focused_ui_by_id(id)",
            "is_ui_button_clicked(name) -> bool / is_ui_hovered(name) -> bool / is_ui_hovered_by_id(id) -> bool"
        ],
        "audio_functions": [
            "play_sfx(path) / play_sfx(path, volume) / play_sfx(path, volume, pitch)",
            "play_sfx_at(path, x, y, volume, max_dist) / set_audio_listener(x, y)",
            "play_music(path, volume, looping) / crossfade_music(path, volume, looping, duration) / pause_music() / resume_music()",
            "play_ambient(channel, path, volume, looping) / stop_ambient(channel)",
            "stop_music() / set_master_volume(volume) / set_sfx_volume(volume) / set_music_volume(volume)"
        ],
        "input_functions": [
            "is_key_down(key) / is_key_just_pressed(key) / is_key_just_released(key)",
            "is_action_down(action) / is_action_just_pressed(action) / is_action_just_released(action)",
            "get_action_bindings(action) -> array / set_action_bindings(action, keys_array)",
            "is_mouse_down(button) / is_mouse_just_pressed(button) / is_mouse_just_released(button)",
            "mouse_x() / mouse_y() / mouse_delta_x() / mouse_delta_y() / mouse_world_x() / mouse_world_y() / mouse_wheel()",
            "is_window_focused() / is_focus_just_lost() / is_focus_just_gained()",
            "touch_count() / touches() / touches_just_started() / touches_just_ended() / get_touch(id) / is_touch_down(id)",
            "is_mobile() -> bool / platform() -> string",
            "gamepad_axis(name) / is_gamepad_down(pad_id, button) / is_gamepad_just_pressed(pad_id, button) / gamepad_axis_id(pad_id, axis)"
        ],
        "camera_and_time_functions": [
            "get_camera_x() / get_camera_y() / get_camera_zoom() / viewport_width() / viewport_height()",
            "set_camera_pos(x, y) / set_camera_zoom(zoom) / camera_shake(intensity, duration)",
            "set_fullscreen(bool) / is_fullscreen() / set_window_size(w, h) / set_vsync(bool) / is_vsync()",
            "set_cursor_visible(bool) / is_cursor_visible() / set_cursor_locked(bool) / is_cursor_locked()",
            "set_time_scale(scale) / get_time_scale() / quit_game()"
        ],
        "rng_and_data_functions": [
            "rand() / rand_range(min, max) / rand_int(min, max) / seed_rng(seed)",
            "save_data(slot, map) -> bool / load_data(slot) -> map | () / save_user_data(slot, map) / load_user_data(slot)",
            "load_json(rel_path) -> Dynamic / load_ron(rel_path) -> Dynamic"
        ],
        "world_functions": [
            "dt() / time()",
            "find_id(name) -> int (-1 if not found)",
            "find_position(name) -> #{ x, y, z } | ()",
            "find_by_name(name) -> #{ id, name, tag, active, x, y, z, vx, vy } | ()",
            "find_by_tag(tag) -> [#{ id, name, tag, active, x, y, z, vx, vy }] / get_entity(id) -> map | ()",
            "set_entity_pos(id, x, y) / set_entity_vel(id, vx, vy) / set_entity_active(id, active)",
            "move_and_slide(dx, dy) / move_and_slide_mask(dx, dy, mask) -> #{ x, y, dx, dy, collided, hit_x, hit_y, nx, ny, hit_id, hit_name }",
            "move_entity_and_slide(id, dx, dy) / move_entity_and_slide_mask(id, dx, dy, mask)",
            "set_entity_color(id, r, g, b, a) / set_entity_scale(id, sx, sy) / set_entity_rot_z(id, deg)",
            "set_entity_frame(id, frame) / set_entity_flip_x(id, flip) / set_entity_flip_y(id, flip)",
            "set_entity_texture(id, path) / set_entity_layer(id, layer) / set_entity_uv(id, u, v, su, sv)",
            "play_anim_on(id, clip) / play_anim_on(id, start, end, fps, looping) / stop_anim_on(id)",
            "play_anim_player_on(id, clip) / crossfade_anim_player_on(id, clip, dur) / stop_anim_player_on(id) / set_anim_player_speed_on(id, speed)",
            "set_entity_param(id, key, val) / get_entity_param(id, key)",
            "get_entity_state(id, key) / set_entity_state(id, key, val) / get_entity_state_slot(id, slot, key) / set_entity_state_slot(id, slot, key, val)",
            "set_entity_shader_params(id, x, y, z, w) / set_entity_light(id, r, g, b, intensity, radius) / set_entity_light_enabled(id, bool) / set_entity_light_cone(id, dir_deg, angle_deg, softness)",
            "set_collider_layer(id, layer, mask) / set_collider_trigger(id, is_trigger)",
            "set_persistent(bool) / set_entity_persistent(id, bool)",
            "raycast(x, y, dx, dy, max_dist) / raycast_mask(x, y, dx, dy, max_dist, mask)",
            "overlap_circle(x, y, r) / overlap_circle_mask(x, y, r, mask) / overlap_box(x, y, hw, hh) / overlap_box_mask(x, y, hw, hh, mask) / point_query(x, y) / point_query_mask(x, y, mask)",
            "spawn_sprite(name, x, y, w, h, r, g, b) -> id / spawn_prefab(path, x, y[, name][, params]) -> id",
            "spawn_particle_burst(x, y, count[, opts_map]) -> id",
            "load_scene(path) / load_scene_additive(path) / unload_scene(path)",
            "transition_to_scene(path) fades over 0.4s including restarts / transition_to_scene(path, duration[, r, g, b]) / skip_scene_transition() / is_transitioning() -> bool",
            "despawn_by_id(id) / despawn_by_name(name)",
            "emit(name, data) / emit_to(target_id, name, data) / get_global(key) / get_global_or(key, fallback) / set_global(key, val)",
            "log(msg) / log_warn(msg)"
        ]
    });
    if let (Some(base_obj), Value::Object(ext_obj)) =
        (base.as_object_mut(), crate::api3d::rhai_api_3d_reference())
    {
        for (k, v) in ext_obj {
            base_obj.insert(k, v);
        }
    }
    if let (Some(base_obj), Value::Object(ext_obj)) = (
        base.as_object_mut(),
        crate::api_cinematics::rhai_api_cinematics_reference(),
    ) {
        for (k, v) in ext_obj {
            base_obj.insert(k, v);
        }
    }
    if let (Some(base_obj), Value::Object(ext_obj)) = (
        base.as_object_mut(),
        crate::api_gameplay::rhai_api_gameplay_reference(),
    ) {
        for (k, v) in ext_obj {
            base_obj.insert(k, v);
        }
    }
    base
}
