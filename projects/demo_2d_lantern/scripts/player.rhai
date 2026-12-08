fn on_start() {
    fade_in(0.4);
    quest_start("restore_foundry");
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

fn spawn_fx(name, x, y, count) {
    let id = find_id(name);
    if id >= 0 {
        set_entity_pos(id, x, y);
        emit_particles_on(id, count);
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

    let hurt = get_state_or("hurt_timer", 0.0);
    if hurt > 0.0 {
        set_state("hurt_timer", hurt - dt);
    }

    let cs = get_controller_state();
    if cs["just_landed"] == true {
        play_sfx("assets/audio/land.wav", 0.35);
        spawn_fx("DustBurst", get_x(), get_y() - 11.0, 6);
    } else if cs["just_jumped"] == true {
        play_sfx("assets/audio/jump.wav", 0.45);
        spawn_fx("DustBurst", get_x(), get_y() - 10.0, 8);
    }

    if get_y() < -220.0 {
        respawn_player();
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
        quest_advance("restore_foundry", "collect_cells", 1);
        set_ui_text("CellsLabel", "CELLS  " + count + " / " + total);
        set_ui_progress("CellsBar", count * 1.0, total * 1.0);
        play_sfx("assets/audio/pickup.wav", 0.55);
        let p = find_position(other.name);
        if p != () {
            spawn_fx("CellBurst", p.x, p.y, 12);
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
        quest_advance("restore_foundry", "enter_gate", 1);
        play_sfx("assets/audio/gate_open.wav", 0.7);
        set_ui_group_visible("VictoryPanel", true);
        set_ui_alpha("VictoryPanel", 0.0);
        tween_ui("VictoryPanel", "alpha", 1.0, 0.35, "ease_out");
    }
}
