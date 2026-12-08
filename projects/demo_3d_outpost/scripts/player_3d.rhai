fn on_start() {
    fade_in(0.45);
    set_state("cam_yaw", 0.0);
    set_state("char_yaw", 180.0);
    set_state("vy", 0.0);
    set_state("clip", "idle");
    set_state("step_cd", 0.0);
    set_state("won", false);
    set_state("r1", false);
    set_state("r2", false);
    set_state("r3", false);
    set_state("r4", false);

    set_global("relays_active", 0);
    set_ui_text("RelayCountLabel", "0 / 4 RELAYS");
    set_ui_progress("RelayProgressBar", 0.0, 4.0);
    set_ui_group_visible("RelayHudPanel", false);
    set_ui_group_visible("ControlsPanel", false);
    set_ui_group_visible("PromptPanel", false);
    set_ui_group_visible("VictoryPanel", false);
    set_state("hud_shown", false);
    set_state("intro_frames", 1);

    cutscene_clear();
    cutscene_letterbox(0.09, 0.3);
    cutscene_camera_3d(9.0, 6.2, 11.0, 0.0, 1.5, -2.0, 52.0, 0.0);
    cutscene_camera_3d(0.0, 3.6, 12.2, 0.0, 1.2, 3.0, 54.0, 1.7);
    cutscene_letterbox(0.0, 0.35);
    cutscene_play(true);
}

fn try_activate_relay(idx, relay_name, light_name, burst_name) {
    let pos = find_position(relay_name);
    if pos == () {
        return false;
    }
    set_state(idx, true);
    let count = get_global_or("relays_active", 0) + 1;
    set_global("relays_active", count);
    set_ui_text("RelayCountLabel", count + " / 4 RELAYS");
    set_ui_progress("RelayProgressBar", count * 1.0, 4.0);

    let rid = find_id(relay_name);
    if rid >= 0 {
        tween_entity(rid, "scale_y", 1.12, 0.25, "ease_out");
    }
    let lid = find_id(light_name);
    if lid >= 0 {
        set_light_intensity_3d_on(lid, 4.2);
    }
    let bid = find_id(burst_name);
    if bid >= 0 {
        emit_particles_on(bid, 24);
    }
    play_sfx_spatial_3d("assets/audio/beacon_activate.wav", 0.75, 1.0, pos.x, pos.y + 1.2, pos.z, 24.0);
    camera_shake(1.8, 0.16);

    if count >= 4 {
        set_state("won", true);
        let arch_lid = find_id("ArchLight");
        if arch_lid >= 0 {
            set_light_intensity_3d_on(arch_lid, 5.5);
        }
        let arch_bid = find_id("ArchBurst");
        if arch_bid >= 0 {
            emit_particles_on(arch_bid, 40);
        }
        play_sfx("assets/audio/all_complete.wav", 0.75);
        set_ui_group_visible("PromptPanel", false);
        set_ui_group_visible("RelayHudPanel", false);
        set_ui_group_visible("ControlsPanel", false);
        set_ui_group_visible("VictoryPanel", true);
        set_ui_alpha("VictoryPanel", 0.0);
        tween_ui("VictoryPanel", "alpha", 1.0, 0.4, "ease_out");
    }
    true
}

fn on_update(dt) {
    if is_action_just_pressed("reset") && !is_transitioning() {
        transition_to_scene("scenes/main.ron", 0.35, 0.08, 0.11, 0.15);
        return;
    }

    if get_state_or("intro_frames", 0) > 0 {
        set_state("intro_frames", 0);
        return;
    }

    if is_cutscene_active() {
        if is_action_down("move_up")
            || is_action_down("move_down")
            || is_action_down("move_left")
            || is_action_down("move_right")
            || is_action_just_pressed("jump")
            || is_action_just_pressed("action")
        {
            cutscene_skip();
        } else {
            return;
        }
    }

    if !get_state_or("hud_shown", false) {
        set_state("hud_shown", true);
        set_ui_group_visible("RelayHudPanel", true);
        set_ui_group_visible("ControlsPanel", true);
    }

    let won = get_state_or("won", false);
    let cam_yaw = get_state_or("cam_yaw", 0.0);
    if is_action_down("cam_left") {
        cam_yaw += 85.0 * dt;
    }
    if is_action_down("cam_right") {
        cam_yaw -= 85.0 * dt;
    }
    set_state("cam_yaw", cam_yaw);

    let rad = cam_yaw * 0.0174532925;
    let fwd_x = -rad.sin();
    let fwd_z = -rad.cos();
    let right_x = rad.cos();
    let right_z = -rad.sin();

    let mx = 0.0;
    let mz = 0.0;
    if !won {
        if is_action_down("move_up") {
            mx += fwd_x;
            mz += fwd_z;
        }
        if is_action_down("move_down") {
            mx -= fwd_x;
            mz -= fwd_z;
        }
        if is_action_down("move_right") {
            mx += right_x;
            mz += right_z;
        }
        if is_action_down("move_left") {
            mx -= right_x;
            mz -= right_z;
        }
    }

    let mlen = (mx * mx + mz * mz).sqrt();
    let move_speed = 5.4;
    let vx = 0.0;
    let vz = 0.0;
    if mlen > 0.01 {
        let nx = mx / mlen;
        let nz = mz / mlen;
        vx = nx * move_speed;
        vz = nz * move_speed;
        let a = clamp(nz, -1.0, 1.0).acos() * 57.2957795;
        let target_yaw = if nx < 0.0 { -a } else { a };
        let next_yaw = angle_lerp_deg(get_state_or("char_yaw", 180.0), target_yaw, (dt * 12.0).min(1.0));
        set_state("char_yaw", next_yaw);
        set_rotation_3d(0.0, next_yaw, 0.0);
    }

    let grounded = is_grounded_3d();
    let vy = get_state_or("vy", 0.0);
    if grounded {
        if vy < -1.0 {
            play_sfx("assets/audio/step_stone.wav", 0.35);
        }
        vy = -1.5;
        if !won && is_action_just_pressed("jump") {
            vy = 9.2;
            play_sfx("assets/audio/jump_3d.wav", 0.5);
        }
    } else {
        vy = (vy - 22.0 * dt).max(-25.0);
    }
    set_state("vy", vy);

    move_character_3d(vx, vy, vz);

    let next_clip = "idle";
    if !grounded {
        next_clip = "jump";
    } else if mlen > 0.01 {
        next_clip = "walk";
    }
    if next_clip != get_state_or("clip", "idle") {
        set_state("clip", next_clip);
        let mid = find_id("ScoutModel");
        if mid >= 0 {
            crossfade_anim_3d_on(mid, next_clip, 0.14);
        }
    }

    if grounded && mlen > 0.01 {
        let scd = get_state_or("step_cd", 0.0) - dt;
        if scd <= 0.0 {
            play_sfx("assets/audio/step_stone.wav", 0.25);
            scd = 0.36;
        }
        set_state("step_cd", scd);
    } else {
        set_state("step_cd", 0.0);
    }

    let p = get_position_3d();
    let eye_x = p.x - fwd_x * 6.8;
    let eye_y = p.y + 2.5;
    let eye_z = p.z - fwd_z * 6.8;
    set_camera_3d_pose(eye_x, eye_y, eye_z, p.x, p.y + 0.4, p.z, 54.0);
    set_listener_3d(p.x, p.y + 0.4, p.z, fwd_x, 0.0, fwd_z, 0.0, 1.0, 0.0);

    if won {
        return;
    }

    let relays = [
        ["r1", "Relay1", "RelayLight1", "RelayBurst1"],
        ["r2", "Relay2", "RelayLight2", "RelayBurst2"],
        ["r3", "Relay3", "RelayLight3", "RelayBurst3"],
        ["r4", "Relay4", "RelayLight4", "RelayBurst4"]
    ];
    let nearest_idx = -1;
    let nearest_dist = 3.2;
    let nearest_pos = ();
    let i = 0;
    while i < 4 {
        let flag = relays[i][0];
        if !get_state_or(flag, false) {
            let rp = find_position(relays[i][1]);
            if rp != () {
                let dx = rp.x - p.x;
                let dy = (rp.y + 0.6) - p.y;
                let dz = rp.z - p.z;
                let d = (dx * dx + dy * dy + dz * dz).sqrt();
                if d < nearest_dist {
                    nearest_dist = d;
                    nearest_idx = i;
                    nearest_pos = rp;
                }
            }
        }
        i += 1;
    }

    if nearest_idx >= 0 && nearest_pos != () {
        let scr = world_to_screen_3d(nearest_pos.x, nearest_pos.y + 1.9, nearest_pos.z);
        if scr.visible {
            let rx = scr.x / viewport_width().max(1.0) * 1280.0 - 110.0;
            let ry = scr.y / viewport_height().max(1.0) * 720.0 - 20.0;
            set_ui_offset("PromptPanel", clamp(rx, 24.0, 1036.0), clamp(ry, 24.0, 620.0));
            set_ui_group_visible("PromptPanel", true);
        } else {
            set_ui_group_visible("PromptPanel", false);
        }
        if is_action_just_pressed("action") {
            let r = relays[nearest_idx];
            try_activate_relay(r[0], r[1], r[2], r[3]);
        };
    } else {
        set_ui_group_visible("PromptPanel", false);
    }
    return;
}
