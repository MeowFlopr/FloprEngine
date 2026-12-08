fn on_start() {
    set_state("t", 0.0);
    fade_in(0.5);
    play_music("assets/audio/outpost_theme.wav", 0.35, true);
    set_ui_alpha("TitleGroup", 0.0);
    tween_ui("TitleGroup", "alpha", 1.0, 0.65, "ease_out");
}

fn on_update(dt) {
    let t = get_state_or("t", 0.0) + dt * 0.22;
    set_state("t", t);
    let radius = 12.2;
    let cx = t.sin() * radius;
    let cz = t.cos() * radius + 0.5;
    set_camera_3d_pose(cx, 3.1, cz, 0.0, 1.8, -1.6, 52.0);

    if !is_transitioning() && (is_action_just_pressed("action") || is_action_just_pressed("jump")) {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.5, 0.08, 0.11, 0.15);
    }
}

fn on_event(name, data) {
    if name == "start_explore" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.5, 0.08, 0.11, 0.15);
    }
}
