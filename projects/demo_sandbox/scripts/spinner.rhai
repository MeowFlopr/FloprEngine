fn on_update(dt) {
    let rz = get_rot_z() + 65.0 * dt;
    let ry = get_rot_y() + 45.0 * dt;
    set_rotation(0.0, ry, rz);
}
