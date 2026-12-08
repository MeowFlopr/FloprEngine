fn on_start() {
    fade_in(0.45);
    quest_start("restore_relays");
    interact_bind_ui("PromptLabel");
    let p = get_position_3d();
    set_state("prev_x", p.x);
    set_state("prev_z", p.z);
    set_state("clip", "idle");
    set_state("step_cd", 0.0);
    set_state("won", false);
    set_global("relays_active", 0);
    set_ui_text("RelayCountLabel", "0 / 4 RELAYS");
    set_ui_progress("RelayProgressBar", 0.0, 4.0);
    set_ui_group_visible("RelayHudPanel", true);
    set_ui_group_visible("ControlsPanel", true);
    set_ui_group_visible("PromptPanel", false);
    set_ui_group_visible("VictoryPanel", false);
}

fn on_update(dt) {
    if is_action_just_pressed("reset") && !is_transitioning() {
        transition_to_scene("scenes/main.ron", 0.35, 0.08, 0.11, 0.15);
        return;
    }

    let won = get_state_or("won", false);
    set_ui_group_visible("PromptPanel", !won && get_active_interactable() != ());

    let cs = get_controller_state();
    let grounded = cs["grounded"] == true;
    if cs["just_landed"] == true {
        play_sfx("assets/audio/step_stone.wav", 0.35);
    } else if cs["just_jumped"] == true {
        play_sfx("assets/audio/jump_3d.wav", 0.5);
    }

    let p = get_position_3d();
    let dx = p.x - get_state_or("prev_x", p.x);
    let dz = p.z - get_state_or("prev_z", p.z);
    set_state("prev_x", p.x);
    set_state("prev_z", p.z);
    let speed_xz = if dt > 0.0001 { (dx * dx + dz * dz).sqrt() / dt } else { 0.0 };

    let next_clip = if !grounded {
        "jump"
    } else if speed_xz > 0.45 {
        "walk"
    } else {
        "idle"
    };
    if next_clip != get_state_or("clip", "idle") {
        set_state("clip", next_clip);
        let mid = find_id("ScoutModel");
        if mid >= 0 {
            crossfade_anim_3d_on(mid, next_clip, 0.14);
        }
    }

    if grounded && speed_xz > 0.45 {
        let scd = get_state_or("step_cd", 0.0) - dt;
        if scd <= 0.0 {
            play_sfx("assets/audio/step_stone.wav", 0.25);
            scd = 0.36;
        }
        set_state("step_cd", scd);
    } else {
        set_state("step_cd", 0.0);
    }

    let yaw_rad = (cs["camera_yaw_deg"] * 1.0) * 0.0174532925;
    set_listener_3d(p.x, p.y + 0.4, p.z, -yaw_rad.sin(), 0.0, -yaw_rad.cos(), 0.0, 1.0, 0.0);
}

fn on_event(name, data) {
    if name != "relay_activate" || get_state_or("won", false) {
        return;
    }
    let idx = data;
    let relay_name = "Relay" + idx;
    let light_name = "RelayLight" + idx;
    let burst_name = "RelayBurst" + idx;
    let pos = find_position(relay_name);
    if pos == () {
        return;
    }

    let count = get_global_or("relays_active", 0) + 1;
    set_global("relays_active", count);
    quest_advance("restore_relays", "activate_relays", 1);
    set_ui_text("RelayCountLabel", count + " / 4 RELAYS");
    set_ui_progress("RelayProgressBar", count * 1.0, 4.0);

    let rid = find_id(relay_name);
    if rid >= 0 { tween_entity(rid, "scale_y", 1.12, 0.25, "ease_out"); }
    let lid = find_id(light_name);
    if lid >= 0 { set_light_intensity_3d_on(lid, 4.2); }
    let bid = find_id(burst_name);
    if bid >= 0 { emit_particles_on(bid, 24); }

    play_sfx_spatial_3d("assets/audio/beacon_activate.wav", 0.75, 1.0, pos.x, pos.y + 1.2, pos.z, 24.0);
    camera_shake(1.8, 0.16);

    if count >= 4 {
        set_state("won", true);
        let arch_lid = find_id("ArchLight");
        if arch_lid >= 0 { set_light_intensity_3d_on(arch_lid, 5.5); }
        let arch_bid = find_id("ArchBurst");
        if arch_bid >= 0 { emit_particles_on(arch_bid, 40); }
        play_sfx("assets/audio/all_complete.wav", 0.75);
        set_ui_group_visible("PromptPanel", false);
        set_ui_group_visible("RelayHudPanel", false);
        set_ui_group_visible("ControlsPanel", false);
        set_ui_group_visible("VictoryPanel", true);
        set_ui_alpha("VictoryPanel", 0.0);
        tween_ui("VictoryPanel", "alpha", 1.0, 0.4, "ease_out");
    }
}
