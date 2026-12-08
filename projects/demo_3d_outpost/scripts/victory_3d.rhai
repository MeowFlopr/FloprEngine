fn on_event(name, data) {
    if name == "replay_3d" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/main.ron", 0.45, 0.08, 0.11, 0.15);
    } else if name == "title_3d" && !is_transitioning() {
        play_sfx("assets/audio/ui_click.wav", 0.6);
        transition_to_scene("scenes/title.ron", 0.45, 0.08, 0.11, 0.15);
    }
}
