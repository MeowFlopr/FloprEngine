fn on_start() {
    fade_in(0.45);
    play_music("assets/audio/foundry_theme.wav", 0.35, true);
    set_ui_alpha("TitleGroup", 0.0);
    tween_ui("TitleGroup", "alpha", 1.0, 0.55, "ease_out");
    set_ui_offset("TitleGroup", 0.0, -56.0);
    tween_ui("TitleGroup", "offset_y", -36.0, 0.55, "ease_out");
}

fn on_update(dt) {
    if !is_transitioning() && (is_action_just_pressed("action") || is_action_just_pressed("jump")) {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.45, 0.05, 0.06, 0.09);
    }
}

fn on_event(name, data) {
    if name == "start_game" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.45, 0.05, 0.06, 0.09);
    }
}
