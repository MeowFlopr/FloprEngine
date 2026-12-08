fn on_start() {
    set_state("t", get_param_or("phase", 0.0) * 1.0);
}

fn on_update(dt) {
    let t = get_state_or("t", 0.0) + dt;
    set_state("t", t);
    let yaw = (t * 28.0) % 360.0;
    set_rotation_3d(0.0, yaw, 0.0);
}
