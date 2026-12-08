fn on_event(name, data) {
    if name == "replay_level" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.4, 0.05, 0.06, 0.09);
    } else if name == "back_to_title" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/title.ron", 0.4, 0.05, 0.06, 0.09);
    }
}
