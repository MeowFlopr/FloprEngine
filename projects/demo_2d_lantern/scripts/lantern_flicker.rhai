fn on_start() {
    set_state("by", get_y());
    set_state("t", get_param_or("phase", 0.0) * 1.0);
    set_state("init", true);
}

fn on_update(dt) {
    let by = get_state_or("by", 0.0);
    let t = get_state_or("t", 0.0);
    if !get_state_or("init", false) {
        by = get_y();
        t = get_param_or("phase", 0.0) * 1.0;
        set_state("by", by);
        set_state("init", true);
    }
    t += dt;
    set_state("t", t);
    let bob = get_param_or("bob", 0.0) * 1.0;
    if bob > 0.0 {
        set_position_2d(get_x(), by + (t * 3.0).sin() * bob);
    }
    let flicker = get_param_or("flicker", 0.0) * 1.0;
    if flicker > 0.0 {
        let base_int = get_param_or("base_intensity", 1.45) * 1.0;
        let radius = get_param_or("radius", 130.0) * 1.0;
        let r = get_param_or("r", 1.0) * 1.0;
        let g = get_param_or("g", 0.68) * 1.0;
        let b = get_param_or("b", 0.32) * 1.0;
        let i = base_int + (t * 7.2).sin() * flicker * 0.6 + (t * 13.7).cos() * flicker * 0.4;
        set_light(r, g, b, i, radius);
    }
}
