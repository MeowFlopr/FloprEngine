use crate::state::{CinematicMutation, SharedScriptFrame};
use flopr_core::{Camera, CameraMode, CutsceneAction, EngineWorld, EntityMeta};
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

fn view_projection(frame: &SharedScriptFrame) -> Option<glam::Mat4> {
    let [width, height] = frame.viewport_size;
    if width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as f32, height as f32);
    let aspect = (w / h).max(0.01);
    let snap = &frame.snapshot;
    let eye = Vec3::from_array(snap.cam3d_eye);
    let target = Vec3::from_array(snap.cam3d_target);
    let up = Vec3::from_array(snap.cam3d_up);
    let view = flopr_core::camera_view_3d(eye, target, up);
    let near = snap.cam3d_near.max(0.02);
    let far = snap.cam3d_far.max(near + 1.0);
    let proj = if let Some(oh) = snap.cam3d_ortho_height {
        let half_h = (oh * 0.5).max(0.1);
        let half_w = half_h * aspect;
        glam::camera::rh::proj::directx::orthographic(-half_w, half_w, -half_h, half_h, near, far)
    } else {
        glam::camera::rh::proj::directx::perspective(
            snap.cam3d_fov_deg.clamp(15.0, 140.0).to_radians(),
            aspect,
            near,
            far,
        )
    };
    let vp = proj * view;
    vp.is_finite().then_some(vp)
}

fn screen_ray(frame: &SharedScriptFrame, x: f64, y: f64) -> Option<flopr_core::Ray3D> {
    let [width, height] = frame.viewport_size;
    if !(0.0..width as f64).contains(&x) || !(0.0..height as f64).contains(&y) {
        return None;
    }
    let vp = view_projection(frame)?;
    if vp.determinant() == 0.0 {
        return None;
    }
    let ray = flopr_core::screen_to_ray_3d([x as f32, y as f32], frame.viewport_size, vp.inverse());
    (Vec3::from_array(ray.origin).is_finite() && Vec3::from_array(ray.dir).is_normalized())
        .then_some(ray)
}

fn screen_raycast(frame: &SharedScriptFrame, x: f64, y: f64, distance: f64, mask: u32) -> Dynamic {
    let Some(ray) = screen_ray(frame, x, y) else {
        return Dynamic::UNIT;
    };
    if !(distance as f32).is_finite() || distance <= 0.0 {
        return Dynamic::UNIT;
    }
    let [ox, oy, oz] = ray.origin.map(f64::from);
    let [dx, dy, dz] = ray.dir.map(f64::from);
    crate::api3d::do_raycast_3d(frame, ox, oy, oz, dx, dy, dz, distance, mask)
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
                feed_id: None,
                pos: [px as f32, py as f32, pz as f32],
                target: [tx as f32, ty as f32, tz as f32],
                fov_deg: fov,
            });
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("set_camera_feed_active_3d", move |id: i64, active: bool| {
        if id > 0 {
            s.lock().unwrap().cinematic_mutations.push(CinematicMutation::SetCameraFeedActive {
                id: id as u64,
                active,
            });
        }
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "set_camera_feed_pose_3d",
        move |id: i64, px: f64, py: f64, pz: f64, tx: f64, ty: f64, tz: f64, fov_deg: f64| {
            if id > 0 && [px, py, pz, tx, ty, tz, fov_deg].iter().all(|v| (*v as f32).is_finite()) {
                s.lock().unwrap().cinematic_mutations.push(CinematicMutation::SetCamera3DPose {
                    feed_id: Some(id as u64),
                    pos: [px as f32, py as f32, pz as f32],
                    target: [tx as f32, ty as f32, tz as f32],
                    fov_deg: (fov_deg > 1.0).then_some(fov_deg.clamp(15.0, 140.0) as f32),
                });
            }
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("screen_to_ray_3d", move |x: f64, y: f64| -> Dynamic {
        let Some(ray) = screen_ray(&s.lock().unwrap(), x, y) else {
            return Dynamic::UNIT;
        };
        let mut out = Map::new();
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            out.insert(format!("o{axis}").into(), Dynamic::from(ray.origin[i] as f64));
            out.insert(format!("d{axis}").into(), Dynamic::from(ray.dir[i] as f64));
        }
        Dynamic::from_map(out)
    });

    let s = Arc::clone(&shared);
    engine.register_fn("screen_raycast_3d", move |x: f64, y: f64, distance: f64| {
        screen_raycast(&s.lock().unwrap(), x, y, distance, u32::MAX)
    });

    let s = Arc::clone(&shared);
    engine.register_fn(
        "screen_raycast_3d_mask",
        move |x: f64, y: f64, distance: f64, mask: i64| {
            screen_raycast(&s.lock().unwrap(), x, y, distance, mask.clamp(0, u32::MAX as i64) as u32)
        },
    );

    let s = Arc::clone(&shared);
    engine.register_fn("world_to_screen_3d", move |x: f64, y: f64, z: f64| -> Map {
        let frame = s.lock().unwrap();
        let w = frame.viewport_size[0].max(1) as f32;
        let h = frame.viewport_size[1].max(1) as f32;
        let clip = view_projection(&frame)
            .map(|vp| vp * Vec4::new(x as f32, y as f32, z as f32, 1.0))
            .unwrap_or(Vec4::ZERO);
        let mut out = Map::new();
        if !clip.is_finite() || clip.w <= 1e-4 {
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

fn feed_key(world: &EngineWorld, id: u64) -> Option<String> {
    let cam = world.ecs.get::<&Camera>(*world.id_to_entity.get(&id)?).ok()?;
    if matches!(cam.mode, CameraMode::Ortho2D { .. }) {
        return None;
    }
    cam.normalized_render_target()
}

pub(crate) fn apply_cinematic_mutation(world: &mut EngineWorld, cmd: CinematicMutation) {
    match cmd {
        CinematicMutation::SetCameraFeedActive { id, active } => {
            if let Some(key) = feed_key(world, id)
                && (!active || world.is_entity_active_in_hierarchy(id))
            {
                for (meta, cam) in world.ecs.query_mut::<(&EntityMeta, &mut Camera)>() {
                    if meta.id == id {
                        cam.active = active;
                    } else if active && cam.active && cam.normalized_render_target().as_ref() == Some(&key) {
                        cam.active = false;
                    }
                }
            }
        }
        CinematicMutation::SetCamera3DPos { pos } => {
            if let Some(cid) = world.active_camera_3d_id() {
                world.set_camera_world_position(cid, pos);
            }
        }
        CinematicMutation::SetCamera3DTarget { target } => {
            if let Some(cid) = world.active_camera_3d_id()
                && let Some(&ent) = world.id_to_entity.get(&cid)
                && let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
            {
                match &mut cam.mode {
                    CameraMode::Perspective3D { target: cam_t, .. }
                    | CameraMode::Ortho3D { target: cam_t, .. } => {
                        *cam_t = target;
                        cam.use_transform_rotation = false;
                    }
                    CameraMode::Ortho2D { .. } => {}
                }
            }
        }
        CinematicMutation::SetCamera3DFov { fov_deg } => {
            if let Some(cid) = world.active_camera_3d_id()
                && let Some(&ent) = world.id_to_entity.get(&cid)
                && let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent)
            {
                match &mut cam.mode {
                    CameraMode::Perspective3D { fov_deg: cam_f, .. } => {
                        *cam_f = fov_deg.clamp(15.0, 140.0);
                    }
                    CameraMode::Ortho3D { ortho_height, .. } => {
                        *ortho_height = fov_deg.max(0.2);
                    }
                    CameraMode::Ortho2D { .. } => {}
                }
            }
        }
        CinematicMutation::SetCamera3DPose {
            feed_id,
            pos,
            target,
            fov_deg,
        } => {
            let camera = match feed_id {
                Some(id) => feed_key(world, id).map(|_| id),
                None => world.active_camera_3d_id(),
            };
            if let Some(cid) = camera
                && let Some(&ent) = world.id_to_entity.get(&cid)
            {
                world.set_camera_world_position(cid, pos);
                if let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent) {
                    match &mut cam.mode {
                        CameraMode::Perspective3D {
                            target: cam_t,
                            fov_deg: cam_f,
                        } => {
                            *cam_t = target;
                            if let Some(f) = fov_deg {
                                *cam_f = f.clamp(15.0, 140.0);
                            }
                        }
                        CameraMode::Ortho3D {
                            target: cam_t,
                            ortho_height,
                        } => {
                            *cam_t = target;
                            if let Some(oh) = fov_deg {
                                *ortho_height = oh.max(0.2);
                            }
                        }
                        CameraMode::Ortho2D { .. } => {}
                    }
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
            "set_camera_feed_active_3d(id, active): enable one 3D feed per rt:name or pause this feed. Never affects the main camera.",
            "set_camera_feed_pose_3d(id, px, py, pz, tx, ty, tz, fov_deg): world-space pose of a 3D render-target camera, fov <= 1 preserves lens.",
            "world_to_screen_3d(x, y, z) -> #{ x, y, visible }",
            "screen_to_ray_3d(x, y) -> #{ ox, oy, oz, dx, dy, dz } or (); top-left viewport pixels, near plane origin, unit direction.",
            "screen_raycast_3d(x, y, distance) / screen_raycast_3d_mask(x, y, distance, mask): nearest solid raycast_3d hit or () in this tick's main camera snapshot. Skips self and triggers.",
            "3D & UI tweens via tween/tween_entity/tween_ui: pos_z, rot_x, rot_y, scale_z, camera_fov, camera_target_x/y/z, light_intensity, ui_scale"
        ]
    })
}

#[cfg(test)]
mod tests {
    use crate::ScriptHost;
    use flopr_core::{Camera, CameraMode, EngineWorld, EntityData, Script, UiElement, ViewMode};
    use std::fs;

    fn camera(name: &str, position: [f32; 3], feed: Option<&str>, active: bool) -> EntityData {
        let mut entity = EntityData::new_empty(0, name);
        entity.transform.position = position;
        entity.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0; 3],
            },
            render_target: feed.map(str::to_owned),
            active,
            ..Default::default()
        });
        entity
    }

    fn snapshot_host(world: &mut EngineWorld) -> ScriptHost {
        let mut host = ScriptHost::new();
        let mut frame = host.shared.lock().unwrap();
        frame.viewport_size = world.viewport_size;
        frame.snapshot = crate::snapshot::collect_snapshots(world, &mut host.tilemap_cache);
        drop(frame);
        host
    }

    #[test]
    fn rhai_main_camera_and_parented_feeds_switch_independently() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        let mut rig = EntityData::new_empty(0, "Rig");
        rig.transform.position = [10.0, 0.0, 0.0];
        let rig_id = world.spawn_from_data(rig);
        let old = world.spawn_from_data(camera("Old", [6.0; 3], Some("screen"), true));
        let other = world.spawn_from_data(camera("Other", [7.0; 3], Some("other"), true));
        let mut next = camera("Next", [5.0; 3], Some(" rt:screen "), false);
        next.parent = Some(rig_id);
        let next_id = world.spawn_from_data(next);
        let mut viewer = camera("Viewer", [0.0, 0.0, 4.0], None, true);
        viewer.parent = Some(rig_id);
        let viewer_id = world.spawn_from_data(viewer);
        let host = snapshot_host(&mut world);

        host.engine.run(r#"
            let next = find_by_name("Next").id;
            let main = find_by_name("Viewer").id;
            set_camera_3d_pose(1.0, 2.0, 3.0, 0.0, 1.0, 0.0, 65.0);
            set_camera_feed_pose_3d(next, 9.0, 7.0, 0.0, 6.0, 0.0, 0.0, 43.0);
            set_camera_feed_active_3d(next, true);
            set_camera_feed_active_3d(main, false);
            set_camera_feed_active_3d(9999, true);
            set_camera_feed_pose_3d(main, 15.0, 7.0, 0.0, 6.0, 0.0, 0.0, 43.0);
        "#).unwrap();
        assert_eq!(world.world_transform(viewer_id).position, [10.0, 0.0, 4.0]);
        for cmd in host.shared.lock().unwrap().cinematic_mutations.drain(..) {
            super::apply_cinematic_mutation(&mut world, cmd);
        }

        assert_eq!(world.active_camera_id(), Some(viewer_id));
        assert_eq!(world.world_transform(viewer_id).position, [1.0, 2.0, 3.0]);
        assert_eq!(world.world_transform(next_id).position, [9.0, 7.0, 0.0]);
        assert_eq!(world.world_transform(old).position, [6.0; 3]);
        let feeds = world.active_render_target_cameras();
        assert_eq!(feeds.len(), 2);
        assert_eq!(feeds[0].0, other);
        assert_eq!(feeds[1].0, next_id);
        assert!(matches!(feeds[1].2.mode, CameraMode::Perspective3D { fov_deg: 43.0, .. }));
    }

    #[test]
    fn rhai_screen_rays_hit_mesh_walls_and_respect_layers_in_both_projections() {
        use flopr_core::{Collider3D, ColliderShape3D, Mesh3D, MeshKind};

        for ortho in [false, true] {
            let mut world = EngineWorld::new();
            world.view_mode = ViewMode::Mode3D;
            world.viewport_size = [1280, 720];
            world.spawn_from_data(camera("Remote", [7.0; 3], Some("monitor"), true));
            let mut viewer = camera("Viewer", [0.0, 0.0, 5.0], None, true);
            if ortho {
                viewer.camera.as_mut().unwrap().mode = CameraMode::Ortho3D {
                    ortho_height: 6.0,
                    target: [0.0; 3],
                };
            }
            world.spawn_from_data(viewer);
            let mut wall = EntityData::new_empty(0, "Wall");
            wall.mesh = Some(Mesh3D { kind: MeshKind::Cube, ..Default::default() });
            wall.transform.scale = [6.0, 6.0, 0.5];
            wall.collider3d = Some(Collider3D {
                shape: ColliderShape3D::TriMesh,
                layer: 2,
                is_static: true,
                ..Default::default()
            });
            world.spawn_from_data(wall);
            let mut object = EntityData::new_empty(0, "Behind");
            object.transform.position = [0.0, 0.0, -2.0];
            object.collider3d = Some(Collider3D {
                shape: ColliderShape3D::Sphere { radius: 0.3 },
                layer: 4,
                is_static: true,
                ..Default::default()
            });
            world.spawn_from_data(object);
            let host = snapshot_host(&mut world);
            let status = host.engine.eval::<bool>(r#"
                let cx = viewport_width() * 0.5;
                let cy = viewport_height() * 0.5;
                let ray = screen_to_ray_3d(cx, cy);
                let center = screen_raycast_3d(cx, cy, 9.0);
                let mask = screen_raycast_3d_mask(cx, cy, 9.0, 4);
                let point = world_to_screen_3d(1.0, 0.5, 0.0);
                let off_center = screen_raycast_3d(point.x, point.y, 9.0);
                let back = world_to_screen_3d(off_center.x, off_center.y, off_center.z);
                ray.dz < -0.999 && ray.oz < 5.0 && ray.oz > 4.0
                    && center.name == "Wall" && mask.name == "Behind"
                    && raycast_3d(0.0, 0.0, 5.0, 0.0, 0.0, -1.0, 9.0).name == "Wall"
                    && point.visible && off_center.name == "Wall"
                    && abs(back.x - point.x) < 0.1 && abs(back.y - point.y) < 0.1
                    && screen_raycast_3d(cx, cy, 1.0) == ()
                    && screen_raycast_3d(-1.0, cy, 10.0) == ()
                    && screen_to_ray_3d(1280.0, cy) == ()
                    && screen_raycast_3d_mask(cx, cy, 9.0, 0) == ()
            "#).unwrap();
            assert!(status, "orthographic: {ortho}");
        }
    }

    #[test]
    fn rhai_vertical_view_hits_terrain_without_blocking_clearance_above_it() {
        use flopr_core::{Terrain3D, TerrainPreset3D};

        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        world.viewport_size = [800, 600];
        world.spawn_from_data(camera("Ceiling", [0.0, 5.0, 0.0], None, true));
        let mut ground = EntityData::new_empty(0, "Ground");
        ground.terrain3d = Some(Terrain3D {
            collider: true,
            preset: TerrainPreset3D::Flat,
            resolution_x: 8,
            resolution_z: 8,
            ..Default::default()
        });
        world.spawn_from_data(ground);
        let host = snapshot_host(&mut world);
        assert!(host.engine.eval::<bool>(r#"
            let hit = screen_raycast_3d(400.0, 300.0, 20.0);
            hit.name == "Ground" && abs(hit.y) < 0.01
                && is_walkable_3d(0.0, 0.0, 0.0, 0.3, 1.7)
                && overlap_sphere_3d(0.0, 1.5, 0.0, 0.25).len == 0
        "#).unwrap());
    }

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
