use crate::locale::tr;
use crate::timeline::TimelineEditorState;
use flopr_timeline::curve::eval_segment_weight;
use flopr_timeline::{Interpolation, Keyframe, TrackKind, TrackValue};

fn channel_count(val: &TrackValue) -> usize {
    match val {
        TrackValue::Scalar(_) => 1,
        TrackValue::Vec2(_) => 2,
        TrackValue::Vec3(_) => 3,
        TrackValue::Color(_) => 4,
        TrackValue::Bool(_) | TrackValue::String(_) => 0,
    }
}

fn channel_get(val: &TrackValue, ch: usize) -> f32 {
    match val {
        TrackValue::Scalar(s) => *s,
        TrackValue::Vec2(v) => v.get(ch).copied().unwrap_or(0.0),
        TrackValue::Vec3(v) => v.get(ch).copied().unwrap_or(0.0),
        TrackValue::Color(c) => c.get(ch).copied().unwrap_or(1.0),
        TrackValue::Bool(b) => if *b { 1.0 } else { 0.0 },
        TrackValue::String(_) => 0.0,
    }
}

fn channel_set(val: &mut TrackValue, ch: usize, new_v: f32) {
    match val {
        TrackValue::Scalar(s) => *s = new_v,
        TrackValue::Vec2(v) if ch < 2 => v[ch] = new_v,
        TrackValue::Vec3(v) if ch < 3 => v[ch] = new_v,
        TrackValue::Color(c) if ch < 4 => c[ch] = new_v.clamp(0.0, 1.0),
        _ => {}
    }
}

pub(crate) fn draw_graph_editor(state: &mut TimelineEditorState, ui: &mut egui::Ui) -> bool {
    let mut dirty = false;
    let Some(track_idx) = state.selected_track else {
        ui.centered_and_justified(|ui| {
            ui.weak(tr("Select a Property track in Dopesheet to edit its curve."));
        });
        return false;
    };

    let Some(track) = state.sequence.tracks.get_mut(track_idx) else {
        return false;
    };
    let TrackKind::Property { keyframes, .. } = &mut track.kind else {
        ui.centered_and_justified(|ui| {
            ui.weak(tr("Graph Editor supports numeric/vector Property tracks."));
        });
        return false;
    };
    if keyframes.is_empty() || channel_count(&keyframes[0].value) == 0 {
        ui.centered_and_justified(|ui| {
            ui.weak(tr("No numeric keyframes on selected track."));
        });
        return false;
    }

    let ch_total = channel_count(&keyframes[0].value);
    let active_ch = state.graph_channel.min(ch_total - 1);

    ui.horizontal(|ui| {
        ui.label(format!("{}: {}", tr("Curve"), track.name));
        let names = ["X / R", "Y / G", "Z / B", "A"];
        for ch in 0..ch_total {
            if ui.selectable_label(state.graph_channel == ch, names[ch]).clicked() {
                state.graph_channel = ch;
            }
        }
        ui.separator();
        if let Some((_, ki)) = state.selected_keyframe
            && let Some(kf) = keyframes.get_mut(ki)
        {
            for (lbl, interp) in [
                ("Linear", Interpolation::Linear),
                ("Ease", Interpolation::ease()),
                ("EaseOut", Interpolation::ease_out()),
                ("Overshoot", Interpolation::overshoot()),
                ("Spring", Interpolation::Spring { stiffness: 140.0, damping: 14.0 }),
            ] {
                if ui.small_button(lbl).clicked() {
                    kf.interp = interp;
                    dirty = true;
                }
            }
        }
    });

    let avail = ui.available_size();
    let plot_size = egui::vec2(avail.x.max(240.0), (avail.y - 4.0).max(110.0));
    let (rect, _) = ui.allocate_exact_size(plot_size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(16, 18, 24));

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for kf in keyframes.iter() {
        let v = channel_get(&kf.value, active_ch);
        min_y = min_y.min(v);
        max_y = max_y.max(v);
    }
    if (max_y - min_y).abs() < 0.1 {
        min_y -= 1.0;
        max_y += 1.0;
    } else {
        let pad = (max_y - min_y) * 0.25;
        min_y -= pad;
        max_y += pad;
    }

    let dur = state.sequence.duration.max(0.1);
    let to_screen = |t: f32, val: f32| -> egui::Pos2 {
        let nx = (t / dur).clamp(0.0, 1.0);
        let ny = ((val - min_y) / (max_y - min_y)).clamp(-0.2, 1.2);
        egui::pos2(
            rect.min.x + 16.0 + nx * (rect.width() - 32.0),
            rect.max.y - 14.0 - ny * (rect.height() - 28.0),
        )
    };
    let from_screen = |pos: egui::Pos2| -> (f32, f32) {
        let nx = ((pos.x - rect.min.x - 16.0) / (rect.width() - 32.0).max(1.0)).clamp(0.0, 1.0);
        let ny = (rect.max.y - 14.0 - pos.y) / (rect.height() - 28.0).max(1.0);
        (nx * dur, min_y + ny * (max_y - min_y))
    };

    // Grid lines
    for step in 0..=4 {
        let f = step as f32 / 4.0;
        let gy = rect.max.y - 14.0 - f * (rect.height() - 28.0);
        let val = min_y + f * (max_y - min_y);
        painter.line_segment(
            [egui::pos2(rect.min.x, gy), egui::pos2(rect.max.x, gy)],
            egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
        );
        painter.text(
            egui::pos2(rect.min.x + 4.0, gy - 11.0),
            egui::Align2::LEFT_TOP,
            format!("{val:.1}"),
            egui::FontId::proportional(9.5),
            egui::Color32::from_rgb(130, 140, 160),
        );
    }

    // Plot curve segments
    let curve_col = match active_ch {
        0 => egui::Color32::from_rgb(245, 195, 78),
        1 => egui::Color32::from_rgb(95, 215, 140),
        2 => egui::Color32::from_rgb(95, 175, 250),
        _ => egui::Color32::from_rgb(215, 130, 240),
    };
    if keyframes.len() >= 2 {
        for i in 0..(keyframes.len() - 1) {
            let a = &keyframes[i];
            let b = &keyframes[i + 1];
            let va = channel_get(&a.value, active_ch);
            let vb = channel_get(&b.value, active_ch);
            let sub_steps = 20usize;
            let mut pts = Vec::with_capacity(sub_steps + 1);
            for s in 0..=sub_steps {
                let u = s as f32 / sub_steps as f32;
                let t = a.time + (b.time - a.time) * u;
                let w = eval_segment_weight(u, a.interp);
                let val = va + (vb - va) * w;
                pts.push(to_screen(t, val));
            }
            painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, curve_col)));
        }
    }

    // Interactive Cubic Bezier handles on segments
    let handle_col = egui::Color32::from_rgb(80, 225, 225);
    for i in 0..keyframes.len().saturating_sub(1) {
        let t0 = keyframes[i].time;
        let t1 = keyframes[i + 1].time;
        let v0 = channel_get(&keyframes[i].value, active_ch);
        let v1 = channel_get(&keyframes[i + 1].value, active_ch);
        if let Interpolation::CubicBezier {
            out_tangent,
            in_tangent,
        } = &mut keyframes[i].interp
        {
            let p0 = to_screen(t0, v0);
            let p1 = to_screen(t1, v1);
            let h1_pos = to_screen(
                t0 + (t1 - t0) * out_tangent[0],
                v0 + (v1 - v0) * out_tangent[1],
            );
            let h2_pos = to_screen(
                t0 + (t1 - t0) * in_tangent[0],
                v0 + (v1 - v0) * in_tangent[1],
            );

            painter.line_segment([p0, h1_pos], egui::Stroke::new(1.0, handle_col));
            painter.line_segment([p1, h2_pos], egui::Stroke::new(1.0, handle_col));
            painter.circle_filled(h1_pos, 4.5, handle_col);
            painter.circle_filled(h2_pos, 4.5, handle_col);

            let dt = (t1 - t0).max(1e-4);
            let dv = if (v1 - v0).abs() > 1e-4 { v1 - v0 } else { 1.0 };

            let r1 = ui.interact(
                egui::Rect::from_center_size(h1_pos, egui::vec2(12.0, 12.0)),
                ui.make_persistent_id(("bezier_out", track_idx, i)),
                egui::Sense::drag(),
            );
            if r1.dragged()
                && let Some(pos) = r1.interact_pointer_pos()
            {
                let (nt, nv) = from_screen(pos);
                out_tangent[0] = ((nt - t0) / dt).clamp(0.01, 0.99);
                out_tangent[1] = ((nv - v0) / dv).clamp(-1.0, 2.0);
                dirty = true;
            }

            let r2 = ui.interact(
                egui::Rect::from_center_size(h2_pos, egui::vec2(12.0, 12.0)),
                ui.make_persistent_id(("bezier_in", track_idx, i)),
                egui::Sense::drag(),
            );
            if r2.dragged()
                && let Some(pos) = r2.interact_pointer_pos()
            {
                let (nt, nv) = from_screen(pos);
                in_tangent[0] = ((nt - t0) / dt).clamp(0.01, 0.99);
                in_tangent[1] = ((nv - v0) / dv).clamp(-1.0, 2.0);
                dirty = true;
            }
        }
    }

    // Draggable keyframe nodes
    let mut sort_needed = false;
    for (ki, kf) in keyframes.iter_mut().enumerate() {
        let p = to_screen(kf.time, channel_get(&kf.value, active_ch));
        let sel = state.selected_keyframe == Some((track_idx, ki));
        painter.circle_filled(
            p,
            if sel { 5.5 } else { 4.2 },
            if sel { egui::Color32::WHITE } else { curve_col },
        );
        let resp = ui.interact(
            egui::Rect::from_center_size(p, egui::vec2(12.0, 12.0)),
            ui.make_persistent_id(("graph_kf", track_idx, ki)),
            egui::Sense::click_and_drag(),
        );
        if resp.clicked() || resp.drag_started() {
            state.selected_keyframe = Some((track_idx, ki));
        }
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let (nt, nv) = from_screen(pos);
            kf.time = nt;
            channel_set(&mut kf.value, active_ch, nv);
            sort_needed = true;
            dirty = true;
        }
    }
    if sort_needed {
        keyframes.sort_by(|a: &Keyframe<TrackValue>, b| a.time.total_cmp(&b.time));
    }

    // Playhead vertical line
    let px = to_screen(state.playhead_sec, min_y).x;
    painter.line_segment(
        [egui::pos2(px, rect.min.y), egui::pos2(px, rect.max.y)],
        egui::Stroke::new(1.5, egui::Color32::from_rgb(240, 82, 82)),
    );

    dirty
}
