fn on_start() {
    set_state("t", 0.0);
}

fn on_update(dt) {
    let bx = get_param_or("base_x", 256.0) * 1.0;
    let by = get_param_or("base_y", -40.0) * 1.0;
    let speed = get_param_or("speed", 1.4) * 1.0;
    let range = get_param_or("range", 32.0) * 1.0;
    let axis = get_param_or("axis", "x");
    let t = get_state_or("t", 0.0) + dt * speed;
    set_state("t", t);
    let offset = t.sin() * range;
    if axis == "x" {
        let nx = bx + offset;
        set_position_2d(nx, by);
    } else {
        let ny = by + offset;
        set_position_2d(bx, ny);
    }
}
