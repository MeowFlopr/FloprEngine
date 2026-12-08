fn on_start() {
    set_state("t", 0.0);
    set_state("dir", 1.0);
    set_state("by", get_y());
    set_state("init", true);
}

fn on_update(dt) {
    let by = get_state_or("by", 0.0);
    let t = get_state_or("t", 0.0);
    let dir = get_state_or("dir", 1.0);
    if !get_state_or("init", false) {
        by = get_y();
        t = 0.0;
        dir = 1.0;
        set_state("by", by);
        set_state("init", true);
    }
    let min_x = get_param_or("min_x", -40.0) * 1.0;
    let max_x = get_param_or("max_x", 90.0) * 1.0;
    let speed = get_param_or("speed", 64.0) * 1.0;
    t += dt * 4.5;
    let nx = get_x() + dir * speed * dt;
    if nx >= max_x {
        nx = max_x;
        dir = -1.0;
    } else if nx <= min_x {
        nx = min_x;
        dir = 1.0;
    }
    set_state("t", t);
    set_state("dir", dir);
    set_flip_x(dir < 0.0);
    let ny = by + t.sin() * 3.5;
    set_position_2d(nx, ny);
}
