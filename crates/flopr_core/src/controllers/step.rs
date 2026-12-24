use super::{
    PlatformerController2D, ThirdPersonController3D, TopDownController2D, TopDownFacingMode,
    angle_move_toward_deg, input_down, input_just_pressed, input_just_released,
    is_gameplay_paused_for_controllers, move_toward,
};
use crate::components::{
    Collider2D, ColliderShape2D, EntityMeta, RigidBody2D, Sprite2D, SpriteAnimation, Transform,
    Velocity,
};
use crate::scene3d::Animator3D;
use crate::world::EngineWorld;
use flopr_physics3d::CharacterController3D;
use glam::Vec3;

pub(crate) fn is_entity_dropping_through_one_way(world: &EngineWorld, id: u64) -> bool {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return false;
    };
    world
        .ecs
        .get::<&PlatformerController2D>(ent)
        .map(|c| c.drop_through_timer > 0.0)
        .unwrap_or(false)
}

fn is_standing_on_one_way_platform(world: &EngineWorld, id: u64) -> bool {
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return false;
    };
    let Ok(col) = world.ecs.get::<&Collider2D>(ent).map(|c| *c) else {
        return false;
    };
    let wt = world.world_transform(id);
    let (rhw, rhh) = match col.shape {
        ColliderShape2D::Box => (
            col.half_extents[0] * wt.scale[0].abs(),
            col.half_extents[1] * wt.scale[1].abs(),
        ),
        ColliderShape2D::Circle { radius } => {
            let r = radius * wt.scale[0].abs().max(wt.scale[1].abs());
            (r, r)
        }
    };
    let rcx = wt.position[0] + col.offset[0] * wt.scale[0];
    let r_bot = wt.position[1] + col.offset[1] * wt.scale[1] - rhh;

    for (meta, pcol) in world.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
        if meta.id == id
            || !(pcol.is_static || pcol.is_kinematic)
            || !pcol.is_one_way
            || pcol.is_trigger
            || !world.is_entity_active_in_hierarchy(meta.id)
        {
            continue;
        }
        if (col.layer & pcol.mask) == 0 || (pcol.layer & col.mask) == 0 {
            continue;
        }
        let pwt = world.world_transform(meta.id);
        let (phw, phh) = match pcol.shape {
            ColliderShape2D::Box => (
                pcol.half_extents[0] * pwt.scale[0].abs(),
                pcol.half_extents[1] * pwt.scale[1].abs(),
            ),
            ColliderShape2D::Circle { radius } => {
                let r = radius * pwt.scale[0].abs().max(pwt.scale[1].abs());
                (r, r)
            }
        };
        let pcx = pwt.position[0] + pcol.offset[0] * pwt.scale[0];
        let p_top = pwt.position[1] + pcol.offset[1] * pwt.scale[1] + phh;
        let gap = r_bot - p_top;
        if (rcx - pcx).abs() < phw + rhw && (-6.0..=6.0).contains(&gap) {
            return true;
        }
    }
    false
}

fn select_sprite_clip(world: &mut EngineWorld, id: u64, clip: &str) {
    if clip.trim().is_empty() {
        return;
    }
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    let switched_start = if let Ok(mut anim) = world.ecs.get::<&mut SpriteAnimation>(ent) {
        if !anim.clips.contains_key(clip) {
            None
        } else {
            let switched = anim.current_clip.as_deref() != Some(clip) || !anim.playing;
            if anim.play_clip(clip) && switched {
                Some(anim.start_frame)
            } else {
                None
            }
        }
    } else {
        None
    };
    if let Some(sf) = switched_start
        && let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent)
    {
        sp.frame = sf;
    }
}

pub(crate) fn step_controllers_2d_pre(world: &mut EngineWorld, dt: f32) {
    let missing_plat_rb: Vec<hecs::Entity> = world
        .ecs
        .query::<hecs::Entity>()
        .with::<&PlatformerController2D>()
        .without::<&RigidBody2D>()
        .iter()
        .collect();
    for ent in missing_plat_rb {
        let _ = world.ecs.insert_one(ent, RigidBody2D::default());
    }
    let missing_plat_vel: Vec<hecs::Entity> = world
        .ecs
        .query::<hecs::Entity>()
        .with::<&PlatformerController2D>()
        .without::<&Velocity>()
        .iter()
        .collect();
    for ent in missing_plat_vel {
        let _ = world.ecs.insert_one(ent, Velocity::default());
    }
    let missing_td_vel: Vec<hecs::Entity> = world
        .ecs
        .query::<hecs::Entity>()
        .with::<&TopDownController2D>()
        .without::<&Velocity>()
        .iter()
        .collect();
    for ent in missing_td_vel {
        let _ = world.ecs.insert_one(ent, Velocity::default());
    }

    let plat_ids: Vec<u64> = world
        .ecs
        .query::<(&EntityMeta, &PlatformerController2D)>()
        .iter()
        .filter_map(|(m, c)| (c.enabled && world.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
        .collect();

    for id in plat_ids {
        let Some(&ent) = world.id_to_entity.get(&id) else {
            continue;
        };
        let Ok(mut ctrl) = world.ecs.get::<&PlatformerController2D>(ent).map(|c| (*c).clone())
        else {
            continue;
        };
        let grounded = world
            .ecs
            .get::<&RigidBody2D>(ent)
            .map(|r| r.is_grounded)
            .unwrap_or(false);
        let mut vel = world
            .ecs
            .get::<&Velocity>(ent)
            .map(|v| *v)
            .unwrap_or_default();

        ctrl.just_jumped = false;
        ctrl.drop_through_timer = (ctrl.drop_through_timer - dt).max(0.0);
        if grounded {
            ctrl.coyote_timer = ctrl.coyote_time.max(0.0);
            ctrl.air_jumps_left = ctrl.max_air_jumps;
        } else {
            ctrl.coyote_timer = (ctrl.coyote_timer - dt).max(0.0);
        }

        let paused = is_gameplay_paused_for_controllers(world, ctrl.pause_during_dialogue);
        if paused {
            ctrl.jump_buffer_timer = 0.0;
            let decel = if grounded { ctrl.ground_decel } else { ctrl.air_decel };
            vel.linear[0] = move_toward(vel.linear[0], 0.0, decel.max(0.0) * dt);
        } else {
            let mut move_x = 0.0_f32;
            if input_down(world, &ctrl.left_action) {
                move_x -= 1.0;
            }
            if input_down(world, &ctrl.right_action) {
                move_x += 1.0;
            }
            let pad_x = world.input.gamepad_axis("left_x");
            if move_x.abs() < 0.01 && pad_x.abs() > 0.15 {
                move_x = pad_x.clamp(-1.0, 1.0);
            }
            if move_x > 0.01 {
                ctrl.facing_right = true;
            } else if move_x < -0.01 {
                ctrl.facing_right = false;
            }

            let down_held =
                input_down(world, &ctrl.down_action) || world.input.gamepad_axis("left_y") < -0.5;
            let jump_pressed = input_just_pressed(world, &ctrl.jump_action);
            let jump_released = input_just_released(world, &ctrl.jump_action);

            let standing_one_way = ctrl.allow_drop_through
                && grounded
                && down_held
                && jump_pressed
                && is_standing_on_one_way_platform(world, id);

            if standing_one_way {
                ctrl.drop_through_timer = 0.20;
                ctrl.coyote_timer = 0.0;
                ctrl.jump_buffer_timer = 0.0;
                vel.linear[1] = vel.linear[1].min(-40.0);
            } else {
                if jump_pressed {
                    ctrl.jump_buffer_timer = ctrl.jump_buffer_time.max(0.0);
                } else {
                    ctrl.jump_buffer_timer = (ctrl.jump_buffer_timer - dt).max(0.0);
                }

                if ctrl.jump_buffer_timer > 0.0 {
                    if ctrl.coyote_timer > 0.0 {
                        vel.linear[1] = ctrl.jump_velocity.max(0.0);
                        ctrl.coyote_timer = 0.0;
                        ctrl.jump_buffer_timer = 0.0;
                        ctrl.just_jumped = true;
                    } else if ctrl.air_jumps_left > 0 {
                        vel.linear[1] = ctrl.jump_velocity.max(0.0);
                        ctrl.air_jumps_left -= 1;
                        ctrl.jump_buffer_timer = 0.0;
                        ctrl.just_jumped = true;
                    }
                }

                if jump_released && vel.linear[1] > 0.0 {
                    vel.linear[1] *= ctrl.jump_cut_multiplier.clamp(0.0, 1.0);
                }
            }

            let target_vx = move_x * ctrl.move_speed.max(0.0);
            let rate = match (grounded, move_x.abs() > 0.01) {
                (true, true) => ctrl.ground_accel,
                (true, false) => ctrl.ground_decel,
                (false, true) => ctrl.air_accel,
                (false, false) => ctrl.air_decel,
            };
            vel.linear[0] = move_toward(vel.linear[0], target_vx, rate.max(0.0) * dt);
        }

        if ctrl.max_fall_speed > 0.0 && vel.linear[1] < -ctrl.max_fall_speed {
            vel.linear[1] = -ctrl.max_fall_speed;
        }

        if let Ok(mut v_ref) = world.ecs.get::<&mut Velocity>(ent) {
            *v_ref = vel;
        }
        if let Ok(mut c_ref) = world.ecs.get::<&mut PlatformerController2D>(ent) {
            *c_ref = ctrl;
        }
    }

    let td_ids: Vec<u64> = world
        .ecs
        .query::<(&EntityMeta, &TopDownController2D)>()
        .iter()
        .filter_map(|(m, c)| (c.enabled && world.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
        .collect();

    for id in td_ids {
        let Some(&ent) = world.id_to_entity.get(&id) else {
            continue;
        };
        let Ok(mut ctrl) = world.ecs.get::<&TopDownController2D>(ent).map(|c| (*c).clone())
        else {
            continue;
        };
        let mut vel = world
            .ecs
            .get::<&Velocity>(ent)
            .map(|v| *v)
            .unwrap_or_default();

        ctrl.dash_cooldown_timer = (ctrl.dash_cooldown_timer - dt).max(0.0);
        if ctrl.dash_timer > 0.0 {
            ctrl.dash_timer = (ctrl.dash_timer - dt).max(0.0);
        }

        let paused = is_gameplay_paused_for_controllers(world, ctrl.pause_during_dialogue);
        let mut dir = [0.0_f32; 2];
        if !paused {
            if input_down(world, &ctrl.left_action) {
                dir[0] -= 1.0;
            }
            if input_down(world, &ctrl.right_action) {
                dir[0] += 1.0;
            }
            if input_down(world, &ctrl.up_action) {
                dir[1] += 1.0;
            }
            if input_down(world, &ctrl.down_action) {
                dir[1] -= 1.0;
            }
            let pad_x = world.input.gamepad_axis("left_x");
            let pad_y = world.input.gamepad_axis("left_y");
            if dir[0].abs() < 0.01 && pad_x.abs() > 0.15 {
                dir[0] = pad_x;
            }
            if dir[1].abs() < 0.01 && pad_y.abs() > 0.15 {
                dir[1] = pad_y;
            }
            let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            if len > 1e-4 {
                dir[0] /= len;
                dir[1] /= len;
                ctrl.facing_dir = dir;
            }
            if ctrl.dash_enabled
                && ctrl.dash_timer <= 0.0
                && ctrl.dash_cooldown_timer <= 0.0
                && input_just_pressed(world, &ctrl.dash_action)
            {
                let dlen = (ctrl.facing_dir[0] * ctrl.facing_dir[0]
                    + ctrl.facing_dir[1] * ctrl.facing_dir[1])
                    .sqrt();
                ctrl.dash_dir = if dlen > 1e-4 {
                    [ctrl.facing_dir[0] / dlen, ctrl.facing_dir[1] / dlen]
                } else {
                    [1.0, 0.0]
                };
                ctrl.dash_timer = ctrl.dash_duration.max(0.02);
                ctrl.dash_cooldown_timer = ctrl.dash_cooldown.max(ctrl.dash_duration);
            }
        }

        if ctrl.dash_timer > 0.0 {
            vel.linear[0] = ctrl.dash_dir[0] * ctrl.dash_speed.max(0.0);
            vel.linear[1] = ctrl.dash_dir[1] * ctrl.dash_speed.max(0.0);
        } else {
            let has_input = !paused && (dir[0].abs() > 1e-4 || dir[1].abs() > 1e-4);
            let target_vx = dir[0] * ctrl.move_speed.max(0.0);
            let target_vy = dir[1] * ctrl.move_speed.max(0.0);
            let rate = if has_input {
                ctrl.acceleration.max(0.0) * dt
            } else {
                ctrl.friction.max(0.0) * dt
            };
            let dvx = target_vx - vel.linear[0];
            let dvy = target_vy - vel.linear[1];
            let dist = (dvx * dvx + dvy * dvy).sqrt();
            if dist <= rate {
                vel.linear[0] = target_vx;
                vel.linear[1] = target_vy;
            } else if dist > 1e-6 {
                vel.linear[0] += (dvx / dist) * rate;
                vel.linear[1] += (dvy / dist) * rate;
            }
        }

        match ctrl.facing_mode {
            TopDownFacingMode::None => {}
            TopDownFacingMode::FlipX => {
                if ctrl.facing_dir[0].abs() > 0.05
                    && let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent)
                {
                    sp.flip_x = ctrl.facing_dir[0] < 0.0;
                }
            }
            TopDownFacingMode::RotateToMove => {
                if (dir[0].abs() > 1e-4 || dir[1].abs() > 1e-4)
                    && let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent)
                {
                    let target_deg =
                        ctrl.facing_dir[1].atan2(ctrl.facing_dir[0]).to_degrees()
                            + ctrl.rotation_offset_deg;
                    tr.rotation_deg[2] = angle_move_toward_deg(
                        tr.rotation_deg[2],
                        target_deg,
                        ctrl.turn_speed_deg.max(1.0) * dt,
                    );
                }
            }
        }

        let speed = (vel.linear[0] * vel.linear[0] + vel.linear[1] * vel.linear[1]).sqrt();
        let desired_clip = if ctrl.dash_timer > 0.0 && !ctrl.dash_clip.trim().is_empty() {
            ctrl.dash_clip.clone()
        } else if speed > 10.0 {
            ctrl.move_clip.clone()
        } else {
            ctrl.idle_clip.clone()
        };
        if let Ok(mut v_ref) = world.ecs.get::<&mut Velocity>(ent) {
            *v_ref = vel;
        }
        if let Ok(mut c_ref) = world.ecs.get::<&mut TopDownController2D>(ent) {
            *c_ref = ctrl;
        }
        select_sprite_clip(world, id, &desired_clip);
    }
}

pub(crate) fn step_controllers_2d_post(world: &mut EngineWorld) {
    let plat_ids: Vec<u64> = world
        .ecs
        .query::<(&EntityMeta, &PlatformerController2D)>()
        .iter()
        .filter_map(|(m, c)| (c.enabled && world.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
        .collect();

    for id in plat_ids {
        let Some(&ent) = world.id_to_entity.get(&id) else {
            continue;
        };
        let now_grounded = world
            .ecs
            .get::<&RigidBody2D>(ent)
            .map(|r| r.is_grounded)
            .unwrap_or(false);
        let vel_linear = world
            .ecs
            .get::<&Velocity>(ent)
            .map(|v| v.linear)
            .unwrap_or([0.0, 0.0, 0.0]);
        let (auto_flip, facing_right, desired_clip) = {
            let Ok(mut ctrl) = world.ecs.get::<&mut PlatformerController2D>(ent) else {
                continue;
            };
            ctrl.just_landed = !ctrl.was_grounded && now_grounded;
            ctrl.was_grounded = now_grounded;
            let clip = if !now_grounded {
                if vel_linear[1] > 10.0 {
                    ctrl.jump_clip.clone()
                } else {
                    ctrl.fall_clip.clone()
                }
            } else if vel_linear[0].abs() > 12.0 {
                ctrl.run_clip.clone()
            } else {
                ctrl.idle_clip.clone()
            };
            (ctrl.auto_flip_x, ctrl.facing_right, clip)
        };
        if auto_flip && let Ok(mut sp) = world.ecs.get::<&mut Sprite2D>(ent) {
            sp.flip_x = !facing_right;
        }
        select_sprite_clip(world, id, &desired_clip);
    }
}

pub(crate) fn step_third_person_controllers_3d(world: &mut EngineWorld, dt: f32, cinematic: bool) {
    let missing_ch3: Vec<hecs::Entity> = world
        .ecs
        .query::<hecs::Entity>()
        .with::<&ThirdPersonController3D>()
        .without::<&CharacterController3D>()
        .iter()
        .collect();
    for ent in missing_ch3 {
        let _ = world.ecs.insert_one(ent, CharacterController3D::default());
    }

    let ids: Vec<u64> = world
        .ecs
        .query::<(&EntityMeta, &ThirdPersonController3D)>()
        .iter()
        .filter_map(|(m, c)| (c.enabled && world.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
        .collect();

    for id in ids {
        let Some(&ent) = world.id_to_entity.get(&id) else {
            continue;
        };
        let Ok(mut ctrl) = world.ecs.get::<&ThirdPersonController3D>(ent).map(|c| (*c).clone())
        else {
            continue;
        };
        if !ctrl.cam_yaw_initialized {
            ctrl.current_cam_yaw_deg = ctrl.camera_yaw_deg;
            ctrl.cam_yaw_initialized = true;
        }
        if !ctrl.cam_pitch_initialized {
            ctrl.current_cam_pitch_deg = ctrl.camera_pitch_deg;
            ctrl.cam_pitch_initialized = true;
        }

        let paused = is_gameplay_paused_for_controllers(world, ctrl.pause_during_dialogue);
        if !paused {
            let mut orbit_delta = 0.0_f32;
            if input_down(world, &ctrl.orbit_left_key) {
                orbit_delta += 1.0;
            }
            if input_down(world, &ctrl.orbit_right_key) {
                orbit_delta -= 1.0;
            }
            let r_stick = world.input.gamepad_axis("right_x");
            if orbit_delta.abs() < 0.01 && r_stick.abs() > 0.15 {
                orbit_delta = -r_stick;
            }
            ctrl.current_cam_yaw_deg =
                (ctrl.current_cam_yaw_deg + orbit_delta * ctrl.camera_orbit_speed_deg * dt)
                    .rem_euclid(360.0);
            if ctrl.mouse_look {
                let sens = ctrl.mouse_sensitivity.max(0.0);
                ctrl.current_cam_yaw_deg =
                    (ctrl.current_cam_yaw_deg - world.input.mouse_delta[0] * sens).rem_euclid(360.0);
                let min_p = ctrl.camera_pitch_min_deg.min(ctrl.camera_pitch_max_deg);
                let max_p = ctrl.camera_pitch_max_deg.max(ctrl.camera_pitch_min_deg);
                ctrl.current_cam_pitch_deg = (ctrl.current_cam_pitch_deg
                    + world.input.mouse_delta[1] * sens)
                    .clamp(min_p, max_p);
            }
            if !ctrl.first_person_toggle_action.trim().is_empty()
                && input_just_pressed(world, &ctrl.first_person_toggle_action)
            {
                ctrl.first_person = !ctrl.first_person;
            }
        }

        let (forward, right) = if ctrl.camera_follow {
            let yaw = ctrl.current_cam_yaw_deg.to_radians();
            let fwd = Vec3::new(-yaw.sin(), 0.0, -yaw.cos()).normalize_or_zero();
            let rgt = Vec3::new(yaw.cos(), 0.0, -yaw.sin()).normalize_or_zero();
            (fwd, rgt)
        } else {
            let cam_fwd = world
                .active_camera()
                .and_then(|(tr, cam)| match cam.mode {
                    crate::components::CameraMode::Perspective3D { target, .. }
                    | crate::components::CameraMode::Ortho3D { target, .. } => {
                        let d = Vec3::new(
                            target[0] - tr.position[0],
                            0.0,
                            target[2] - tr.position[2],
                        );
                        (d.length_squared() > 1e-4).then(|| d.normalize())
                    }
                    _ => None,
                })
                .unwrap_or(Vec3::NEG_Z);
            let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
            (cam_fwd, cam_right)
        };

        let mut ix = 0.0_f32;
        let mut iz = 0.0_f32;
        let mut sprinting = false;
        let mut jump_pressed = false;
        if !paused {
            if input_down(world, &ctrl.left_action) {
                ix -= 1.0;
            }
            if input_down(world, &ctrl.right_action) {
                ix += 1.0;
            }
            if input_down(world, &ctrl.forward_action) {
                iz += 1.0;
            }
            if input_down(world, &ctrl.backward_action) {
                iz -= 1.0;
            }
            let pad_x = world.input.gamepad_axis("left_x");
            let pad_y = world.input.gamepad_axis("left_y");
            if ix.abs() < 0.01 && pad_x.abs() > 0.15 {
                ix = pad_x;
            }
            if iz.abs() < 0.01 && pad_y.abs() > 0.15 {
                iz = pad_y;
            }
            sprinting = input_down(world, &ctrl.sprint_action);
            jump_pressed = input_just_pressed(world, &ctrl.jump_action);
        }

        let mut move_dir = right * ix + forward * iz;
        if move_dir.length_squared() > 1.0 {
            move_dir = move_dir.normalize();
        }
        let has_move = move_dir.length_squared() > 1e-4;
        let top_speed = if sprinting {
            ctrl.sprint_speed.max(ctrl.move_speed)
        } else {
            ctrl.move_speed.max(0.0)
        };
        let desired_horiz = move_dir * top_speed;
        let accel_mult = if ctrl.is_grounded {
            1.0
        } else {
            ctrl.air_control.clamp(0.0, 1.0)
        };
        let rate = if has_move {
            ctrl.acceleration.max(0.0) * accel_mult * dt
        } else {
            ctrl.deceleration.max(0.0) * accel_mult * dt
        };
        let cur_horiz = Vec3::new(ctrl.vel[0], 0.0, ctrl.vel[2]);
        let delta_horiz = desired_horiz - cur_horiz;
        let next_horiz = if delta_horiz.length() <= rate {
            desired_horiz
        } else {
            cur_horiz + delta_horiz.normalize_or_zero() * rate
        };
        ctrl.vel[0] = next_horiz.x;
        ctrl.vel[2] = next_horiz.z;

        ctrl.just_jumped = false;
        if ctrl.is_grounded {
            ctrl.coyote_timer = ctrl.coyote_time.max(0.0);
        } else {
            ctrl.coyote_timer = (ctrl.coyote_timer - dt).max(0.0);
        }
        if jump_pressed {
            ctrl.jump_buffer_timer = ctrl.jump_buffer_time.max(0.0);
        } else {
            ctrl.jump_buffer_timer = (ctrl.jump_buffer_timer - dt).max(0.0);
        }

        if ctrl.jump_buffer_timer > 0.0 && ctrl.coyote_timer > 0.0 {
            ctrl.vel[1] = ctrl.jump_velocity.max(0.0);
            ctrl.coyote_timer = 0.0;
            ctrl.jump_buffer_timer = 0.0;
            ctrl.is_grounded = false;
            ctrl.just_jumped = true;
        } else {
            ctrl.vel[1] += world.gravity_3d[1] * ctrl.gravity_scale.max(0.0) * dt;
            if ctrl.is_grounded && ctrl.vel[1] < 0.0 {
                ctrl.vel[1] = ctrl.vel[1].max(-2.0).min(-0.5);
            }
        }

        let new_vel = world.move_character_3d(id, ctrl.vel, dt);
        ctrl.vel = new_vel;
        let now_grounded = world.is_entity_grounded_3d(id);
        ctrl.just_landed = !ctrl.was_grounded && now_grounded;
        ctrl.was_grounded = now_grounded;
        ctrl.is_grounded = now_grounded;

        if let Ok(mut v_ref) = world.ecs.get::<&mut Velocity>(ent) {
            v_ref.linear = ctrl.vel;
        }

        if has_move && let Ok(mut tr) = world.ecs.get::<&mut Transform>(ent) {
            // `transform_forward` points along `-Z` when `rotation_deg.y == 0`.
            let target_yaw =
                (-move_dir.x).atan2(-move_dir.z).to_degrees() + ctrl.model_yaw_offset_deg;
            tr.rotation_deg[1] = angle_move_toward_deg(
                tr.rotation_deg[1],
                target_yaw,
                ctrl.turn_speed_deg.max(1.0) * dt,
            );
        }

        if ctrl.auto_animate
            && let Ok(mut anim3d) = world.ecs.get::<&mut Animator3D>(ent)
        {
            let horiz_speed = Vec3::new(ctrl.vel[0], 0.0, ctrl.vel[2]).length();
            let desired_clip = if !ctrl.is_grounded && !ctrl.jump_clip.trim().is_empty() {
                ctrl.jump_clip.as_str()
            } else if horiz_speed > ctrl.move_speed * 1.15 && !ctrl.run_clip.trim().is_empty() {
                ctrl.run_clip.as_str()
            } else if horiz_speed > 0.25 && !ctrl.walk_clip.trim().is_empty() {
                ctrl.walk_clip.as_str()
            } else {
                ctrl.idle_clip.as_str()
            };
            if !desired_clip.is_empty() {
                anim3d.crossfade(desired_clip, ctrl.anim_crossfade.max(0.0));
            }
        }

        let cam_follow = ctrl.camera_follow;
        let cam_dist = ctrl.camera_distance.max(0.5);
        let cam_h = ctrl.camera_height;
        let cam_look_h = ctrl.camera_look_height;
        let cam_smooth = ctrl.camera_smooth;
        let cam_yaw = ctrl.current_cam_yaw_deg;
        let cam_pitch = ctrl.current_cam_pitch_deg;
        let cam_mouse_look = ctrl.mouse_look;
        let cam_collision = ctrl.camera_collision;
        let first_person = ctrl.first_person;
        let eye_h = ctrl.first_person_eye_height;

        if let Ok(mut c_ref) = world.ecs.get::<&mut ThirdPersonController3D>(ent) {
            *c_ref = ctrl;
        }

        if cam_follow && !cinematic {
            let wt = world.world_transform(id);
            let p = Vec3::from_array(wt.position);
            let yaw_rad = cam_yaw.to_radians();
            let pitch_rad = cam_pitch.to_radians();
            let (desired_eye, desired_target) = if first_person {
                let eye = p + Vec3::Y * eye_h;
                let fwd = Vec3::new(
                    -yaw_rad.sin() * pitch_rad.cos(),
                    -pitch_rad.sin(),
                    -yaw_rad.cos() * pitch_rad.cos(),
                )
                .normalize_or_zero();
                (eye, eye + fwd * 4.0)
            } else {
                let target = p + Vec3::Y * cam_look_h;
                let desired_eye = if cam_mouse_look {
                    let cp = pitch_rad.cos();
                    let sp = pitch_rad.sin();
                    let back = Vec3::new(yaw_rad.sin() * cp, sp, yaw_rad.cos() * cp)
                        .normalize_or_zero();
                    let mut dist = cam_dist;
                    if cam_collision
                        && let Some(hit) = world.raycast_3d_world(
                            target.to_array(),
                            back.to_array(),
                            cam_dist + 0.15,
                            u32::MAX,
                            Some(id),
                            false,
                        )
                    {
                        dist = (hit.distance - 0.15).clamp(0.35, cam_dist);
                    }
                    target + back * dist
                } else {
                    let back = Vec3::new(yaw_rad.sin(), 0.0, yaw_rad.cos());
                    let raw_eye = p + back * cam_dist + Vec3::Y * cam_h;
                    let delta = raw_eye - target;
                    let dlen = delta.length();
                    if cam_collision && dlen > 1e-4 {
                        let dir = delta / dlen;
                        let clamped = world
                            .raycast_3d_world(
                                target.to_array(),
                                dir.to_array(),
                                dlen + 0.15,
                                u32::MAX,
                                Some(id),
                                false,
                            )
                            .map(|h| (h.distance - 0.15).clamp(0.35, dlen))
                            .unwrap_or(dlen);
                        target + dir * clamped
                    } else {
                        raw_eye
                    }
                };
                (desired_eye, target)
            };

            if let Some(cid) = world.active_camera_3d_id()
                && let Some(&cam_ent) = world.id_to_entity.get(&cid)
            {
                let alpha = if cam_smooth <= 0.0 {
                    1.0
                } else {
                    (1.0 - (-cam_smooth * dt).exp()).clamp(0.0, 1.0)
                };
                let pose = world.world_transform(cid);
                let eye = Vec3::from_array(pose.position);
                world.set_camera_world_position(cid, eye.lerp(desired_eye, alpha).to_array());
                if let Ok(mut cam) = world.ecs.get::<&mut crate::components::Camera>(cam_ent) {
                    match cam.mode {
                        crate::components::CameraMode::Perspective3D { target, fov_deg } => {
                            let cur_t = if cam.use_transform_rotation {
                                eye + Vec3::from_array(crate::scene3d::transform_forward(&pose))
                            } else {
                                Vec3::from_array(target)
                            };
                            cam.mode = crate::components::CameraMode::Perspective3D {
                                target: cur_t.lerp(desired_target, alpha).to_array(),
                                fov_deg,
                            };
                            cam.use_transform_rotation = false;
                        }
                        crate::components::CameraMode::Ortho3D {
                            target,
                            ortho_height,
                        } => {
                            let cur_t = if cam.use_transform_rotation {
                                eye + Vec3::from_array(crate::scene3d::transform_forward(&pose))
                            } else {
                                Vec3::from_array(target)
                            };
                            cam.mode = crate::components::CameraMode::Ortho3D {
                                target: cur_t.lerp(desired_target, alpha).to_array(),
                                ortho_height,
                            };
                            cam.use_transform_rotation = false;
                        }
                        crate::components::CameraMode::Ortho2D { .. } => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Camera, CameraMode, EntityData, SpriteAnimClip};
    use flopr_physics3d::{Collider3D, ColliderShape3D as Shape3D};
    use std::collections::BTreeMap;

    fn spawn_floor_2d(world: &mut EngineWorld, y: f32, one_way: bool) -> u64 {
        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, y, 0.0];
        floor.collider2d = Some(Collider2D {
            half_extents: [400.0, 16.0],
            is_static: true,
            is_one_way: one_way,
            ..Default::default()
        });
        world.spawn_from_data(floor)
    }

    #[test]
    fn platformer_2d_movement_coyote_buffer_jump_cut_and_drop_through() {
        let mut world = EngineWorld::new();
        spawn_floor_2d(&mut world, 0.0, false);

        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("idle"),
            SpriteAnimClip {
                start_frame: 0,
                end_frame: 1,
                fps: 6.0,
                looping: true,
            },
        );
        clips.insert(
            String::from("run"),
            SpriteAnimClip {
                start_frame: 2,
                end_frame: 5,
                fps: 10.0,
                looping: true,
            },
        );
        clips.insert(
            String::from("jump"),
            SpriteAnimClip {
                start_frame: 6,
                end_frame: 6,
                fps: 8.0,
                looping: false,
            },
        );

        let mut player = EntityData::new_empty(0, "Hero");
        player.transform.position = [0.0, 32.0, 0.0];
        player.sprite = Some(Sprite2D::default());
        player.animation = Some(SpriteAnimation {
            clips,
            ..Default::default()
        });
        player.collider2d = Some(Collider2D {
            half_extents: [12.0, 16.0],
            ..Default::default()
        });
        player.platformer2d = Some(PlatformerController2D {
            move_speed: 200.0,
            coyote_time: 0.15,
            jump_buffer_time: 0.15,
            ..Default::default()
        });
        let pid = world.spawn_from_data(player);

        for _ in 0..8 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        assert!(world.is_entity_grounded(pid));

        world.input.set_key_down("d", true);
        for _ in 0..15 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        let after_run = world.get_entity_data(pid).unwrap();
        assert!(after_run.transform.position[0] > 20.0);
        assert_eq!(after_run.animation.unwrap().current_clip.as_deref(), Some("run"));
        world.input.set_key_down("d", false);

        world.input.set_key_down("space", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        let vy_jump = world.get_entity_data(pid).unwrap().velocity.unwrap().linear[1];
        assert!(vy_jump > 400.0);

        world.input.set_key_down("space", false);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        let vy_cut = world.get_entity_data(pid).unwrap().velocity.unwrap().linear[1];
        assert!(vy_cut < vy_jump * 0.6);

        let mut buf_world = EngineWorld::new();
        spawn_floor_2d(&mut buf_world, 0.0, false);
        let mut faller = EntityData::new_empty(0, "Faller");
        faller.transform.position = [0.0, 34.0, 0.0];
        faller.collider2d = Some(Collider2D {
            half_extents: [10.0, 12.0],
            ..Default::default()
        });
        faller.platformer2d = Some(PlatformerController2D {
            jump_buffer_time: 0.25,
            ..Default::default()
        });
        let fid = buf_world.spawn_from_data(faller);
        buf_world.input.set_key_down("space", true);
        buf_world.step_physics(1.0 / 60.0);
        buf_world.input.begin_frame();
        buf_world.input.set_key_down("space", false);
        let mut saw_buffered_jump = false;
        for _ in 0..12 {
            buf_world.step_physics(1.0 / 60.0);
            buf_world.input.begin_frame();
            if buf_world
                .get_entity_data(fid)
                .unwrap()
                .platformer2d
                .unwrap()
                .just_jumped
            {
                saw_buffered_jump = true;
                break;
            }
        }
        assert!(saw_buffered_jump);

        let mut ledge_world = EngineWorld::new();
        let mut plat = EntityData::new_empty(0, "Ledge");
        plat.transform.position = [0.0, 0.0, 0.0];
        plat.collider2d = Some(Collider2D {
            half_extents: [20.0, 10.0],
            is_static: true,
            ..Default::default()
        });
        ledge_world.spawn_from_data(plat);

        let mut hero = EntityData::new_empty(0, "CoyoteHero");
        hero.transform.position = [18.0, 20.0, 0.0];
        hero.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        hero.platformer2d = Some(PlatformerController2D {
            coyote_time: 0.2,
            ..Default::default()
        });
        let hid = ledge_world.spawn_from_data(hero);
        for _ in 0..4 {
            ledge_world.step_physics(1.0 / 60.0);
            ledge_world.input.begin_frame();
        }
        assert!(ledge_world.is_entity_grounded(hid));

        ledge_world.input.set_key_down("d", true);
        for _ in 0..10 {
            ledge_world.step_physics(1.0 / 60.0);
            ledge_world.input.begin_frame();
        }
        assert!(!ledge_world.is_entity_grounded(hid));
        ledge_world.input.set_key_down("d", false);
        ledge_world.input.set_key_down("space", true);
        ledge_world.step_physics(1.0 / 60.0);
        ledge_world.input.begin_frame();
        assert!(ledge_world.get_entity_data(hid).unwrap().platformer2d.unwrap().just_jumped);

        let mut ow_world = EngineWorld::new();
        spawn_floor_2d(&mut ow_world, 100.0, true);
        spawn_floor_2d(&mut ow_world, -100.0, false);
        let mut jumper = EntityData::new_empty(0, "Dropper");
        jumper.transform.position = [0.0, 128.0, 0.0];
        jumper.collider2d = Some(Collider2D {
            half_extents: [10.0, 12.0],
            ..Default::default()
        });
        jumper.platformer2d = Some(PlatformerController2D::default());
        let did = ow_world.spawn_from_data(jumper);
        for _ in 0..6 {
            ow_world.step_physics(1.0 / 60.0);
            ow_world.input.begin_frame();
        }
        assert!(ow_world.is_entity_grounded(did));
        ow_world.input.set_key_down("s", true);
        ow_world.input.set_key_down("space", true);
        for _ in 0..20 {
            ow_world.step_physics(1.0 / 60.0);
            ow_world.input.begin_frame();
            ow_world.input.set_key_down("space", false);
        }
        ow_world.input.set_key_down("s", false);
        assert!(ow_world.get_entity_data(did).unwrap().transform.position[1] < 90.0);
    }

    #[test]
    fn platformer_2d_rides_moving_platform() {
        let mut world = EngineWorld::new();
        let mut plat = EntityData::new_empty(0, "Lift");
        plat.transform.position = [0.0, 0.0, 0.0];
        plat.collider2d = Some(Collider2D {
            half_extents: [60.0, 10.0],
            is_kinematic: true,
            ..Default::default()
        });
        plat.velocity = Some(Velocity {
            linear: [120.0, 0.0, 0.0],
            angular_deg: [0.0; 3],
        });
        world.spawn_from_data(plat);

        let mut hero = EntityData::new_empty(0, "Rider");
        hero.transform.position = [0.0, 22.0, 0.0];
        hero.collider2d = Some(Collider2D {
            half_extents: [10.0, 12.0],
            ..Default::default()
        });
        hero.platformer2d = Some(PlatformerController2D::default());
        let hid = world.spawn_from_data(hero);

        for _ in 0..15 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        let hx = world.get_entity_data(hid).unwrap().transform.position[0];
        assert!(hx > 20.0);
    }

    #[test]
    fn topdown_2d_normalized_diagonal_dash_and_facing_work() {
        let mut world = EngineWorld::new();
        let mut hero = EntityData::new_empty(0, "Scout");
        hero.sprite = Some(Sprite2D::default());
        hero.topdown2d = Some(TopDownController2D {
            move_speed: 200.0,
            acceleration: 5000.0,
            friction: 3000.0,
            dash_enabled: true,
            dash_speed: 500.0,
            dash_duration: 0.15,
            dash_cooldown: 0.5,
            facing_mode: TopDownFacingMode::RotateToMove,
            ..Default::default()
        });
        let id = world.spawn_from_data(hero);

        world.input.set_key_down("d", true);
        world.input.set_key_down("w", true);
        for _ in 0..10 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        let d = world.get_entity_data(id).unwrap();
        let v = d.velocity.unwrap().linear;
        let speed = (v[0] * v[0] + v[1] * v[1]).sqrt();
        assert!((speed - 200.0).abs() < 2.0);
        assert!((d.transform.rotation_deg[2] - 45.0).abs() < 15.0);

        world.input.set_key_down("shift", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        let dash_v = world.get_entity_data(id).unwrap().velocity.unwrap().linear;
        let dash_speed = (dash_v[0] * dash_v[0] + dash_v[1] * dash_v[1]).sqrt();
        assert!((dash_speed - 500.0).abs() < 5.0);
    }

    #[test]
    fn third_person_3d_movement_jump_camera_and_animator_work() {
        let mut world = EngineWorld::new();
        world.view_mode = crate::components::ViewMode::Mode3D;

        let mut cam = EntityData::new_empty(0, "Cam3D");
        cam.transform.position = [0.0, 4.0, 8.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 1.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        let cam_id = world.spawn_from_data(cam);

        let mut floor = EntityData::new_empty(0, "Floor3D");
        floor.transform.position = [0.0, -0.5, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: Shape3D::Box {
                half_extents: [30.0, 0.5, 30.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut player = EntityData::new_empty(0, "Player3D");
        player.transform.position = [0.0, 1.1, 0.0];
        player.animator3d = Some(Animator3D::default());
        player.third_person3d = Some(ThirdPersonController3D {
            move_speed: 6.0,
            sprint_speed: 10.0,
            camera_smooth: 0.0,
            ..Default::default()
        });
        let pid = world.spawn_from_data(player);

        for _ in 0..10 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        assert!(world.is_entity_grounded_3d(pid));

        world.input.set_key_down("w", true);
        for _ in 0..15 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        let d_walk = world.get_entity_data(pid).unwrap();
        assert!(d_walk.transform.position[2] < -0.5);
        assert_eq!(d_walk.animator3d.unwrap().current_clip, "walk");

        world.input.set_key_down("shift", true);
        for _ in 0..12 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        let d_run = world.get_entity_data(pid).unwrap();
        assert_eq!(d_run.animator3d.unwrap().current_clip, "run");

        world.input.set_key_down("space", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        world.input.set_key_down("space", false);
        let d_jump = world.get_entity_data(pid).unwrap();
        assert!(!world.is_entity_grounded_3d(pid));
        assert_eq!(d_jump.animator3d.unwrap().current_clip, "jump");

        let cam_pos = world.get_entity_data(cam_id).unwrap().transform.position;
        assert!(cam_pos[2] > d_jump.transform.position[2]);
    }

    #[test]
    fn third_person_3d_legacy_ron_and_mouse_look_first_person_work() {
        let legacy_ron = r#"(
            move_speed: 4.5,
            camera_follow: true,
            camera_distance: 5.0,
        )"#;
        let parsed: ThirdPersonController3D = ron::from_str(legacy_ron).unwrap();
        assert!((parsed.move_speed - 4.5).abs() < 1e-4);
        assert!(!parsed.mouse_look);
        assert!(parsed.camera_collision);
        assert!((parsed.mouse_sensitivity - 0.18).abs() < 1e-4);

        let mut world = EngineWorld::new();
        world.view_mode = crate::components::ViewMode::Mode3D;

        let mut cam = EntityData::new_empty(0, "Cam3D");
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0, 1.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        let mut feed = EntityData::new_empty(0, "Feed");
        feed.transform.position = [9.0, 3.0, 7.0];
        feed.camera = cam.camera.clone();
        feed.camera.as_mut().unwrap().render_target = Some("rt:screen".into());
        let feed_id = world.spawn_from_data(feed);
        let cam_id = world.spawn_from_data(cam);

        let mut player = EntityData::new_empty(0, "Player3D");
        player.transform.position = [0.0, 1.0, 0.0];
        player.third_person3d = Some(ThirdPersonController3D {
            mouse_look: true,
            mouse_sensitivity: 0.25,
            camera_smooth: 0.0,
            first_person_toggle_action: String::from("v"),
            first_person_eye_height: 1.5,
            ..Default::default()
        });
        let pid = world.spawn_from_data(player);

        world.input.add_mouse_delta(100.0, 40.0);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        let c1 = world.get_entity_data(pid).unwrap().third_person3d.unwrap();
        assert!((c1.current_cam_yaw_deg - 335.0).abs() < 0.1);
        assert!((c1.current_cam_pitch_deg - 26.0).abs() < 0.1);

        world.input.set_key_down("v", true);
        world.step_physics(1.0 / 60.0);
        world.input.begin_frame();
        let c2 = world.get_entity_data(pid).unwrap().third_person3d.unwrap();
        assert!(c2.first_person);
        assert_eq!(world.active_camera_id(), Some(cam_id));
        assert_eq!(world.world_transform(feed_id).position, [9.0, 3.0, 7.0]);
        let cam_pos = world.get_entity_data(cam_id).unwrap().transform.position;
        let player_pos = world.get_entity_data(pid).unwrap().transform.position;
        assert!((cam_pos[1] - (player_pos[1] + 1.5)).abs() < 1e-4);
    }
}
