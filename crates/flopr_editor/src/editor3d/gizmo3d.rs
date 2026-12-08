use crate::editor3d::{Gizmo3DAxis, Gizmo3DDrag, screen_pos_to_ray_3d, world_to_screen_3d};
use crate::{EditorApp, SceneTool};
use egui::{Color32, Vec2};
use flopr_core::{Ray3D, transform_right, transform_up};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::TAU;

fn closest_t_on_axis(axis_origin: Vec3, axis_dir: Vec3, ray: Ray3D) -> f32 {
    let ro = Vec3::from_array(ray.origin);
    let rd = Vec3::from_array(ray.dir).normalize_or_zero();
    let w0 = axis_origin - ro;
    let a = axis_dir.dot(axis_dir);
    let b = axis_dir.dot(rd);
    let c = rd.dot(rd);
    let d = axis_dir.dot(w0);
    let e = rd.dot(w0);
    let denom = a * c - b * b;
    if denom.abs() < 1e-6 {
        0.0
    } else {
        (b * e - c * d) / denom
    }
}

fn intersect_plane(plane_origin: Vec3, plane_normal: Vec3, ray: Ray3D) -> Option<Vec3> {
    let ro = Vec3::from_array(ray.origin);
    let rd = Vec3::from_array(ray.dir).normalize_or_zero();
    let denom = rd.dot(plane_normal);
    if denom.abs() < 1e-5 {
        return None;
    }
    let t = (plane_origin - ro).dot(plane_normal) / denom;
    if t > 0.0 { Some(ro + rd * t) } else { None }
}

fn dist_seg(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub(crate) fn handle_gizmo_3d(
    app: &mut EditorApp,
    ui: &egui::Ui,
    response: &egui::Response,
) -> bool {
    let Some(anchor_id) = app
        .selected_id
        .or_else(|| app.selected_ids.iter().next().copied())
    else {
        app.editor_3d.gizmo_drag = None;
        return false;
    };
    let Some(anchor_ent) = app.runtime.world.get_entity_data(anchor_id) else {
        app.editor_3d.gizmo_drag = None;
        return false;
    };
    let wt = app.runtime.world.world_transform(anchor_id);
    let center = Vec3::from_array(wt.position);

    let aspect = app.viewport_size[0].max(1) as f32 / app.viewport_size[1].max(1) as f32;
    let vp = app.editor_3d.view_proj(
        aspect,
        app.cam_3d_target,
        app.cam_3d_yaw,
        app.cam_3d_pitch,
        app.cam_3d_distance,
    );
    let inv_vp = vp.inverse();
    let (eye, fwd, _, _) = app.editor_3d.eye_and_basis(
        app.cam_3d_target,
        app.cam_3d_yaw,
        app.cam_3d_pitch,
        app.cam_3d_distance,
    );
    let rect = response.rect;
    let Some(center_s) = world_to_screen_3d(rect, center, vp) else {
        app.editor_3d.gizmo_drag = None;
        return false;
    };

    let (ax_x, ax_y, ax_z) = if app.editor_3d.local_space {
        let rx = Vec3::from_array(transform_right(&wt)).normalize_or_zero();
        let ry = Vec3::from_array(transform_up(&wt)).normalize_or_zero();
        let rz = rx.cross(ry).normalize_or_zero();
        (rx, ry, rz)
    } else {
        (Vec3::X, Vec3::Y, Vec3::Z)
    };

    let cam_dist = (center - eye).length().max(0.5);
    let world_len = cam_dist * 0.16;
    let painter = ui.painter().with_clip_rect(rect);

    let red = Color32::from_rgb(240, 88, 96);
    let green = Color32::from_rgb(96, 214, 132);
    let blue = Color32::from_rgb(94, 152, 248);
    let yellow = Color32::from_rgb(245, 206, 78);

    let x_tip = world_to_screen_3d(rect, center + ax_x * world_len, vp);
    let y_tip = world_to_screen_3d(rect, center + ax_y * world_len, vp);
    let z_tip = world_to_screen_3d(rect, center + ax_z * world_len, vp);

    let plane_off = world_len * 0.35;
    let p_xy = world_to_screen_3d(rect, center + (ax_x + ax_y) * plane_off, vp);
    let p_xz = world_to_screen_3d(rect, center + (ax_x + ax_z) * plane_off, vp);
    let p_yz = world_to_screen_3d(rect, center + (ax_y + ax_z) * plane_off, vp);

    match app.scene_tool {
        SceneTool::Move | SceneTool::Scale => {
            for (tip, col) in [(x_tip, red), (y_tip, green), (z_tip, blue)] {
                if let Some(t) = tip {
                    painter.line_segment([center_s, t], egui::Stroke::new(2.5, col));
                    if app.scene_tool == SceneTool::Move {
                        painter.circle_filled(t, 5.5, col);
                    } else {
                        painter.rect_filled(egui::Rect::from_center_size(t, Vec2::splat(9.0)), 1.0, col);
                    }
                }
            }
            if app.scene_tool == SceneTool::Move {
                for (pt, col) in [(p_xy, blue), (p_xz, green), (p_yz, red)] {
                    if let Some(p) = pt {
                        painter.rect_filled(
                            egui::Rect::from_center_size(p, Vec2::splat(10.0)),
                            2.0,
                            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140),
                        );
                    }
                }
            } else {
                painter.rect_filled(egui::Rect::from_center_size(center_s, Vec2::splat(11.0)), 2.0, yellow);
            }
        }
        SceneTool::Rotate => {
            let segs = 32;
            for (u, v, col) in [
                (ax_y, ax_z, red),
                (ax_x, ax_z, green),
                (ax_x, ax_y, blue),
            ] {
                let mut prev: Option<egui::Pos2> = None;
                for i in 0..=segs {
                    let ang = (i as f32 / segs as f32) * TAU;
                    let pt = center + (u * ang.cos() + v * ang.sin()) * world_len;
                    let cur = world_to_screen_3d(rect, pt, vp);
                    if let (Some(a), Some(b)) = (prev, cur) {
                        painter.line_segment([a, b], egui::Stroke::new(2.2, col));
                    }
                    prev = cur;
                }
            }
        }
        _ => {}
    }

    let (press, release, pointer, down, shift) = ui.input(|i| {
        let mut pr = None;
        let mut rl = None;
        for ev in &i.raw.events {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } = ev
            {
                if *pressed {
                    pr = Some(*pos);
                    rl = None;
                } else {
                    rl = Some(*pos);
                }
            }
        }
        (
            pr,
            rl,
            i.pointer.interact_pos(),
            i.pointer.primary_down(),
            i.modifiers.shift,
        )
    });

    if let Some(pos) = press
        && !ui.input(|i| i.modifiers.alt)
    {
        let unobscured = ui
            .ctx()
            .layer_id_at(pos)
            .is_none_or(|l| l == response.layer_id);
        if response.interact_rect.contains(pos) && unobscured {
            let ray = screen_pos_to_ray_3d(rect, pos, app.viewport_size, inv_vp);
            match app.scene_tool {
                SceneTool::Move => {
                    let mut chosen: Option<(Gizmo3DAxis, Vec3, Vec3)> = None;
                    for (ax, pt, nrm) in [
                        (Gizmo3DAxis::PlaneXY, p_xy, ax_z),
                        (Gizmo3DAxis::PlaneXZ, p_xz, ax_y),
                        (Gizmo3DAxis::PlaneYZ, p_yz, ax_x),
                    ] {
                        if let Some(p) = pt
                            && pos.distance(p) <= 10.0
                        {
                            chosen = Some((ax, Vec3::ZERO, nrm));
                            break;
                        }
                    }
                    if chosen.is_none() {
                        for (ax, tip, dir) in [
                            (Gizmo3DAxis::X, x_tip, ax_x),
                            (Gizmo3DAxis::Y, y_tip, ax_y),
                            (Gizmo3DAxis::Z, z_tip, ax_z),
                        ] {
                            if let Some(t) = tip
                                && (pos.distance(t) <= 12.0 || dist_seg(pos, center_s, t) <= 7.5)
                            {
                                chosen = Some((ax, dir, fwd));
                                break;
                            }
                        }
                    }
                    if let Some((axis, dir_world, plane_normal)) = chosen {
                        let start_hit = match axis {
                            Gizmo3DAxis::PlaneXY | Gizmo3DAxis::PlaneXZ | Gizmo3DAxis::PlaneYZ => {
                                intersect_plane(center, plane_normal, ray).unwrap_or(center)
                            }
                            _ => center + dir_world * closest_t_on_axis(center, dir_world, ray),
                        };
                        let entries = selected_positions(app);
                        app.editor_3d.gizmo_drag = Some(Gizmo3DDrag::MoveAxis {
                            axis,
                            origin_world: center,
                            dir_world,
                            plane_normal,
                            start_hit,
                            entries,
                            pushed_undo: false,
                        });
                    }
                }
                SceneTool::Rotate => {
                    let segs = 32;
                    let mut best: Option<(f32, Gizmo3DAxis, Vec3)> = None;
                    for (ax, u, v, nrm) in [
                        (Gizmo3DAxis::X, ax_y, ax_z, ax_x),
                        (Gizmo3DAxis::Y, ax_x, ax_z, ax_y),
                        (Gizmo3DAxis::Z, ax_x, ax_y, ax_z),
                    ] {
                        let mut prev: Option<egui::Pos2> = None;
                        let mut min_d = f32::INFINITY;
                        for i in 0..=segs {
                            let ang = (i as f32 / segs as f32) * TAU;
                            let cur = world_to_screen_3d(
                                rect,
                                center + (u * ang.cos() + v * ang.sin()) * world_len,
                                vp,
                            );
                            if let (Some(a), Some(b)) = (prev, cur) {
                                min_d = min_d.min(dist_seg(pos, a, b));
                            }
                            prev = cur;
                        }
                        if min_d <= 10.0 && best.is_none_or(|(bd, _, _)| min_d < bd) {
                            best = Some((min_d, ax, nrm));
                        }
                    }
                    if let Some((_, axis, axis_world)) = best {
                        let start_hit = intersect_plane(center, axis_world, ray)
                            .unwrap_or(center + Vec3::X);
                        let start_vec = (start_hit - center).normalize_or_zero();
                        let entries = selected_rotations(app);
                        app.editor_3d.gizmo_drag = Some(Gizmo3DDrag::RotateAxis {
                            axis,
                            axis_world,
                            center,
                            start_vec,
                            entries,
                            pushed_undo: false,
                        });
                    }
                }
                SceneTool::Scale => {
                    let mut chosen: Option<(Gizmo3DAxis, Vec3)> = None;
                    for (ax, tip, dir) in [
                        (Gizmo3DAxis::X, x_tip, ax_x),
                        (Gizmo3DAxis::Y, y_tip, ax_y),
                        (Gizmo3DAxis::Z, z_tip, ax_z),
                    ] {
                        if let Some(t) = tip
                            && (pos.distance(t) <= 12.0 || dist_seg(pos, center_s, t) <= 7.5)
                        {
                            chosen = Some((ax, dir));
                            break;
                        }
                    }
                    if chosen.is_none() && pos.distance(center_s) <= 12.0 {
                        chosen = Some((Gizmo3DAxis::Uniform, Vec3::ZERO));
                    }
                    if let Some((axis, dir_world)) = chosen {
                        let start_t = if axis == Gizmo3DAxis::Uniform {
                            1.0
                        } else {
                            closest_t_on_axis(center, dir_world, ray)
                        };
                        let entries = selected_scales(app);
                        app.editor_3d.gizmo_drag = Some(Gizmo3DDrag::ScaleAxis {
                            axis,
                            origin_world: center,
                            dir_world,
                            start_t,
                            start_screen_x: pos.x,
                            entries,
                            pushed_undo: false,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    if app.editor_3d.gizmo_drag.is_some() {
        let mut commit_undo = false;
        if let Some(pos) = pointer
            && down
            && let Some(ref drag) = app.editor_3d.gizmo_drag
        {
            let ray = screen_pos_to_ray_3d(rect, pos, app.viewport_size, inv_vp);
            let snap = app.editor_3d.snap_enabled || shift;
            match drag {
                Gizmo3DDrag::MoveAxis {
                    axis,
                    origin_world,
                    dir_world,
                    plane_normal,
                    start_hit,
                    entries,
                    pushed_undo,
                } => {
                    let cur_hit = match axis {
                        Gizmo3DAxis::PlaneXY | Gizmo3DAxis::PlaneXZ | Gizmo3DAxis::PlaneYZ => {
                            intersect_plane(*origin_world, *plane_normal, ray).unwrap_or(*start_hit)
                        }
                        _ => *origin_world + *dir_world * closest_t_on_axis(*origin_world, *dir_world, ray),
                    };
                    let mut delta = cur_hit - *start_hit;
                    if snap {
                        let s = app.editor_3d.snap_move.max(0.05);
                        delta = (delta / s).round() * s;
                    }
                    if delta.length_squared() > 1e-6 && !*pushed_undo {
                        commit_undo = true;
                    }
                    for &(id, start_pos) in entries {
                        if let Some(mut ent) = app.runtime.world.get_entity_data(id) {
                            let new_world = Vec3::from_array(start_pos) + delta;
                            ent.transform.position = world_pos_to_local(app, ent.parent, new_world);
                            let _ = app.runtime.world.update_entity_data(ent);
                            app.scene_dirty = true;
                        }
                    }
                }
                Gizmo3DDrag::RotateAxis {
                    axis,
                    axis_world,
                    center,
                    start_vec,
                    entries,
                    pushed_undo,
                } => {
                    if let Some(cur_hit) = intersect_plane(*center, *axis_world, ray) {
                        let cur_vec = (cur_hit - *center).normalize_or_zero();
                        let cross = start_vec.cross(cur_vec);
                        let sin_a = cross.dot(*axis_world);
                        let cos_a = start_vec.dot(cur_vec);
                        let mut deg = sin_a.atan2(cos_a).to_degrees();
                        if snap {
                            let s = app.editor_3d.snap_rotate_deg.max(1.0);
                            deg = (deg / s).round() * s;
                        }
                        if deg.abs() > 0.05 && !*pushed_undo {
                            commit_undo = true;
                        }
                        let delta_q = Quat::from_axis_angle(*axis_world, deg.to_radians());
                        for &(id, start_rot) in entries {
                            if let Some(mut ent) = app.runtime.world.get_entity_data(id) {
                                let base_q = Quat::from_euler(
                                    glam::EulerRot::XYZ,
                                    start_rot[0].to_radians(),
                                    start_rot[1].to_radians(),
                                    start_rot[2].to_radians(),
                                );
                                let next_q = (delta_q * base_q).normalize();
                                let (rx, ry, rz) = next_q.to_euler(glam::EulerRot::XYZ);
                                ent.transform.rotation_deg = [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()];
                                let _ = app.runtime.world.update_entity_data(ent);
                                app.scene_dirty = true;
                            }
                        }
                        let lbl = match axis {
                            Gizmo3DAxis::X => "X",
                            Gizmo3DAxis::Y => "Y",
                            _ => "Z",
                        };
                        painter.text(
                            center_s + Vec2::new(0.0, -48.0),
                            egui::Align2::CENTER_BOTTOM,
                            format!("{lbl}: {deg:.1} deg"),
                            egui::FontId::monospace(11.0),
                            yellow,
                        );
                    }
                }
                Gizmo3DDrag::ScaleAxis {
                    axis,
                    origin_world,
                    dir_world,
                    start_t,
                    start_screen_x,
                    entries,
                    pushed_undo,
                } => {
                    let ratio = if *axis == Gizmo3DAxis::Uniform {
                        (1.0 + (pos.x - *start_screen_x) * 0.008).max(0.05)
                    } else {
                        let cur_t = closest_t_on_axis(*origin_world, *dir_world, ray);
                        (1.0 + (cur_t - *start_t) / world_len.max(0.2)).max(0.05)
                    };
                    let factor = if snap {
                        let s = app.editor_3d.snap_scale.max(0.02);
                        ((ratio / s).round() * s).max(0.05)
                    } else {
                        ratio
                    };
                    if (factor - 1.0).abs() > 1e-3 && !*pushed_undo {
                        commit_undo = true;
                    }
                    for &(id, start_sc) in entries {
                        if let Some(mut ent) = app.runtime.world.get_entity_data(id) {
                            let mut next = start_sc;
                            match axis {
                                Gizmo3DAxis::X => next[0] *= factor,
                                Gizmo3DAxis::Y => next[1] *= factor,
                                Gizmo3DAxis::Z => next[2] *= factor,
                                _ => {
                                    next[0] *= factor;
                                    next[1] *= factor;
                                    next[2] *= factor;
                                }
                            }
                            ent.transform.scale = next;
                            let _ = app.runtime.world.update_entity_data(ent);
                            app.scene_dirty = true;
                        }
                    }
                }
            }
        }
        if commit_undo {
            app.push_undo();
            if let Some(ref mut drag) = app.editor_3d.gizmo_drag {
                match drag {
                    Gizmo3DDrag::MoveAxis { pushed_undo, .. }
                    | Gizmo3DDrag::RotateAxis { pushed_undo, .. }
                    | Gizmo3DDrag::ScaleAxis { pushed_undo, .. } => *pushed_undo = true,
                }
            }
        }
        if release.is_some() || !down {
            app.editor_3d.gizmo_drag = None;
        }
        let _ = anchor_ent;
        return true;
    }

    false
}

fn selected_ids(app: &EditorApp) -> Vec<u64> {
    let mut ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    if ids.is_empty()
        && let Some(id) = app.selected_id
    {
        ids.push(id);
    }
    ids
}

fn selected_positions(app: &EditorApp) -> Vec<(u64, [f32; 3])> {
    selected_ids(app)
        .into_iter()
        .map(|id| (id, app.runtime.world.world_transform(id).position))
        .collect()
}

fn selected_rotations(app: &EditorApp) -> Vec<(u64, [f32; 3])> {
    selected_ids(app)
        .into_iter()
        .filter_map(|id| {
            app.runtime
                .world
                .get_entity_data(id)
                .map(|e| (id, e.transform.rotation_deg))
        })
        .collect()
}

fn selected_scales(app: &EditorApp) -> Vec<(u64, [f32; 3])> {
    selected_ids(app)
        .into_iter()
        .filter_map(|id| {
            app.runtime
                .world
                .get_entity_data(id)
                .map(|e| (id, e.transform.scale))
        })
        .collect()
}

fn world_pos_to_local(app: &EditorApp, parent: Option<u64>, world_pos: Vec3) -> [f32; 3] {
    if let Some(pid) = parent {
        let pm: Mat4 = app.runtime.world.world_matrix(pid);
        pm.inverse().transform_point3(world_pos).to_array()
    } else {
        world_pos.to_array()
    }
}
