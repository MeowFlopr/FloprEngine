fn on_start() {
    fade_in(0.4);
    set_state("coyote", 0.0);
    set_state("jump_buf", 0.0);
    set_state("was_grounded", false);
    set_state("hurt_timer", 0.0);
    set_state("won", false);
    set_state("hp", 100.0);
    set_global("cells_collected", 0);
    set_global("cells_total", 5);
    set_global("gate_unlocked", false);
    set_ui_text("CellsLabel", "CELLS  0 / 5");
    set_ui_progress("CellsBar", 0.0, 5.0);
    set_ui_progress("HpBar", 100.0, 100.0);
    set_ui_group_visible("VictoryPanel", false);
}

fn trigger_dust(x, y, count) {
    let burst_id = find_id("DustBurst");
    if burst_id >= 0 {
        set_entity_pos(burst_id, x, y);
        emit_particles_on(burst_id, count);
    }
}

fn trigger_spark(x, y, count) {
    let burst_id = find_id("CellBurst");
    if burst_id >= 0 {
        set_entity_pos(burst_id, x, y);
        emit_particles_on(burst_id, count);
    }
}

fn respawn_player() {
    let hp = (get_state_or("hp", 100.0) - 25.0).max(25.0);
    set_state("hp", hp);
    set_ui_progress("HpBar", hp, 100.0);
    play_sfx("assets/audio/hurt.wav", 0.5);
    camera_shake(4.0, 0.2);
    set_position_2d(-220.0, -24.0);
    set_velocity(0.0, 0.0, 0.0);
    set_state("hurt_timer", 0.8);
}

fn on_update(dt) {
    if is_action_just_pressed("reset") && !is_transitioning() {
        transition_to_scene("scenes/main.ron", 0.3, 0.05, 0.06, 0.09);
        return;
    }

    if get_state_or("won", false) {
        set_vx(0.0);
        return;
    }

    let hurt_timer = get_state_or("hurt_timer", 0.0);
    if hurt_timer > 0.0 {
        set_state("hurt_timer", hurt_timer - dt);
    }

    let move_speed = get_param_or("move_speed", 165.0) * 1.0;
    let jump_speed = get_param_or("jump_speed", 385.0) * 1.0;

    let grounded = is_grounded();
    if grounded && !get_state_or("was_grounded", false) {
        play_sfx("assets/audio/land.wav", 0.35);
        trigger_dust(get_x(), get_y() - 11.0, 6);
    }
    set_state("was_grounded", grounded);

    let coyote = get_state_or("coyote", 0.0);
    if grounded {
        coyote = 0.11;
    } else if coyote > 0.0 {
        coyote -= dt;
    }

    let jump_buf = get_state_or("jump_buf", 0.0);
    if is_action_just_pressed("jump") {
        jump_buf = 0.11;
    } else if jump_buf > 0.0 {
        jump_buf -= dt;
    }

    let dir = 0.0;
    if is_action_down("move_right") {
        dir += 1.0;
        set_flip_x(false);
    }
    if is_action_down("move_left") {
        dir -= 1.0;
        set_flip_x(true);
    }
    set_vx(dir * move_speed);

    if jump_buf > 0.0 && coyote > 0.0 {
        set_vy(jump_speed);
        coyote = 0.0;
        jump_buf = 0.0;
        play_sfx("assets/audio/jump.wav", 0.45);
        trigger_dust(get_x(), get_y() - 10.0, 8);
    }
    set_state("coyote", coyote);
    set_state("jump_buf", jump_buf);

    if is_action_just_released("jump") && get_vy() > 140.0 {
        set_vy(get_vy() * 0.55);
    }

    if get_y() < -220.0 {
        respawn_player();
        return;
    }

    if !grounded {
        if get_vy() >= 0.0 {
            play_anim("jump");
        } else {
            play_anim("fall");
        }
    } else if dir.abs() > 0.1 {
        play_anim("run");
    } else {
        play_anim("idle");
    }
}

fn on_trigger_enter(other) {
    if get_state_or("won", false) {
        return;
    }
    if other.tag == "pickup" {
        let count = get_global_or("cells_collected", 0) + 1;
        let total = get_global_or("cells_total", 5);
        set_global("cells_collected", count);
        set_ui_text("CellsLabel", "CELLS  " + count + " / " + total);
        set_ui_progress("CellsBar", count * 1.0, total * 1.0);
        play_sfx("assets/audio/pickup.wav", 0.55);
        let p = find_position(other.name);
        if p != () {
            trigger_spark(p.x, p.y, 12);
        }
        despawn_by_id(other.id);

        if count >= total {
            set_global("gate_unlocked", true);
            play_sfx("assets/audio/gate_open.wav", 0.65);
            camera_shake(3.5, 0.25);
            let gate_id = find_id("ExitGate");
            if gate_id >= 0 {
                set_entity_frame(gate_id, 1);
                set_entity_light(gate_id, 0.28, 0.88, 0.82, 2.2, 160.0);
            }
            set_ui_text("GoalHint", "FURNACE GATE UNLOCKED");
        }
    } else if other.tag == "hazard" && get_state_or("hurt_timer", 0.0) <= 0.0 {
        respawn_player();
    } else if other.tag == "exit_gate" && get_global_or("gate_unlocked", false) {
        set_state("won", true);
        play_sfx("assets/audio/gate_open.wav", 0.7);
        set_ui_group_visible("HudFrame", false);
        set_ui_group_visible("ControlsBar", false);
        set_ui_group_visible("VictoryPanel", true);
        set_ui_alpha("VictoryPanel", 0.0);
        tween_ui("VictoryPanel", "alpha", 1.0, 0.35, "ease_out");
    }
}
