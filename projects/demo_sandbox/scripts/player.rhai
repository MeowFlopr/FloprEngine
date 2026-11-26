fn on_start() {
    log("Player script initialized");
}

fn on_update(dt) {
    let move_speed = get_param_or("move_speed", 240.0);
    let jump_speed = get_param_or("jump_speed", 480.0);

    let vx = 0.0;
    if is_action_down("move_right") {
        vx += move_speed;
        set_flip_x(false);
    }
    if is_action_down("move_left") {
        vx -= move_speed;
        set_flip_x(true);
    }
    set_vx(vx);

    if is_action_just_pressed("jump") && is_grounded() {
        set_vy(jump_speed);
        play_sfx("assets/audio/jump.wav", 0.5);
        log("Player jumped");
    }
}

fn on_trigger(other) {
    if other.tag == "pickup" {
        let score = get_global_or("score", 0) + 1;
        set_global("score", score);
        set_ui_text("ScoreLabel", "SCORE: " + score);
        play_sfx("assets/audio/pickup.wav", 0.6);
        log("Collected " + other.name + "! Score: " + score);
        despawn_by_id(other.id);
    }
}
