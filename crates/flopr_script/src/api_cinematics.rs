use crate::state::{CinematicMutation, SharedScriptFrame};
use flopr_core::{Camera, CameraMode, CutsceneAction, EngineWorld, EntityMeta, Transform};
use glam::{Vec3, Vec4};
use rhai::{Dynamic, Engine, Map};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn vec3_to_map(v: [f32; 3]) -> Map {
    let mut m = Map::new();
    m.insert("x".into(), Dynamic::from(v[0] as f64));
    m.insert("y".into(), Dynamic::from(v[1] as f64));
    m.insert("z".into(), Dynamic::from(v[2] as f64));
    m
}

pub(crate) fn register_api_cinematics(engine: &mut Engine, shared: Arc<Mutex<SharedScriptFrame>>) {
    let s = Arc::clone(&shared);
    engine.register_fn("fade_in", move |duration: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::FadeScreen {
            target_alpha: 0.0,
            duration: duration.max(0.0) as f32,
            color: [0.0, 0.0, 0.0, 1.0],
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("fade_out", move |duration: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::FadeScreen {
            target_alpha: 1.0,
            duration: duration.max(0.0) as f32,
            color: [0.0, 0.0, 0.0, 1.0],
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("fade_out", move |duration: f64, r: f64, g: f64, b: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::FadeScreen {
            target_alpha: 1.0,
            duration: duration.max(0.0) as f32,
            color: [r as f32, g as f32, b as f32, 1.0],
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "fade_screen",
        move |alpha: f64, duration: f64, r: f64, g: f64, b: f64| {
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::FadeScreen {
                target_alpha: alpha.clamp(0.0, 1.0) as f32,
                duration: duration.max(0.0) as f32,
                color: [r as f32, g as f32, b as f32, 1.0],
            });
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn(
        "wipe_screen",
        move |target: f64, duration: f64, direction: i64, r: f64, g: f64, b: f64| {
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::WipeScreen {
                target: target.clamp(0.0, 1.0) as f32,
                duration: duration.max(0.0) as f32,
                direction: direction.clamp(0, 3) as u8,
                color: [r as f32, g as f32, b as f32, 1.0],
            });
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("set_letterbox", move |height: f64, duration: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::Letterbox {
            height: height.clamp(0.0, 0.45) as f32,
            duration: duration.max(0.0) as f32,
            color: [0.0, 0.0, 0.0, 1.0],
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "set_letterbox",
        move |height: f64, duration: f64, r: f64, g: f64, b: f64| {
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::Letterbox {
                height: height.clamp(0.0, 0.45) as f32,
                duration: duration.max(0.0) as f32,
                color: [r as f32, g as f32, b as f32, 1.0],
            });
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_clear", move || {
        s.lock()
            .unwrap()
            .cinematic_mutations
            .push(CinematicMutation::CutsceneClear);
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "cutscene_fade",
        move |alpha: f64, duration: f64, r: f64, g: f64, b: f64| {
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
                CutsceneAction::Fade {
                    target_alpha: alpha.clamp(0.0, 1.0) as f32,
                    duration: duration.max(0.0) as f32,
                    color: [r as f32, g as f32, b as f32, 1.0],
                },
            ));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_letterbox", move |height: f64, duration: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
            CutsceneAction::Letterbox {
                height: height.clamp(0.0, 0.45) as f32,
                duration: duration.max(0.0) as f32,
            },
        ));
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "cutscene_camera_3d",
        move |px: f64, py: f64, pz: f64, tx: f64, ty: f64, tz: f64, fov_deg: f64, duration: f64| {
            let fov = if fov_deg > 1.0 {
                Some(fov_deg.clamp(15.0, 140.0) as f32)
            } else {
                None
            };
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
                CutsceneAction::Camera3D {
                    pos: [px as f32, py as f32, pz as f32],
                    target: [tx as f32, ty as f32, tz as f32],
                    fov_deg: fov,
                    duration: duration.max(0.0) as f32,
                },
            ));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn(
        "cutscene_camera_2d",
        move |x: f64, y: f64, zoom: f64, duration: f64| {
            let z = if zoom > 0.01 { Some(zoom as f32) } else { None };
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
                CutsceneAction::Camera2D {
                    pos: [x as f32, y as f32],
                    zoom: z,
                    duration: duration.max(0.0) as f32,
                },
            ));
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_wait", move |duration: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
            CutsceneAction::Wait {
                duration: duration.max(0.0) as f32,
            },
        ));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_event", move |name: &str, data: &str| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePush(
            CutsceneAction::Event {
                name: name.to_string(),
                data: data.to_string(),
            },
        ));
    });

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_play", move || {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePlay {
            skippable: true,
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_play", move |skippable: bool| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::CutscenePlay {
            skippable,
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("cutscene_skip", move || {
        s.lock()
            .unwrap()
            .cinematic_mutations
            .push(CinematicMutation::CutsceneSkip);
    });

    let s = Arc::clone(&shared);
    engine.register_fn("is_cutscene_active", move || -> bool {
        s.lock().unwrap().is_cutscene_active
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_camera_3d_pos", move || -> Map {
        vec3_to_map(s.lock().unwrap().snapshot.cam3d_eye)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_camera_3d_target", move || -> Map {
        vec3_to_map(s.lock().unwrap().snapshot.cam3d_target)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("get_camera_3d_fov", move || -> f64 {
        s.lock().unwrap().snapshot.cam3d_fov_deg as f64
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_camera_3d_pos", move |x: f64, y: f64, z: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::SetCamera3DPos {
            pos: [x as f32, y as f32, z as f32],
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_camera_3d_target", move |x: f64, y: f64, z: f64| {
        s.lock()
            .unwrap()
            .cinematic_mutations
            .push(CinematicMutation::SetCamera3DTarget {
                target: [x as f32, y as f32, z as f32],
            });
    });

    let s = Arc::clone(&shared);
    engine.register_fn("set_camera_3d_fov", move |fov_deg: f64| {
        s.lock().unwrap().cinematic_mutations.push(CinematicMutation::SetCamera3DFov {
            fov_deg: fov_deg.clamp(15.0, 140.0) as f32,
        });
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "set_camera_3d_pose",
        move |px: f64, py: f64, pz: f64, tx: f64, ty: f64, tz: f64, fov_deg: f64| {
            let fov = if fov_deg > 1.0 {
                Some(fov_deg.clamp(15.0, 140.0) as f32)
            } else {
                None
            };
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::SetCamera3DPose {
                pos: [px as f32, py as f32, pz as f32],
                target: [tx as f32, ty as f32, tz as f32],
                fov_deg: fov,
            });
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("world_to_screen_3d", move |x: f64, y: f64, z: f64| -> Map {
        let frame = s.lock().unwrap();
        let w = frame.viewport_size[0].max(1) as f32;
        let h = frame.viewport_size[1].max(1) as f32;
        let aspect = (w / h).max(0.01);
        let snap = &frame.snapshot;
        let view = glam::camera::rh::view::look_at_mat4(
            Vec3::from_array(snap.cam3d_eye),
            Vec3::from_array(snap.cam3d_target),
            Vec3::from_array(snap.cam3d_up),
        );
        let proj = glam::camera::rh::proj::directx::perspective(
            snap.cam3d_fov_deg.clamp(15.0, 140.0).to_radians(),
            aspect,
            snap.cam3d_near.max(0.02),
            snap.cam3d_far.max(snap.cam3d_near.max(0.02) + 1.0),
        );
        let clip = proj * view * Vec4::new(x as f32, y as f32, z as f32, 1.0);
        let mut out = Map::new();
        if clip.w <= 1e-4 {
            out.insert("x".into(), Dynamic::from(-10000.0_f64));
            out.insert("y".into(), Dynamic::from(-10000.0_f64));
            out.insert("visible".into(), Dynamic::from(false));
            return out;
        }
        let ndc = Vec3::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w);
        let visible = ndc.z >= 0.0 && ndc.z <= 1.0 && ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0;
        let sx = ((ndc.x * 0.5 + 0.5) * w) as f64;
        let sy = ((0.5 - ndc.y * 0.5) * h) as f64;
        out.insert("x".into(), Dynamic::from(sx));
        out.insert("y".into(), Dynamic::from(sy));
        out.insert("visible".into(), Dynamic::from(visible));
        out
    });
}

fn find_active_cam3d_id(world: &EngineWorld) -> Option<u64> {
    world
        .ecs
        .query::<(&EntityMeta, &Camera)>()
        .iter()
        .find_map(|(m, c)| {
            (c.active
                && world.is_entity_active_in_hierarchy(m.id)
                && matches!(c.mode, CameraMode::Perspective3D { .. }))
            .then_some(m.id)
        })
}

pub(crate) fn apply_cinematic_mutation(world: &mut EngineWorld, cmd: CinematicMutation) {
    match cmd {
        CinematicMutation::SetCamera3DPos { pos } => {
            if let Some(cid) = find_active_cam3d_id(world)
                && let Some(&ent) = world.id_to_entity.get(&cid)
                && let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent)
            {
                tr.position = pos;
            }
        }
        CinematicMutation::SetCamera3DTarget { target } => {
            if let Some(cid) = find_active_cam3d_id(world)
                && let Some(&ent) = world.id_to_entity.get(&cid)
                && let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
                && let CameraMode::Perspective3D {
                    target: ref mut cam_t,
                    ..
                } = cam.mode
            {
                *cam_t = target;
                cam.use_transform_rotation = false;
            }
        }
        CinematicMutation::SetCamera3DFov { fov_deg } => {
            if let Some(cid) = find_active_cam3d_id(world)
                && let Some(&ent) = world.id_to_entity.get(&cid)
                && let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
                && let CameraMode::Perspective3D {
                    fov_deg: ref mut cam_f,
                    ..
                } = cam.mode
            {
                *cam_f = fov_deg.clamp(15.0, 140.0);
            }
        }
        CinematicMutation::SetCamera3DPose {
            pos,
            target,
            fov_deg,
        } => {
            if let Some(cid) = find_active_cam3d_id(world)
                && let Some(&ent) = world.id_to_entity.get(&cid)
            {
                if let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent) {
                    tr.position = pos;
                }
                if let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
                    && let CameraMode::Perspective3D {
                        target: ref mut cam_t,
                        fov_deg: ref mut cam_f,
                    } = cam.mode
                {
                    *cam_t = target;
                    if let Some(f) = fov_deg {
                        *cam_f = f.clamp(15.0, 140.0);
                    }
                }
                if let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent) {
                    cam.use_transform_rotation = false;
                }
            }
        }
        CinematicMutation::FadeScreen {
            target_alpha,
            duration,
            color,
        } => {
            world.screen_overlay.fade_to(target_alpha, duration, color);
        }
        CinematicMutation::WipeScreen {
            target,
            duration,
            direction,
            color,
        } => {
            world
                .screen_overlay
                .wipe_to(target, duration, direction, color);
        }
        CinematicMutation::Letterbox {
            height,
            duration,
            color,
        } => {
            world.screen_overlay.letterbox_to(height, duration, color);
        }
        CinematicMutation::CutsceneClear => {
            world.cutscene.clear();
        }
        CinematicMutation::CutscenePush(action) => {
            world.cutscene.push(action);
        }
        CinematicMutation::CutscenePlay { skippable } => {
            world.cutscene.play(skippable);
        }
        CinematicMutation::CutsceneSkip => {
            world.cutscene.request_skip();
        }
    }
}

pub(crate) fn rhai_api_cinematics_reference() -> Value {
    json!({
        "cinematics_and_camera3d": [
            "fade_in(duration) / fade_out(duration[, r, g, b]) / fade_screen(alpha, duration, r, g, b)",
            "wipe_screen(target, duration, direction_0_to_3, r, g, b) / set_letterbox(height_0_to_0_45, duration[, r, g, b])",
            "cutscene_clear() / cutscene_fade(alpha, dur, r, g, b) / cutscene_letterbox(height, dur)",
            "cutscene_camera_3d(px, py, pz, tx, ty, tz, fov_deg, dur) / cutscene_camera_2d(x, y, zoom, dur)",
            "cutscene_wait(dur) / cutscene_event(name, data) / cutscene_play([skippable]) / cutscene_skip() / is_cutscene_active() -> bool",
            "get_camera_3d_pos() / get_camera_3d_target() -> #{ x, y, z } / get_camera_3d_fov() -> float",
            "set_camera_3d_pos(x, y, z) / set_camera_3d_target(x, y, z) / set_camera_3d_fov(fov_deg) / set_camera_3d_pose(px, py, pz, tx, ty, tz, fov_deg)",
            "world_to_screen_3d(x, y, z) -> #{ x, y, visible }",
            "3D & UI tweens via tween/tween_entity/tween_ui: pos_z, rot_x, rot_y, scale_z, camera_fov, camera_target_x/y/z, light_intensity, ui_scale"
        ]
    })
}

#[cfg(test)]
mod tests {
    use crate::ScriptHost;
    use flopr_core::{Camera, CameraMode, EngineWorld, EntityData, Script, UiElement, ViewMode};
    use std::fs;

    #[test]
    fn rhai_cinematics_camera3d_projection_and_tweens_work() {
        let dir = std::env::temp_dir().join("flopr_script_cinematics_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        let src = r#"
fn on_start() {
    fade_out(0.5, 0.05, 0.05, 0.1);
    set_letterbox(0.12, 0.25);
    cutscene_clear();
    cutscene_camera_3d(0.0, 3.0, 8.0, 1.0, 0.5, 0.0, 48.0, 0.2);
    cutscene_event("beat_ready", "hero");
    cutscene_play(true);
    tween("rot_y", 90.0, 0.2, "linear");
    tween_ui("Banner", "ui_scale", 1.25, 0.2, "linear");
}
fn on_update(dt) {
    let scr = world_to_screen_3d(1.0, 0.5, 0.0);
    set_global("proj_vis", scr.visible);
    set_global("cut_active", is_cutscene_active());
    let cp = get_camera_3d_pos();
    set_global("cam_z", cp.z);
}
fn on_event(name, data) {
    if name == "beat_ready" {
        set_global("beat_evt", data);
    }
}
"#;
        fs::write(dir.join("scripts/cine.rhai"), src).unwrap();

        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        world.viewport_size = [1280, 720];
        world.project_root = Some(dir.clone());

        let mut cam = EntityData::new_empty(0, "Cam");
        cam.transform.position = [0.0, 2.0, 12.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut ui = EntityData::new_empty(0, "Banner");
        ui.ui = Some(UiElement::default());
        let banner_id = world.spawn_from_data(ui);

        let mut actor = EntityData::new_empty(0, "Director");
        actor.script = Some(Script {
            path: String::from("scripts/cine.rhai"),
            params: Default::default(),
        });
        let actor_id = world.spawn_from_data(actor);

        let mut host = ScriptHost::new();
        for _ in 0..10 {
            world.step_physics(0.05);
            host.step_world(&mut world, 0.05);
        }

        assert!((world.screen_overlay.fade_alpha - 1.0).abs() < 1e-2);
        assert!((world.screen_overlay.letterbox_height - 0.12).abs() < 1e-2);
        assert!((world.get_entity_data(actor_id).unwrap().transform.rotation_deg[1] - 90.0).abs() < 1e-2);
        assert!((world.get_entity_data(banner_id).unwrap().ui.unwrap().ui_scale - 1.25).abs() < 1e-2);
        assert_eq!(
            world.globals.get("beat_evt"),
            Some(&flopr_core::ScriptValue::String(String::from("hero")))
        );
        assert_eq!(
            world.globals.get("proj_vis"),
            Some(&flopr_core::ScriptValue::Bool(true))
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
