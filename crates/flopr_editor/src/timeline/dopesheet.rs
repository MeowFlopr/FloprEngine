use crate::locale::tr;
use crate::timeline::TimelineEditorState;
use flopr_timeline::{Interpolation, TrackKind, TrackModifier, TrackValue};

const SIDEBAR_W: f32 = 210.0;
const RULER_H: f32 = 24.0;
const ROW_H: f32 = 24.0;

pub(crate) fn draw_dopesheet(state: &mut TimelineEditorState, ui: &mut egui::Ui) -> bool {
    let mut dirty = false;
    state.warmup_audio_waveforms();
    let avail = ui.available_size();
    let total_h = avail.y.max(140.0);

    egui::ScrollArea::vertical()
        .id_salt("timeline_dopesheet_scroll")
        .max_height(total_h - 32.0)
        .show(ui, |ui| {
            let row_count = state.sequence.tracks.len().max(1);
            let content_h = RULER_H + (row_count as f32) * ROW_H + 8.0;
            let total_w = ui.available_width().max(SIDEBAR_W + 240.0);
            let (full_rect, _) = ui.allocate_exact_size(
                egui::vec2(total_w, content_h),
                egui::Sense::hover(),
            );

            let sidebar_rect = egui::Rect::from_min_size(
                full_rect.min,
                egui::vec2(SIDEBAR_W, content_h),
            );
            let canvas_rect = egui::Rect::from_min_max(
                egui::pos2(full_rect.min.x + SIDEBAR_W, full_rect.min.y),
                full_rect.max,
            );

            let painter = ui.painter().clone();
            painter.rect_filled(sidebar_rect, 0.0, egui::Color32::from_rgb(24, 27, 34));
            painter.rect_filled(canvas_rect, 0.0, egui::Color32::from_rgb(18, 20, 26));

            let ruler_rect = egui::Rect::from_min_size(
                canvas_rect.min,
                egui::vec2(canvas_rect.width(), RULER_H),
            );
            painter.rect_filled(ruler_rect, 0.0, egui::Color32::from_rgb(28, 32, 40));

            let time_to_x = |t: f32| -> f32 {
                canvas_rect.min.x + 12.0 + (t - state.scroll_sec) * state.zoom_px_per_sec
            };
            let x_to_time = |x: f32| -> f32 {
                ((x - canvas_rect.min.x - 12.0) / state.zoom_px_per_sec + state.scroll_sec)
                    .clamp(0.0, state.sequence.duration)
            };

            // Ruler scrubbing interaction
            let ruler_resp = ui.interact(
                ruler_rect,
                ui.make_persistent_id("timeline_ruler_scrub"),
                egui::Sense::click_and_drag(),
            );
            if ruler_resp.clicked() || ruler_resp.dragged() {
                if let Some(pos) = ruler_resp.interact_pointer_pos() {
                    state.playhead_sec = x_to_time(pos.x);
                    state.playing = false;
                    dirty = true;
                }
            }

            // Ruler grid ticks
            let step_sec = if state.zoom_px_per_sec >= 140.0 {
                0.25
            } else if state.zoom_px_per_sec >= 70.0 {
                0.5
            } else {
                1.0
            };
            let mut t = 0.0f32;
            while t <= state.sequence.duration + 1e-4 {
                let x = time_to_x(t);
                if x >= canvas_rect.min.x && x <= canvas_rect.max.x {
                    painter.line_segment(
                        [egui::pos2(x, ruler_rect.min.y + 10.0), egui::pos2(x, canvas_rect.max.y)],
                        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
                    );
                    painter.text(
                        egui::pos2(x + 3.0, ruler_rect.min.y + 4.0),
                        egui::Align2::LEFT_TOP,
                        format!("{t:.2}s"),
                        egui::FontId::proportional(10.0),
                        egui::Color32::from_rgb(165, 175, 195),
                    );
                }
                t += step_sec;
            }

            // Markers on ruler
            for m in &state.sequence.markers {
                let x = time_to_x(m.time);
                if x >= canvas_rect.min.x && x <= canvas_rect.max.x {
                    let col = egui::Color32::from_rgb(
                        (m.color[0] * 255.0) as u8,
                        (m.color[1] * 255.0) as u8,
                        (m.color[2] * 255.0) as u8,
                    );
                    painter.circle_filled(egui::pos2(x, ruler_rect.max.y - 5.0), 4.0, col);
                    painter.text(
                        egui::pos2(x + 6.0, ruler_rect.max.y - 12.0),
                        egui::Align2::LEFT_TOP,
                        &m.label,
                        egui::FontId::proportional(9.5),
                        col,
                    );
                }
            }

            // Track lanes
            let mut remove_track_idx: Option<usize> = None;
            let track_len = state.sequence.tracks.len();
            for track_idx in 0..track_len {
                let y = canvas_rect.min.y + RULER_H + (track_idx as f32) * ROW_H;
                let row_bg = if state.selected_track == Some(track_idx) {
                    egui::Color32::from_rgb(36, 46, 62)
                } else if track_idx % 2 == 0 {
                    egui::Color32::from_rgb(22, 25, 32)
                } else {
                    egui::Color32::from_rgb(25, 28, 36)
                };
                let lane_rect = egui::Rect::from_min_size(
                    egui::pos2(canvas_rect.min.x, y),
                    egui::vec2(canvas_rect.width(), ROW_H),
                );
                let side_row_rect = egui::Rect::from_min_size(
                    egui::pos2(sidebar_rect.min.x, y),
                    egui::vec2(SIDEBAR_W, ROW_H),
                );
                painter.rect_filled(lane_rect, 0.0, row_bg);
                painter.rect_filled(side_row_rect, 0.0, row_bg);

                // Sidebar controls via child UI
                let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(side_row_rect));
                child_ui.horizontal(|ui| {
                    let trk = &mut state.sequence.tracks[track_idx];
                    ui.checkbox(&mut trk.enabled, "");
                    let mute_btn = ui.selectable_label(trk.muted, "M");
                    if mute_btn.clicked() {
                        trk.muted = !trk.muted;
                    }
                    let sel = state.selected_track == Some(track_idx);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(&trk.name)
                                    .size(11.5)
                                    .color(if sel { egui::Color32::WHITE } else { egui::Color32::LIGHT_GRAY }),
                            )
                            .frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        state.selected_track = Some(track_idx);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("x").clicked() {
                            remove_track_idx = Some(track_idx);
                        }
                    });
                });

                // Draw lane content
                let cy = y + ROW_H * 0.5;
                match &mut state.sequence.tracks[track_idx].kind {
                    TrackKind::Property { keyframes, .. } => {
                        let mut needs_sort = false;
                        for (kf_idx, kf) in keyframes.iter_mut().enumerate() {
                            let kx = time_to_x(kf.time);
                            if kx < canvas_rect.min.x - 10.0 || kx > canvas_rect.max.x + 10.0 {
                                continue;
                            }
                            let center = egui::pos2(kx, cy);
                            let is_sel = state.selected_keyframe == Some((track_idx, kf_idx));
                            let col = if is_sel {
                                egui::Color32::from_rgb(255, 200, 75)
                            } else {
                                egui::Color32::from_rgb(95, 195, 255)
                            };
                            let pts = vec![
                                egui::pos2(center.x, center.y - 5.5),
                                egui::pos2(center.x + 5.5, center.y),
                                egui::pos2(center.x, center.y + 5.5),
                                egui::pos2(center.x - 5.5, center.y),
                            ];
                            painter.add(egui::Shape::convex_polygon(
                                pts,
                                col,
                                egui::Stroke::new(1.0, egui::Color32::BLACK),
                            ));

                            let hit = egui::Rect::from_center_size(center, egui::vec2(12.0, 14.0));
                            let resp = ui.interact(
                                hit,
                                ui.make_persistent_id(("kf_diamond", track_idx, kf_idx)),
                                egui::Sense::click_and_drag(),
                            );
                            if resp.clicked() || resp.drag_started() {
                                state.selected_track = Some(track_idx);
                                state.selected_keyframe = Some((track_idx, kf_idx));
                            }
                            if resp.dragged() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    kf.time = x_to_time(pos.x);
                                    needs_sort = true;
                                    dirty = true;
                                }
                            }
                        }
                        if needs_sort {
                            keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
                        }
                    }
                    TrackKind::CameraCut { clips } => {
                        for clip in clips.iter() {
                            let x0 = time_to_x(clip.start).max(canvas_rect.min.x);
                            let x1 = time_to_x(clip.end).min(canvas_rect.max.x);
                            if x1 > x0 + 2.0 {
                                let bar = egui::Rect::from_min_max(
                                    egui::pos2(x0, y + 3.0),
                                    egui::pos2(x1, y + ROW_H - 3.0),
                                );
                                painter.rect_filled(bar, 3.0, egui::Color32::from_rgb(135, 88, 195));
                                painter.text(
                                    egui::pos2(x0 + 5.0, cy),
                                    egui::Align2::LEFT_CENTER,
                                    &clip.camera,
                                    egui::FontId::proportional(10.5),
                                    egui::Color32::WHITE,
                                );
                            }
                        }
                    }
                    TrackKind::SplineCamera { camera, pos_keys, .. } => {
                        if let (Some(first), Some(last)) = (pos_keys.first(), pos_keys.last()) {
                            let x0 = time_to_x(first.time).max(canvas_rect.min.x);
                            let x1 = time_to_x(last.time).min(canvas_rect.max.x);
                            if x1 > x0 + 2.0 {
                                let bar = egui::Rect::from_min_max(
                                    egui::pos2(x0, y + 3.0),
                                    egui::pos2(x1, y + ROW_H - 3.0),
                                );
                                painter.rect_filled(bar, 3.0, egui::Color32::from_rgb(66, 148, 165));
                                painter.text(
                                    egui::pos2(x0 + 5.0, cy),
                                    egui::Align2::LEFT_CENTER,
                                    format!("Spline: {camera}"),
                                    egui::FontId::proportional(10.5),
                                    egui::Color32::WHITE,
                                );
                            }
                        }
                    }
                    TrackKind::SkeletalClip { clips, .. } => {
                        for clip in clips.iter() {
                            let x0 = time_to_x(clip.start).max(canvas_rect.min.x);
                            let x1 = time_to_x(clip.end).min(canvas_rect.max.x);
                            if x1 > x0 + 2.0 {
                                let bar = egui::Rect::from_min_max(
                                    egui::pos2(x0, y + 3.0),
                                    egui::pos2(x1, y + ROW_H - 3.0),
                                );
                                painter.rect_filled(bar, 3.0, egui::Color32::from_rgb(180, 120, 56));
                                painter.text(
                                    egui::pos2(x0 + 5.0, cy),
                                    egui::Align2::LEFT_CENTER,
                                    &clip.clip_name,
                                    egui::FontId::proportional(10.5),
                                    egui::Color32::WHITE,
                                );
                            }
                        }
                    }
                    TrackKind::Audio { clips } => {
                        for clip in clips.iter() {
                            let c_end = clip.start + clip.duration.unwrap_or(state.sequence.duration);
                            let x0 = time_to_x(clip.start).max(canvas_rect.min.x);
                            let x1 = time_to_x(c_end).min(canvas_rect.max.x);
                            if x1 > x0 + 2.0 {
                                let bar = egui::Rect::from_min_max(
                                    egui::pos2(x0, y + 2.0),
                                    egui::pos2(x1, y + ROW_H - 2.0),
                                );
                                painter.rect_filled(bar, 3.0, egui::Color32::from_rgb(44, 118, 88));
                                if let Some(peaks) = state.audio_waveforms.get(&clip.path) {
                                    let n = peaks.len().max(1);
                                    for (pi, &pk) in peaks.iter().enumerate() {
                                        let px = x0 + (pi as f32 / n as f32) * (x1 - x0);
                                        let h = (pk * (ROW_H * 0.42)).max(1.0);
                                        painter.line_segment(
                                            [egui::pos2(px, cy - h), egui::pos2(px, cy + h)],
                                            egui::Stroke::new(1.0, egui::Color32::from_rgb(130, 235, 180)),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    TrackKind::SubSequence { path, start, duration, .. } => {
                        let x0 = time_to_x(*start).max(canvas_rect.min.x);
                        let x1 = time_to_x(*start + duration.unwrap_or(state.sequence.duration))
                            .min(canvas_rect.max.x);
                        if x1 > x0 + 2.0 {
                            let bar = egui::Rect::from_min_max(
                                egui::pos2(x0, y + 3.0),
                                egui::pos2(x1, y + ROW_H - 3.0),
                            );
                            painter.rect_filled(bar, 3.0, egui::Color32::from_rgb(95, 105, 145));
                            painter.text(
                                egui::pos2(x0 + 5.0, cy),
                                egui::Align2::LEFT_CENTER,
                                path,
                                egui::FontId::proportional(10.5),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                }
            }

            if let Some(rm) = remove_track_idx {
                state.sequence.tracks.remove(rm);
                state.selected_track = None;
                state.selected_keyframe = None;
                dirty = true;
            }

            // Red playhead line
            let px = time_to_x(state.playhead_sec);
            if px >= canvas_rect.min.x && px <= canvas_rect.max.x {
                painter.line_segment(
                    [egui::pos2(px, canvas_rect.min.y), egui::pos2(px, canvas_rect.max.y)],
                    egui::Stroke::new(1.5, egui::Color32::from_rgb(240, 82, 82)),
                );
                let head = vec![
                    egui::pos2(px - 5.0, canvas_rect.min.y),
                    egui::pos2(px + 5.0, canvas_rect.min.y),
                    egui::pos2(px, canvas_rect.min.y + 9.0),
                ];
                painter.add(egui::Shape::convex_polygon(
                    head,
                    egui::Color32::from_rgb(240, 82, 82),
                    egui::Stroke::NONE,
                ));
            }
        });

    // Selected keyframe quick editor strip
    if let Some((ti, ki)) = state.selected_keyframe
        && let Some(trk) = state.sequence.tracks.get_mut(ti)
        && let TrackKind::Property { keyframes, modifiers, .. } = &mut trk.kind
        && ki < keyframes.len()
    {
        let mut del_kf = false;
        ui.horizontal(|ui| {
            ui.weak(tr("Keyframe:"));
            let kf = &mut keyframes[ki];
            dirty |= ui
                .add(
                    egui::DragValue::new(&mut kf.time)
                        .range(0.0..=state.sequence.duration)
                        .speed(0.02)
                        .prefix("t="),
                )
                .changed();

            let interp_lbl = match kf.interp {
                Interpolation::Step => "Step",
                Interpolation::Linear => "Linear",
                Interpolation::CubicBezier { .. } => "Bezier",
                Interpolation::Spring { .. } => "Spring",
                Interpolation::CatmullRom => "CatmullRom",
            };
            egui::ComboBox::from_id_salt("kf_interp_combo")
                .selected_text(interp_lbl)
                .width(90.0)
                .show_ui(ui, |ui| {
                    for (name, val) in [
                        ("Linear", Interpolation::Linear),
                        ("Step", Interpolation::Step),
                        ("Ease", Interpolation::ease()),
                        ("Ease Out", Interpolation::ease_out()),
                        ("Ease In-Out", Interpolation::ease_in_out()),
                        ("Overshoot", Interpolation::overshoot()),
                        ("Spring", Interpolation::Spring { stiffness: 140.0, damping: 14.0 }),
                        ("Catmull-Rom", Interpolation::CatmullRom),
                    ] {
                        if ui.selectable_label(false, name).clicked() {
                            kf.interp = val;
                            dirty = true;
                        }
                    }
                });

            match &mut kf.value {
                TrackValue::Scalar(s) => {
                    dirty |= ui.add(egui::DragValue::new(s).speed(0.02)).changed();
                }
                TrackValue::Vec2(v) => {
                    dirty |= ui.add(egui::DragValue::new(&mut v[0]).speed(0.05).prefix("X:")).changed();
                    dirty |= ui.add(egui::DragValue::new(&mut v[1]).speed(0.05).prefix("Y:")).changed();
                }
                TrackValue::Vec3(v) => {
                    dirty |= ui.add(egui::DragValue::new(&mut v[0]).speed(0.05).prefix("X:")).changed();
                    dirty |= ui.add(egui::DragValue::new(&mut v[1]).speed(0.05).prefix("Y:")).changed();
                    dirty |= ui.add(egui::DragValue::new(&mut v[2]).speed(0.05).prefix("Z:")).changed();
                }
                TrackValue::Color(c) => {
                    dirty |= ui.color_edit_button_rgba_unmultiplied(c).changed();
                }
                TrackValue::Bool(b) => {
                    dirty |= ui.checkbox(b, "").changed();
                }
                TrackValue::String(txt) => {
                    dirty |= ui.add(egui::TextEdit::singleline(txt).desired_width(110.0)).changed();
                }
            }

            if ui.small_button("+ Wiggle").clicked() {
                modifiers.push(TrackModifier::Wiggle {
                    frequency: 2.0,
                    amplitude: 0.2,
                    seed: 7,
                });
                dirty = true;
            }
            if ui.small_button(tr("Delete")).clicked() {
                del_kf = true;
            }
        });
        if del_kf && keyframes.len() > 1 {
            keyframes.remove(ki);
            state.selected_keyframe = None;
            dirty = true;
        }
    }

    dirty
}
