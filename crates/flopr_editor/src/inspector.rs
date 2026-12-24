use crate::locale::tr;
use crate::icon::{Icon, icon_button};
use crate::{EditorApp, MUTED, ParamKind, editor_panel, heading};
use flopr_core::{
    AnimClip, AnimEvent, AnimKeyframe, AnimTrack, AnimTrackTarget, AnimationPlayer, BlendMode2D,
    Camera, CameraMode, Collider2D, ColliderShape2D, EasingKind, EntityData, KeyframeValue,
    LogLevel, Mesh3D, ParticleEmitter2D, PointLight2D, RigidBody2D, Script, ScriptValue, Shape2D,
    ShapeKind2D, Sprite2D, SpriteAnimClip, SpriteAnimation, TileMap2D, UiAnchor, UiElement, UiKind,
    UiTextAlign, Velocity,
};
use std::collections::BTreeMap;

impl EditorApp {
    pub(crate) fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        let max_width = (ui.available_width() * 0.46).max(252.0);
        let panel = egui::Panel::right("inspector")
            .show_separator_line(false)
            .default_size(322.0)
            .size_range(252.0..=max_width);
        crate::theme::show_dock_panel(panel, editor_panel(), ui, |ui| {
                ui.horizontal(|ui| {
                    Icon::Inspector.show(ui, MUTED);
                    ui.label(heading(tr("Inspector"), 15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(self.selected_id.is_none(), "Scene")
                            .clicked()
                        {
                            self.select_single(None);
                        }
                    });
                });
                ui.separator();

                let Some(sel_id) = self.selected_id else {
                    self.draw_scene_inspector(ui);
                    return;
                };
                let Some(mut data) = self.runtime.world.get_entity_data(sel_id) else {
                    self.draw_scene_inspector(ui);
                    return;
                };

                let (_, script_list, _, texture_list, _) = if data.sprite.is_some()
                    || data.tilemap.is_some()
                    || data.particles.is_some()
                    || data.script.is_some()
                    || data.ui.is_some()
                    || data.material3d.is_some()
                    || data.billboard3d.is_some()
                    || data.particles3d.is_some()
                {
                    self.collect_project_assets()
                } else {
                    Default::default()
                };
                let all_entities = self.runtime.world.list_entities();
                let mut changed = self.draw_inspector_actions(ui, &mut data);
                let mut undo_needed = changed;
                if self.inspector_edit.is_some_and(|id| {
                    !ui.ctx().is_being_dragged(id) && !ui.memory(|memory| memory.has_focus(id))
                }) {
                    self.inspector_edit = None;
                }

                ui.push_id(sel_id, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.runtime.world.playing {
                                ui.disable();
                            }
                            let exp_mode = self.settings.experience_mode;
                            let is_vibe = exp_mode == crate::config::ExperienceMode::VibeCoder;
                            let is_expert = exp_mode == crate::config::ExperienceMode::Expert;
                            let field_width = (ui.available_width() - 59.0).max(0.0);
                            egui::Grid::new("identity")
                                .num_columns(2)
                                .min_col_width(0.0)
                                .show(ui, |ui| {
                                    ui.weak("Name");
                                    let response = ui.add(
                                        egui::TextEdit::singleline(&mut data.name)
                                            .desired_width(field_width),
                                    );
                                    changed |= response.changed();
                                    undo_needed |= self.track_inspector_edit(&response);
                                    ui.end_row();
                                    if !is_vibe {
                                        ui.weak("Tag");
                                        let response = ui.add(
                                            egui::TextEdit::singleline(&mut data.tag)
                                                .desired_width(field_width),
                                        );
                                        changed |= response.changed();
                                        undo_needed |= self.track_inspector_edit(&response);
                                        ui.end_row();
                                        ui.weak(tr("Parent"));
                                        let parent_label = data
                                            .parent
                                            .and_then(|pid| {
                                                all_entities
                                                    .iter()
                                                    .find(|e| e.id == pid)
                                                    .map(|e| format!("{} (#{})", e.name, e.id))
                                            })
                                            .unwrap_or_else(|| String::from("(None)"));
                                        egui::ComboBox::from_id_salt("entity_parent_combo")
                                            .selected_text(parent_label)
                                            .width(field_width)
                                            .show_ui(ui, |ui| {
                                                if ui
                                                    .selectable_label(data.parent.is_none(), "(None)")
                                                    .clicked()
                                                {
                                                    data.parent = None;
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                                let is_group = |entity: &EntityData| {
                                                    entity.tag.eq_ignore_ascii_case("group")
                                                        || entity.tag.eq_ignore_ascii_case("folder")
                                                };
                                                let parents = all_entities
                                                    .iter()
                                                    .filter(|entity| is_group(entity))
                                                    .chain(
                                                        all_entities
                                                            .iter()
                                                            .filter(|entity| !is_group(entity)),
                                                    );
                                                for other in parents {
                                                    if self
                                                        .runtime
                                                        .world
                                                        .would_create_cycle(sel_id, other.id)
                                                    {
                                                        continue;
                                                    }
                                                    let is_selected = data.parent == Some(other.id);
                                                    let label =
                                                        format!("{} (#{})", other.name, other.id);
                                                    let button = if is_group(other) {
                                                        egui::Button::selectable(
                                                            is_selected,
                                                            (Icon::Folder.tinted(MUTED), label),
                                                        )
                                                    } else {
                                                        egui::Button::selectable(is_selected, label)
                                                    };
                                                    if ui.add(button).clicked() {
                                                        data.parent = Some(other.id);
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        ui.end_row();
                                    }
                                });
                            ui.horizontal(|ui| {
                                let active_changed = ui.checkbox(&mut data.active, tr("Active")).changed();
                                let persist_changed = if !is_vibe {
                                    ui.checkbox(&mut data.persistent, "Persistent").changed()
                                } else {
                                    false
                                };
                                changed |= active_changed || persist_changed;
                                undo_needed |= active_changed || persist_changed;
                            });
                            if is_expert {
                                ui.weak(format!("ECS ID: #{}", data.id));
                            }
                            ui.add_space(4.0);

                            egui::CollapsingHeader::new(heading(tr("Transform"), 14.0))
                                .default_open(true)
                                .show(ui, |ui| {
                                    let axis_width =
                                        ((ui.available_width() - 81.0) / 3.0).clamp(42.0, 72.0);
                                    egui::Grid::new("transform_fields")
                                        .num_columns(4)
                                        .min_col_width(0.0)
                                        .spacing([5.0, 4.0])
                                        .show(ui, |ui| {
                                            for (label, values, speed) in [
                                                ("Position", &mut data.transform.position, 0.25),
                                                ("Rotation", &mut data.transform.rotation_deg, 1.0),
                                                ("Scale", &mut data.transform.scale, 0.05),
                                            ] {
                                                ui.weak(label);
                                                for (axis, value) in
                                                    ["X ", "Y ", "Z "].into_iter().zip(values)
                                                {
                                                    let response = ui.add_sized(
                                                        [axis_width, 25.0],
                                                        egui::DragValue::new(value)
                                                            .speed(speed)
                                                            .prefix(axis),
                                                    );
                                                    changed |= response.changed();
                                                    undo_needed |=
                                                        self.track_inspector_edit(&response);
                                                }
                                                ui.end_row();
                                            }
                                        });
                                    if self.runtime.world.view_mode == flopr_core::ViewMode::Mode3D
                                        && (data.mesh.is_some() || data.collider3d.is_some())
                                        && ui.small_button("Snap to Surface").clicked()
                                    {
                                        let _ = self.runtime.world.update_entity_data(data.clone());
                                        if self
                                            .runtime
                                            .world
                                            .snap_entity_to_surface_3d(data.id, 0.0)
                                            .is_some()
                                            && let Some(snapped) =
                                                self.runtime.world.get_entity_data(data.id)
                                        {
                                            data.transform.position = snapped.transform.position;
                                        }
                                        undo_needed = true;
                                        changed = true;
                                    }
                                });

                            if data.camera.is_some() {
                                egui::CollapsingHeader::new(heading(tr("Camera"), 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut cam) = data.camera {
                                            ui.horizontal_wrapped(|ui| {
                                                let active_changed = ui
                                                    .checkbox(&mut cam.active, "Active Camera")
                                                    .changed();
                                                changed |= active_changed;
                                                undo_needed |= active_changed;
                                                ui.horizontal(|ui| {
                                                    ui.weak(tr("Clear Color"));
                                                    changed |=
                                                        edit_srgb_rgba(ui, &mut cam.clear_color);
                                                });
                                            });
                                            match &mut cam.mode {
                                                CameraMode::Ortho2D { zoom } => {
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(zoom)
                                                                .speed(0.02)
                                                                .range(0.1..=10.0)
                                                                .prefix("Zoom: "),
                                                        )
                                                        .changed();
                                                    let mut target_str = cam
                                                        .follow_target
                                                        .clone()
                                                        .unwrap_or_default();
                                                    ui.horizontal(|ui| {
                                                        ui.label("Follow:");
                                                        let resp = ui
                                                            .text_edit_singleline(&mut target_str);
                                                        if resp.changed() {
                                                            cam.follow_target =
                                                                (!target_str.trim().is_empty())
                                                                    .then_some(target_str);
                                                            changed = true;
                                                        }
                                                        undo_needed |=
                                                            self.track_inspector_edit(&resp);
                                                    });
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(
                                                                &mut cam.follow_smooth,
                                                            )
                                                            .speed(0.2)
                                                            .range(0.0..=50.0)
                                                            .prefix("Smooth: "),
                                                        )
                                                        .changed();
                                                    let mut has_bounds = cam.bounds_min.is_some()
                                                        && cam.bounds_max.is_some();
                                                    if ui
                                                        .checkbox(&mut has_bounds, "Clamp Bounds")
                                                        .changed()
                                                    {
                                                        if has_bounds {
                                                            cam.bounds_min = Some([-500.0, -500.0]);
                                                            cam.bounds_max = Some([500.0, 500.0]);
                                                        } else {
                                                            cam.bounds_min = None;
                                                            cam.bounds_max = None;
                                                        }
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let (Some(bmin), Some(bmax)) =
                                                        (&mut cam.bounds_min, &mut cam.bounds_max)
                                                    {
                                                        changed |=
                                                            edit_vec2(ui, "BoundsMin", bmin, 4.0);
                                                        changed |=
                                                            edit_vec2(ui, "BoundsMax", bmax, 4.0);
                                                    }
                                                    let mut has_vw = cam.virtual_width.is_some();
                                                    if ui
                                                        .checkbox(&mut has_vw, "Virtual Width")
                                                        .changed()
                                                    {
                                                        cam.virtual_width =
                                                            if has_vw { Some(1280.0) } else { None };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let Some(ref mut vw) = cam.virtual_width {
                                                        let resp = ui.add(
                                                            egui::DragValue::new(vw)
                                                                .speed(4.0)
                                                                .range(64.0..=7680.0)
                                                                .prefix("VWidth: "),
                                                        );
                                                        changed |= resp.changed();
                                                        undo_needed |=
                                                            self.track_inspector_edit(&resp);
                                                    }
                                                    let mut has_vh = cam.virtual_height.is_some();
                                                    if ui
                                                        .checkbox(&mut has_vh, "Virtual Height")
                                                        .changed()
                                                    {
                                                        cam.virtual_height =
                                                            if has_vh { Some(720.0) } else { None };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let Some(ref mut vh) = cam.virtual_height {
                                                        let resp = ui.add(
                                                            egui::DragValue::new(vh)
                                                                .speed(4.0)
                                                                .range(64.0..=4320.0)
                                                                .prefix("VHeight: "),
                                                        );
                                                        changed |= resp.changed();
                                                        undo_needed |=
                                                            self.track_inspector_edit(&resp);
                                                    }
                                                    let aspect_label = match cam.aspect_mode {
                                                        flopr_core::CameraAspectMode::Expand => "Expand",
                                                        flopr_core::CameraAspectMode::Fit => "Fit",
                                                        flopr_core::CameraAspectMode::Cover => "Cover",
                                                    };
                                                    egui::ComboBox::from_id_salt("cam_aspect_mode")
                                                        .selected_text(format!("Aspect: {aspect_label}"))
                                                        .show_ui(ui, |ui| {
                                                            for (m, lbl) in [
                                                                (flopr_core::CameraAspectMode::Expand, "Expand"),
                                                                (flopr_core::CameraAspectMode::Fit, "Fit"),
                                                                (flopr_core::CameraAspectMode::Cover, "Cover"),
                                                            ] {
                                                                if ui.selectable_value(&mut cam.aspect_mode, m, lbl).changed() {
                                                                    undo_needed = true;
                                                                    changed = true;
                                                                }
                                                            }
                                                        });
                                                    if ui
                                                        .button("Switch to Perspective3D")
                                                        .clicked()
                                                    {
                                                        cam.mode = CameraMode::Perspective3D {
                                                            fov_deg: 55.0,
                                                            target: [0.0, 0.0, 0.0],
                                                        };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if ui.button("Switch to Ortho3D").clicked() {
                                                        cam.mode = CameraMode::Ortho3D {
                                                            ortho_height: 10.0,
                                                            target: [0.0, 0.0, 0.0],
                                                        };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                }
                                                CameraMode::Perspective3D { fov_deg, target } => {
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(fov_deg)
                                                                .speed(0.5)
                                                                .range(20.0..=120.0)
                                                                .prefix("FOV: "),
                                                        )
                                                        .changed();
                                                    changed |= edit_vec3(ui, "Target", target, 0.1);
                                                    let tgt_copy = *target;
                                                    changed |= crate::editor3d::inspector3d::draw_camera3d_extra(ui, cam);
                                                    ui.horizontal(|ui| {
                                                        if ui.button("Switch to Ortho3D").clicked() {
                                                            cam.mode = CameraMode::Ortho3D {
                                                                ortho_height: 10.0,
                                                                target: tgt_copy,
                                                            };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if ui.button(tr("Switch to Ortho2D")).clicked() {
                                                            cam.mode =
                                                                CameraMode::Ortho2D { zoom: 1.0 };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    });
                                                }
                                                CameraMode::Ortho3D {
                                                    ortho_height,
                                                    target,
                                                } => {
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(ortho_height)
                                                                .speed(0.1)
                                                                .range(0.5..=200.0)
                                                                .prefix("Ortho Height: "),
                                                        )
                                                        .changed();
                                                    changed |= edit_vec3(ui, "Target", target, 0.1);
                                                    let tgt_copy = *target;
                                                    changed |= crate::editor3d::inspector3d::draw_camera3d_extra(ui, cam);
                                                    ui.horizontal(|ui| {
                                                        if ui
                                                            .button("Switch to Perspective3D")
                                                            .clicked()
                                                        {
                                                            cam.mode = CameraMode::Perspective3D {
                                                                fov_deg: 55.0,
                                                                target: tgt_copy,
                                                            };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if ui.button(tr("Switch to Ortho2D")).clicked() {
                                                            cam.mode =
                                                                CameraMode::Ortho2D { zoom: 1.0 };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    });
                                                }
                                            }
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.camera = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.sprite.is_some() {
                                egui::CollapsingHeader::new(heading("Sprite2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut sp) = data.sprite {
                                            changed |= edit_vec2(ui, "Size", &mut sp.size, 1.0);
                                            changed |= edit_vec2(ui, "Pivot", &mut sp.pivot, 0.02);
                                            ui.horizontal(|ui| {
                                                ui.weak("Preset:");
                                                if ui.small_button("Center").clicked() {
                                                    sp.pivot = [0.5, 0.5];
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                                if ui.small_button("Bottom").clicked() {
                                                    sp.pivot = [0.5, 0.0];
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                            changed |= edit_srgb_rgba(ui, &mut sp.color);
                                            changed |= ui
                                                .add(
                                                    egui::DragValue::new(&mut sp.layer)
                                                        .prefix(tr("Layer: ")),
                                                )
                                                .changed();

                                            let current_tex =
                                                sp.texture.as_deref().unwrap_or("(None)");
                                            egui::ComboBox::from_label("Texture")
                                                .selected_text(current_tex)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            sp.texture.is_none(),
                                                            "(None)",
                                                        )
                                                        .clicked()
                                                    {
                                                        sp.texture = None;
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    for t in &texture_list {
                                                        let is_sel = sp.texture.as_deref()
                                                            == Some(t.as_str());
                                                        if ui.selectable_label(is_sel, t).clicked()
                                                        {
                                                            sp.texture = Some(t.clone());
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });

                                            let mut tex_str =
                                                sp.texture.clone().unwrap_or_default();
                                            let mut open_in_sprite_editor = false;
                                            ui.horizontal(|ui| {
                                                ui.label("Tex Path:");
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(&mut tex_str)
                                                            .desired_width(120.0),
                                                    )
                                                    .changed()
                                                {
                                                    sp.texture = if tex_str.trim().is_empty() {
                                                        None
                                                    } else {
                                                        Some(tex_str)
                                                    };
                                                    changed = true;
                                                }
                                                if ui.button(tr("Edit")).clicked() {
                                                    open_in_sprite_editor = true;
                                                }
                                            });
                                            if open_in_sprite_editor {
                                                let target_tex = sp.texture.clone();
                                                self.open_sprite_in_editor(target_tex.as_deref());
                                            }

                                            ui.horizontal(|ui| {
                                                changed |=
                                                    ui.checkbox(&mut sp.flip_x, tr("Flip X")).changed();
                                                changed |=
                                                    ui.checkbox(&mut sp.flip_y, tr("Flip Y")).changed();
                                                changed |= ui
                                                    .checkbox(&mut sp.pixel_art, "Pixel Art")
                                                    .changed();
                                            });

                                            ui.horizontal(|ui| {
                                                ui.label(tr("Grid:"));
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut sp.sheet_grid[0])
                                                            .range(1..=64)
                                                            .prefix("C:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut sp.sheet_grid[1])
                                                            .range(1..=64)
                                                            .prefix("R:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut sp.frame)
                                                            .prefix(tr("Frame:")),
                                                    )
                                                    .changed();
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Blend:");
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut sp.blend_mode,
                                                        BlendMode2D::Alpha,
                                                        "Alpha",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut sp.blend_mode,
                                                        BlendMode2D::Additive,
                                                        "Additive",
                                                    )
                                                    .changed();
                                            });
                                            changed |= edit_vec2(
                                                ui,
                                                "Parallax",
                                                &mut sp.parallax_factor,
                                                0.05,
                                            );
                                            changed |=
                                                edit_vec2(ui, "UV Scale", &mut sp.uv_scale, 0.05);
                                            changed |=
                                                edit_vec2(ui, "UV Offset", &mut sp.uv_offset, 0.02);
                                            let ysort_ch =
                                                ui.checkbox(&mut sp.y_sort, "Y-Sort").changed();
                                            changed |= ysort_ch;
                                            undo_needed |= ysort_ch;
                                            if sp.y_sort {
                                                let resp = ui.add(
                                                    egui::DragValue::new(&mut sp.y_sort_offset)
                                                        .speed(0.5)
                                                        .prefix("Y-Sort Off: "),
                                                );
                                                changed |= resp.changed();
                                                undo_needed |= self.track_inspector_edit(&resp);
                                            }

                                            let mut has_9 = sp.nine_slice.is_some();
                                            if ui.checkbox(&mut has_9, "Nine-Slice").changed() {
                                                sp.nine_slice =
                                                    if has_9 { Some([8.0; 4]) } else { None };
                                                undo_needed = true;
                                                changed = true;
                                            }
                                            if let Some(ref mut ns) = sp.nine_slice {
                                                ui.horizontal(|ui| {
                                                    for (p, v) in
                                                        ["L:", "T:", "R:", "B:"].into_iter().zip(ns)
                                                    {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(v)
                                                                    .speed(0.5)
                                                                    .range(0.0..=512.0)
                                                                    .prefix(p),
                                                            )
                                                            .changed();
                                                    }
                                                });
                                            }

                                            let mut has_clip = sp.clip_rect.is_some();
                                            if ui.checkbox(&mut has_clip, "Clip Rect").changed() {
                                                sp.clip_rect = if has_clip {
                                                    Some([-100.0, -100.0, 200.0, 200.0])
                                                } else {
                                                    None
                                                };
                                                undo_needed = true;
                                                changed = true;
                                            }
                                            if let Some(ref mut cr) = sp.clip_rect {
                                                ui.horizontal(|ui| {
                                                    for (p, v) in
                                                        ["X:", "Y:", "W:", "H:"].into_iter().zip(cr)
                                                    {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(v)
                                                                    .speed(1.0)
                                                                    .prefix(p),
                                                            )
                                                            .changed();
                                                    }
                                                });
                                            }

                                            let mut sh_str = sp.shader.clone().unwrap_or_default();
                                            ui.horizontal(|ui| {
                                                ui.label("Shader:");
                                                let resp = ui.add(
                                                    egui::TextEdit::singleline(&mut sh_str)
                                                        .hint_text("assets/shaders/fx.wgsl")
                                                        .desired_width(150.0),
                                                );
                                                if resp.changed() {
                                                    sp.shader = (!sh_str.trim().is_empty())
                                                        .then_some(sh_str);
                                                    changed = true;
                                                }
                                                undo_needed |= self.track_inspector_edit(&resp);
                                            });
                                            ui.horizontal(|ui| {
                                                ui.weak("SParams:");
                                                for (p, v) in ["x:", "y:", "z:", "w:"]
                                                    .into_iter()
                                                    .zip(&mut sp.shader_params)
                                                {
                                                    let resp = ui.add(
                                                        egui::DragValue::new(v)
                                                            .speed(0.02)
                                                            .prefix(p),
                                                    );
                                                    changed |= resp.changed();
                                                    undo_needed |=
                                                        self.track_inspector_edit(&resp);
                                                }
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.sprite = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.particles.is_some() {
                                egui::CollapsingHeader::new(heading("ParticleEmitter2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut em) = data.particles {
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .checkbox(&mut em.emitting, "Emitting")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut em.one_shot, "One-Shot")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut em.local_space, "Local")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut em.auto_despawn, "Auto-Despawn")
                                                    .changed();
                                            });
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.rate)
                                                            .speed(0.5)
                                                            .range(0.0..=500.0)
                                                            .prefix("Rate: "),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.max_particles)
                                                            .range(1..=2048)
                                                            .prefix("Max: "),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.layer)
                                                            .prefix("L: "),
                                                    )
                                                    .changed();
                                            });
                                            changed |=
                                                edit_vec2(ui, "Lifetime", &mut em.lifetime, 0.05);
                                            changed |= edit_vec2(ui, "Speed", &mut em.speed, 2.0);
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.direction_deg)
                                                            .speed(1.0)
                                                            .prefix("Dir: "),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.spread_deg)
                                                            .speed(1.0)
                                                            .range(0.0..=360.0)
                                                            .prefix("Spread: "),
                                                    )
                                                    .changed();
                                            });
                                            changed |=
                                                edit_vec2(ui, "Gravity", &mut em.gravity, 5.0);
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.size_start)
                                                            .speed(0.5)
                                                            .range(0.5..=256.0)
                                                            .prefix("Size0: "),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut em.size_end)
                                                            .speed(0.5)
                                                            .range(0.0..=256.0)
                                                            .prefix("Size1: "),
                                                    )
                                                    .changed();
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Color0:");
                                                changed |= edit_srgb_rgba(ui, &mut em.color_start);
                                                ui.label("Color1:");
                                                changed |= edit_srgb_rgba(ui, &mut em.color_end);
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Blend:");
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut em.blend_mode,
                                                        BlendMode2D::Alpha,
                                                        "Alpha",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .selectable_value(
                                                        &mut em.blend_mode,
                                                        BlendMode2D::Additive,
                                                        "Additive",
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut em.pixel_art, "Pixel Art")
                                                    .changed();
                                            });
                                            let cur_tex =
                                                em.texture.as_deref().unwrap_or("(Square)");
                                            egui::ComboBox::from_id_salt("particle_tex_combo")
                                                .selected_text(cur_tex)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            em.texture.is_none(),
                                                            "(Square)",
                                                        )
                                                        .clicked()
                                                    {
                                                        em.texture = None;
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    for t in &texture_list {
                                                        let is_sel = em.texture.as_deref()
                                                            == Some(t.as_str());
                                                        if ui.selectable_label(is_sel, t).clicked()
                                                        {
                                                            em.texture = Some(t.clone());
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            if ui.button("Burst 24").clicked() {
                                                em.burst_queue = em.burst_queue.saturating_add(24);
                                                changed = true;
                                            }
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.particles = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.animation.is_some() {
                                egui::CollapsingHeader::new(heading("SpriteAnimation", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut anim) = data.animation {
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut anim.fps)
                                                            .speed(0.2)
                                                            .range(0.0..=120.0)
                                                            .prefix("FPS:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut anim.start_frame)
                                                            .prefix("S:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut anim.end_frame)
                                                            .prefix("E:"),
                                                    )
                                                    .changed();
                                            });
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .checkbox(&mut anim.looping, "Loop")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut anim.playing, "Playing")
                                                    .changed();
                                            });
                                            let cur_clip_lbl =
                                                anim.current_clip.as_deref().unwrap_or("(None)");
                                            egui::ComboBox::from_id_salt("anim_current_clip")
                                                .selected_text(cur_clip_lbl)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            anim.current_clip.is_none(),
                                                            "(None)",
                                                        )
                                                        .clicked()
                                                    {
                                                        anim.current_clip = None;
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    let clip_names: Vec<String> =
                                                        anim.clips.keys().cloned().collect();
                                                    for cname in clip_names {
                                                        let is_sel = anim.current_clip.as_deref()
                                                            == Some(cname.as_str());
                                                        if ui
                                                            .selectable_label(is_sel, &cname)
                                                            .clicked()
                                                        {
                                                            anim.play_clip(&cname);
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            let mut remove_clip: Option<String> = None;
                                            let mut play_clip_req: Option<String> = None;
                                            let clip_keys: Vec<String> =
                                                anim.clips.keys().cloned().collect();
                                            for cname in clip_keys {
                                                if let Some(clip) = anim.clips.get_mut(&cname) {
                                                    ui.horizontal(|ui| {
                                                        ui.label(format!("{cname}:"));
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(
                                                                    &mut clip.start_frame,
                                                                )
                                                                .prefix("S:"),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(
                                                                    &mut clip.end_frame,
                                                                )
                                                                .prefix("E:"),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut clip.fps)
                                                                    .speed(0.2)
                                                                    .range(0.0..=120.0)
                                                                    .prefix("F:"),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .checkbox(&mut clip.looping, "L")
                                                            .changed();
                                                        if ui.small_button(tr("Play")).clicked() {
                                                            play_clip_req = Some(cname.clone());
                                                        }
                                                        if ui.small_button("X").clicked() {
                                                            remove_clip = Some(cname);
                                                        }
                                                    });
                                                }
                                            }
                                            if let Some(cname) = play_clip_req {
                                                anim.play_clip(&cname);
                                                undo_needed = true;
                                                changed = true;
                                            }
                                            if let Some(rc) = remove_clip {
                                                anim.clips.remove(&rc);
                                                if anim.current_clip.as_deref() == Some(rc.as_str())
                                                {
                                                    anim.current_clip = None;
                                                }
                                                undo_needed = true;
                                                changed = true;
                                            }
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut self.new_clip_name,
                                                    )
                                                    .desired_width(110.0)
                                                    .hint_text("clip name"),
                                                );
                                                if ui.button(tr("+ Clip")).clicked()
                                                    && !self.new_clip_name.trim().is_empty()
                                                {
                                                    let name =
                                                        self.new_clip_name.trim().to_string();
                                                    anim.clips.insert(
                                                        name,
                                                        SpriteAnimClip {
                                                            start_frame: anim.start_frame,
                                                            end_frame: anim.end_frame,
                                                            fps: anim.fps,
                                                            looping: anim.looping,
                                                        },
                                                    );
                                                    self.new_clip_name.clear();
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.animation = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.anim_player.is_some() {
                                egui::CollapsingHeader::new(heading("AnimationPlayer", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut ap) = data.anim_player {
                                            ui.horizontal(|ui| {
                                                let p_ch =
                                                    ui.checkbox(&mut ap.playing, tr("Playing")).changed();
                                                changed |= p_ch;
                                                undo_needed |= p_ch;
                                                let s_resp = ui.add(
                                                    egui::DragValue::new(&mut ap.speed)
                                                        .speed(0.05)
                                                        .range(-10.0..=10.0)
                                                        .prefix("Speed: "),
                                                );
                                                changed |= s_resp.changed();
                                                undo_needed |= self.track_inspector_edit(&s_resp);
                                            });
                                            let cur_ap_clip = if ap.current_clip.is_empty() {
                                                "(None)"
                                            } else {
                                                ap.current_clip.as_str()
                                            };
                                            let ap_clip_names: Vec<String> =
                                                ap.clips.keys().cloned().collect();
                                            egui::ComboBox::from_id_salt("anim_player_clip_combo")
                                                .selected_text(cur_ap_clip)
                                                .show_ui(ui, |ui| {
                                                    for cname in &ap_clip_names {
                                                        if ui
                                                            .selectable_label(
                                                                ap.current_clip == *cname,
                                                                cname,
                                                            )
                                                            .clicked()
                                                        {
                                                            ap.play(cname);
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            let mut del_clip: Option<String> = None;
                                            for cname in &ap_clip_names {
                                                if let Some(clip) = ap.clips.get_mut(cname) {
                                                    ui.horizontal(|ui| {
                                                        ui.label(format!("{cname}:"));
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(
                                                                    &mut clip.duration,
                                                                )
                                                                .speed(0.05)
                                                                .range(0.01..=120.0)
                                                                .prefix("D:"),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .checkbox(&mut clip.looping, "L")
                                                            .changed();
                                                        ui.weak(format!(
                                                            "T:{} E:{}",
                                                            clip.tracks.len(),
                                                            clip.events.len()
                                                        ));
                                                        if ui.small_button("X").clicked() {
                                                            del_clip = Some(cname.clone());
                                                        }
                                                    });
                                                }
                                            }
                                            if let Some(rc) = del_clip {
                                                ap.clips.remove(&rc);
                                                if ap.current_clip == rc {
                                                    ap.current_clip.clear();
                                                }
                                                undo_needed = true;
                                                changed = true;
                                            }
                                            let cur_name = ap.current_clip.clone();
                                            if let Some(clip) = ap.clips.get_mut(&cur_name) {
                                                ui.horizontal(|ui| {
                                                    ui.weak("Add Track:");
                                                    for (lbl, tgt, def_val) in [
                                                        (
                                                            "Pos",
                                                            AnimTrackTarget::Position,
                                                            KeyframeValue::Vec3([0.0; 3]),
                                                        ),
                                                        (
                                                            "RotZ",
                                                            AnimTrackTarget::RotationZ,
                                                            KeyframeValue::Float(0.0),
                                                        ),
                                                        (
                                                            "Scale",
                                                            AnimTrackTarget::Scale,
                                                            KeyframeValue::Vec3([1.0; 3]),
                                                        ),
                                                        (
                                                            "Frame",
                                                            AnimTrackTarget::SpriteFrame,
                                                            KeyframeValue::Int(0),
                                                        ),
                                                        (
                                                            "Light",
                                                            AnimTrackTarget::LightIntensity,
                                                            KeyframeValue::Float(1.0),
                                                        ),
                                                    ] {
                                                        if !clip
                                                            .tracks
                                                            .iter()
                                                            .any(|t| t.target == tgt)
                                                            && ui.small_button(lbl).clicked()
                                                        {
                                                            clip.tracks.push(AnimTrack {
                                                                target: tgt,
                                                                keyframes: vec![AnimKeyframe {
                                                                    time: 0.0,
                                                                    value: def_val,
                                                                    easing: EasingKind::Linear,
                                                                }],
                                                            });
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                                if ui.small_button("+ Event").clicked() {
                                                    clip.events.push(AnimEvent {
                                                        time: clip.duration * 0.5,
                                                        name: String::from("anim_event"),
                                                        payload: String::new(),
                                                    });
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            }
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut self.new_clip_name,
                                                    )
                                                    .desired_width(110.0)
                                                    .hint_text("clip name"),
                                                );
                                                if ui.button(tr("+ Clip")).clicked()
                                                    && !self.new_clip_name.trim().is_empty()
                                                {
                                                    let name =
                                                        self.new_clip_name.trim().to_string();
                                                    ap.clips.insert(
                                                        name.clone(),
                                                        AnimClip {
                                                            duration: 1.0,
                                                            looping: true,
                                                            tracks: Vec::new(),
                                                            events: Vec::new(),
                                                        },
                                                    );
                                                    if ap.current_clip.is_empty() {
                                                        ap.current_clip = name;
                                                    }
                                                    self.new_clip_name.clear();
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.anim_player = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.light2d.is_some() {
                                egui::CollapsingHeader::new(heading("PointLight2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut light) = data.light2d {
                                            ui.horizontal(|ui| {
                                                let en_ch = ui
                                                    .checkbox(&mut light.enabled, "Enabled")
                                                    .changed();
                                                changed |= en_ch;
                                                undo_needed |= en_ch;
                                                ui.weak(tr("Color:"));
                                                changed |= edit_srgb_rgb(ui, &mut light.color);
                                            });
                                            ui.horizontal(|ui| {
                                                let i_resp = ui.add(
                                                    egui::DragValue::new(&mut light.intensity)
                                                        .speed(0.05)
                                                        .range(0.0..=16.0)
                                                        .prefix("Intensity: "),
                                                );
                                                let r_resp = ui.add(
                                                    egui::DragValue::new(&mut light.radius)
                                                        .speed(2.0)
                                                        .range(1.0..=4096.0)
                                                        .prefix("Radius: "),
                                                );
                                                changed |= i_resp.changed() || r_resp.changed();
                                                undo_needed |= self.track_inspector_edit(&i_resp)
                                                    || self.track_inspector_edit(&r_resp);
                                            });
                                            ui.horizontal(|ui| {
                                                let c_resp = ui.add(
                                                    egui::DragValue::new(&mut light.cone_angle_deg)
                                                        .speed(1.0)
                                                        .range(0.0..=360.0)
                                                        .prefix("Cone: "),
                                                );
                                                let d_resp = ui.add(
                                                    egui::DragValue::new(&mut light.direction_deg)
                                                        .speed(1.0)
                                                        .range(-360.0..=360.0)
                                                        .prefix("Dir: "),
                                                );
                                                let s_resp = ui.add(
                                                    egui::DragValue::new(&mut light.cone_softness)
                                                        .speed(0.02)
                                                        .range(0.0..=1.0)
                                                        .prefix("Soft: "),
                                                );
                                                changed |= c_resp.changed()
                                                    || d_resp.changed()
                                                    || s_resp.changed();
                                                undo_needed |= self.track_inspector_edit(&c_resp)
                                                    || self.track_inspector_edit(&d_resp)
                                                    || self.track_inspector_edit(&s_resp);
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.light2d = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.tilemap.is_some() {
                                egui::CollapsingHeader::new(heading("TileMap2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut tm) = data.tilemap {
                                            changed |=
                                                edit_vec2(ui, "TileSize", &mut tm.tile_size, 1.0);
                                            let cur_ts = tm.tileset.as_deref().unwrap_or("(None)");
                                            egui::ComboBox::from_label("Tileset")
                                                .selected_text(cur_ts)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            tm.tileset.is_none(),
                                                            "(None)",
                                                        )
                                                        .clicked()
                                                    {
                                                        tm.tileset = None;
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    for t in &texture_list {
                                                        let is_sel = tm.tileset.as_deref()
                                                            == Some(t.as_str());
                                                        if ui.selectable_label(is_sel, t).clicked()
                                                        {
                                                            tm.tileset = Some(t.clone());
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            ui.horizontal(|ui| {
                                                ui.label(tr("Grid:"));
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut tm.sheet_grid[0])
                                                            .range(1..=64)
                                                            .prefix("C:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut tm.sheet_grid[1])
                                                            .range(1..=64)
                                                            .prefix("R:"),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut tm.layer)
                                                            .prefix("L:"),
                                                    )
                                                    .changed();
                                            });
                                            ui.horizontal(|ui| {
                                                changed |=
                                                    ui.checkbox(&mut tm.solid, "Solid").changed();
                                                changed |= ui
                                                    .checkbox(&mut tm.pixel_art, "Pixel Art")
                                                    .changed();
                                            });
                                            ui.horizontal_wrapped(|ui| {
                                                ui.weak(tr("Solid IDs:"));
                                                if tm.solid_tiles.is_empty() {
                                                    ui.weak(tr("(All)"));
                                                } else {
                                                    let ids: Vec<u32> =
                                                        tm.solid_tiles.iter().copied().collect();
                                                    for tid in ids {
                                                        if ui.small_button(format!("{tid} x")).clicked()
                                                        {
                                                            tm.solid_tiles.remove(&tid);
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                }
                                                let next_tid = self.active_tile_id;
                                                if !tm.solid_tiles.contains(&next_tid)
                                                    && ui
                                                        .small_button(format!("+ #{next_tid}"))
                                                        .clicked()
                                                {
                                                    tm.solid_tiles.insert(next_tid);
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                                if !tm.solid_tiles.is_empty()
                                                    && ui.small_button("All").clicked()
                                                {
                                                    tm.solid_tiles.clear();
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(format!("Tiles: {}", tm.tiles.len()));
                                                if ui.button(tr("Clear Tiles")).clicked()
                                                    && !tm.tiles.is_empty()
                                                {
                                                    tm.tiles.clear();
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        if let Some(tm_preview) = data.tilemap.clone() {
                                            ui.add_space(4.0);
                                            ui.weak(tr("Tile Palette (click to paint):"));
                                            self.draw_tile_palette(ui, &tm_preview);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.tilemap = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.ui.is_some() {
                                egui::CollapsingHeader::new(heading("UiElement", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut u) = data.ui {
                                            egui::ComboBox::from_label("Anchor")
                                                .selected_text(format!("{:?}", u.anchor))
                                                .show_ui(ui, |ui| {
                                                    for anc in [
                                                        UiAnchor::TopLeft,
                                                        UiAnchor::TopCenter,
                                                        UiAnchor::TopRight,
                                                        UiAnchor::CenterLeft,
                                                        UiAnchor::Center,
                                                        UiAnchor::CenterRight,
                                                        UiAnchor::BottomLeft,
                                                        UiAnchor::BottomCenter,
                                                        UiAnchor::BottomRight,
                                                    ] {
                                                        if ui
                                                            .selectable_label(
                                                                u.anchor == anc,
                                                                format!("{:?}", anc),
                                                            )
                                                            .clicked()
                                                        {
                                                            u.anchor = anc;
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            changed |= edit_vec2(ui, "Offset", &mut u.offset, 1.0);
                                            changed |= edit_vec2(ui, "Size", &mut u.size, 1.0);
                                            ui.horizontal_wrapped(|ui| {
                                                changed |= ui
                                                    .checkbox(&mut u.visible, "Visible")
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut u.layer)
                                                            .prefix(tr("Layer: ")),
                                                    )
                                                    .changed();
                                                changed |= ui.add(
                                                    egui::DragValue::new(&mut u.transition_ms)
                                                        .prefix(tr("Fade "))
                                                        .suffix(" ms"),
                                                ).changed();
                                                changed |= ui
                                                    .checkbox(&mut u.show_focus_ring, "Focus Ring")
                                                    .changed();
                                                if u.show_focus_ring {
                                                    let mut fc = u.focus_color.unwrap_or([1.0, 0.85, 0.25, 0.9]);
                                                    if edit_srgb_rgba(ui, &mut fc) {
                                                        u.focus_color = Some(fc);
                                                        changed = true;
                                                    }
                                                }
                                            });
                                            let kind_label = match u.kind {
                                                UiKind::Panel { .. } => "Panel",
                                                UiKind::Label { .. } => "Label",
                                                UiKind::ProgressBar { .. } => "ProgressBar",
                                                UiKind::Keycap { .. } => "Keycap",
                                                UiKind::Button { .. } => "Button",
                                                UiKind::Image { .. } => "Image",
                                                UiKind::HBox { .. } => "HBox",
                                                UiKind::VBox { .. } => "VBox",
                                                UiKind::Margin { .. } => "Margin",
                                                UiKind::ScrollContainer { .. } => "Scroll",
                                                UiKind::GridContainer { .. } => "Grid",
                                                UiKind::Slider { .. } => "Slider",
                                                UiKind::Toggle { .. } => "Toggle",
                                                UiKind::TextInput { .. } => "TextInput",
                                            };
                                            let font_list = if matches!(
                                                u.kind,
                                                UiKind::Label { .. }
                                                    | UiKind::Button { .. }
                                                    | UiKind::Toggle { .. }
                                                    | UiKind::TextInput { .. }
                                            ) {
                                                self.collect_project_fonts()
                                            } else {
                                                Vec::new()
                                            };
                                            ui.horizontal_wrapped(|ui| {
                                                for k in [
                                                    "Panel",
                                                    "Label",
                                                    "ProgressBar",
                                                    "Keycap",
                                                    "Button",
                                                    "Image",
                                                    "HBox",
                                                    "VBox",
                                                    "Margin",
                                                    "Scroll",
                                                    "Grid",
                                                    "Slider",
                                                    "Toggle",
                                                    "TextInput",
                                                ] {
                                                    if ui
                                                        .selectable_label(kind_label == k, k)
                                                        .clicked()
                                                        && kind_label != k
                                                    {
                                                        u.kind = match k {
                                                            "Panel" => UiKind::Panel {
                                                                color: [0.08, 0.10, 0.16, 0.82],
                                                                border_color: [
                                                                    0.45, 0.50, 0.68, 1.0,
                                                                ],
                                                                border_width: 2.0,
                                                                corner_radius: 0.0,
                                                                texture: None,
                                                                pixel_art: true,
                                                                nine_slice: None,
                                                                shadow_color: None,
                                                                shadow_offset: [0.0, 2.0],
                                                                gradient_bottom_color: None,
                                                                chamfer: 0.0,
                                                            },
                                                            "ProgressBar" => UiKind::ProgressBar {
                                                                value: 80.0,
                                                                max: 100.0,
                                                                fill_color: [0.28, 0.85, 0.42, 1.0],
                                                                bg_color: [0.16, 0.18, 0.24, 0.92],
                                                                trail_value: None,
                                                                trail_color: [1.0, 0.90, 0.35, 0.85],
                                                                segments: 0,
                                                                slant_deg: 0.0,
                                                            },
                                                            "Keycap" => UiKind::Keycap {
                                                                key: String::from("E"),
                                                                label: Some(String::from("Interact")),
                                                                bg_color: [0.14, 0.16, 0.22, 0.92],
                                                                border_color: [0.55, 0.62, 0.78, 0.95],
                                                                text_color: [1.0, 1.0, 1.0, 1.0],
                                                                font_size: 16.0,
                                                            },
                                                            "Button" => UiKind::Button {
                                                                text: String::from("Button"),
                                                                font_size: 16.0,
                                                                color: [0.28, 0.24, 0.56, 1.0],
                                                                hover_color: [
                                                                    0.40, 0.34, 0.78, 1.0,
                                                                ],
                                                                text_color: [1.0, 1.0, 1.0, 1.0],
                                                                event: String::from("ui_click"),
                                                                font: None,
                                                                texture: None,
                                                                pixel_art: true,
                                                                nine_slice: None,
                                                                corner_radius: 0.0,
                                                                border_color: [0.0; 4],
                                                                border_width: 0.0,
                                                                pressed_color: None,
                                                            },
                                                            "Image" => UiKind::Image {
                                                                texture: String::new(),
                                                                color: [1.0, 1.0, 1.0, 1.0],
                                                                pixel_art: true,
                                                                sheet_grid: [1, 1],
                                                                frame: 0,
                                                                nine_slice: None,
                                                            },
                                                            "HBox" => UiKind::HBox {
                                                                spacing: 8.0,
                                                                padding: [8.0; 4],
                                                                bg_color: [0.08, 0.10, 0.16, 0.65],
                                                                align: flopr_core::UiAlign::Start,
                                                                justify: flopr_core::UiAlign::Start,
                                                            },
                                                            "VBox" => UiKind::VBox {
                                                                spacing: 8.0,
                                                                padding: [8.0; 4],
                                                                bg_color: [0.08, 0.10, 0.16, 0.65],
                                                                align: flopr_core::UiAlign::Start,
                                                                justify: flopr_core::UiAlign::Start,
                                                            },
                                                            "Margin" => UiKind::Margin {
                                                                padding: [12.0; 4],
                                                                bg_color: [0.08, 0.10, 0.16, 0.55],
                                                            },
                                                            "Scroll" => UiKind::ScrollContainer {
                                                                scroll_y: 0.0,
                                                                content_height: 360.0,
                                                                spacing: 8.0,
                                                                padding: [8.0; 4],
                                                                bg_color: [0.08, 0.10, 0.16, 0.65],
                                                            },
                                                            "Grid" => UiKind::GridContainer {
                                                                columns: 3,
                                                                spacing: [8.0, 8.0],
                                                                padding: [8.0; 4],
                                                                bg_color: [0.08, 0.10, 0.16, 0.65],
                                                            },
                                                            "Slider" => UiKind::Slider {
                                                                value: 0.5,
                                                                min: 0.0,
                                                                max: 1.0,
                                                                track_color: [0.22, 0.25, 0.30, 0.95],
                                                                fill_color: [0.35, 0.65, 0.95, 1.0],
                                                                knob_color: [1.0, 1.0, 1.0, 1.0],
                                                                event: String::from("slider_changed"),
                                                            },
                                                            "Toggle" => UiKind::Toggle {
                                                                checked: false,
                                                                label: String::from("Option"),
                                                                font_size: 16.0,
                                                                box_color: [0.22, 0.25, 0.30, 0.95],
                                                                check_color: [0.35, 0.85, 0.45, 1.0],
                                                                text_color: [1.0, 1.0, 1.0, 1.0],
                                                                event: String::from("toggle_changed"),
                                                                font: None,
                                                            },
                                                            "TextInput" => UiKind::TextInput {
                                                                text: String::new(),
                                                                placeholder: String::from("Type..."),
                                                                font_size: 16.0,
                                                                bg_color: [0.14, 0.16, 0.20, 0.95],
                                                                border_color: [0.35, 0.65, 0.95, 1.0],
                                                                text_color: [1.0, 1.0, 1.0, 1.0],
                                                                event: String::from("input_submit"),
                                                                font: None,
                                                                max_len: 64,
                                                            },
                                                            _ => UiKind::Label {
                                                                text: String::from("Label"),
                                                                font_size: 16.0,
                                                                color: [1.0, 1.0, 1.0, 1.0],
                                                                font: None,
                                                                align: UiTextAlign::Left,
                                                                wrap: false,
                                                                visible_chars: None,
                                                                shadow_color: None,
                                                                shadow_offset: [1.0, 1.0],
                                                                outline_color: None,
                                                                outline_width: 0.0,
                                                            },
                                                        };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                            match &mut u.kind {
                                                UiKind::Panel {
                                                    color,
                                                    border_color,
                                                    border_width,
                                                    corner_radius,
                                                    texture,
                                                    pixel_art,
                                                    nine_slice,
                                                    shadow_color,
                                                    shadow_offset,
                                                    gradient_bottom_color,
                                                    chamfer,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut u.ui_scale)
                                                                    .speed(0.02)
                                                                    .range(0.0..=4.0)
                                                                    .prefix(tr("UI Scale: ")),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(chamfer)
                                                                    .speed(0.5)
                                                                    .range(0.0..=64.0)
                                                                    .prefix("Chamfer: "),
                                                            )
                                                            .changed();
                                                        let mut has_grad = gradient_bottom_color.is_some();
                                                        if ui.checkbox(&mut has_grad, "Grad").changed() {
                                                            *gradient_bottom_color = if has_grad {
                                                                Some([color[0] * 0.7, color[1] * 0.7, color[2] * 0.7, color[3]])
                                                            } else {
                                                                None
                                                            };
                                                            changed = true;
                                                        }
                                                        if let Some(gc) = gradient_bottom_color {
                                                            changed |= edit_srgb_rgba(ui, gc);
                                                        }
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Fill:");
                                                        changed |= edit_srgb_rgba(ui, color);
                                                        ui.label("Border:");
                                                        changed |= edit_srgb_rgba(ui, border_color);
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(border_width)
                                                                    .speed(0.2)
                                                                    .range(0.0..=20.0)
                                                                    .prefix("BorderW: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(corner_radius)
                                                                    .speed(0.5)
                                                                    .range(0.0..=64.0)
                                                                    .prefix("Radius: "),
                                                            )
                                                            .changed();
                                                    });
                                                    let cur_tex = texture
                                                        .as_deref()
                                                        .filter(|s| !s.is_empty())
                                                        .unwrap_or("(solid)");
                                                    egui::ComboBox::from_id_salt("panel_tex_combo")
                                                        .selected_text(cur_tex)
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_label(texture.is_none(), "(solid)")
                                                                .clicked()
                                                            {
                                                                *texture = None;
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            for path in &texture_list {
                                                                if ui
                                                                    .selectable_label(
                                                                        texture.as_deref() == Some(path.as_str()),
                                                                        path,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    *texture = Some(path.clone());
                                                                    undo_needed = true;
                                                                    changed = true;
                                                                }
                                                            }
                                                        });
                                                    if texture.is_some() {
                                                        changed |= ui.checkbox(pixel_art, "Pixel art").changed();
                                                    }
                                                    let mut use_9 = nine_slice.is_some();
                                                    if ui.checkbox(&mut use_9, "9-Slice").changed() {
                                                        *nine_slice = if use_9 { Some([8.0; 4]) } else { None };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let Some(ns) = nine_slice {
                                                        ui.horizontal(|ui| {
                                                            for (idx, lbl) in ["L:", "T:", "R:", "B:"].iter().enumerate() {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(&mut ns[idx])
                                                                            .speed(0.5)
                                                                            .range(0.0..=256.0)
                                                                            .prefix(*lbl),
                                                                    )
                                                                    .changed();
                                                            }
                                                        });
                                                    }
                                                    let mut has_shadow = shadow_color.is_some();
                                                    ui.horizontal(|ui| {
                                                        if ui.checkbox(&mut has_shadow, tr("Shadow")).changed() {
                                                            *shadow_color = if has_shadow {
                                                                Some([0.0, 0.0, 0.0, 0.45])
                                                            } else {
                                                                None
                                                            };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if let Some(sc) = shadow_color {
                                                            changed |= edit_srgb_rgba(ui, sc);
                                                        }
                                                    });
                                                    if shadow_color.is_some() {
                                                        changed |= edit_vec2(ui, "Shadow Off", shadow_offset, 0.5);
                                                    }
                                                }
                                                UiKind::Label {
                                                    text,
                                                    font_size,
                                                    color,
                                                    font,
                                                    align,
                                                    wrap,
                                                    visible_chars,
                                                    shadow_color,
                                                    shadow_offset,
                                                    outline_color,
                                                    outline_width,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        ui.label(tr("Text:"));
                                                        changed |=
                                                            ui.text_edit_singleline(text).changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(font_size)
                                                                    .speed(0.5)
                                                                    .range(8.0..=96.0)
                                                                    .prefix(tr("Size: ")),
                                                            )
                                                            .changed();
                                                        changed |= edit_srgb_rgba(ui, color);
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Align:");
                                                        for (a, lbl) in [
                                                            (UiTextAlign::Left, "Left"),
                                                            (UiTextAlign::Center, "Center"),
                                                            (UiTextAlign::Right, "Right"),
                                                        ] {
                                                            changed |= ui
                                                                .selectable_value(align, a, lbl)
                                                                .changed();
                                                        }
                                                        changed |=
                                                            ui.checkbox(wrap, "Wrap").changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        let mut limit = visible_chars.is_some();
                                                        if ui
                                                            .checkbox(&mut limit, "Limit Chars")
                                                            .changed()
                                                        {
                                                            *visible_chars = if limit {
                                                                Some(text.chars().count() as u32)
                                                            } else {
                                                                None
                                                            };
                                                            changed = true;
                                                        }
                                                        if let Some(cnt) = visible_chars {
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(cnt)
                                                                        .prefix("Chars: "),
                                                                )
                                                                .changed();
                                                        }
                                                    });
                                                    let mut has_shadow = shadow_color.is_some();
                                                    ui.horizontal(|ui| {
                                                        if ui.checkbox(&mut has_shadow, tr("Shadow")).changed() {
                                                            *shadow_color = if has_shadow {
                                                                Some([0.0, 0.0, 0.0, 0.7])
                                                            } else {
                                                                None
                                                            };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if let Some(sc) = shadow_color {
                                                            changed |= edit_srgb_rgba(ui, sc);
                                                        }
                                                    });
                                                    if shadow_color.is_some() {
                                                        changed |= edit_vec2(ui, "Shadow Off", shadow_offset, 0.25);
                                                    }
                                                    let mut has_outline = outline_color.is_some();
                                                    ui.horizontal(|ui| {
                                                        if ui.checkbox(&mut has_outline, tr("Outline")).changed() {
                                                            *outline_color = if has_outline {
                                                                Some([0.0, 0.0, 0.0, 0.9])
                                                            } else {
                                                                None
                                                            };
                                                            if has_outline && *outline_width < 0.5 {
                                                                *outline_width = 1.5;
                                                            }
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if let Some(oc) = outline_color {
                                                            changed |= edit_srgb_rgba(ui, oc);
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(outline_width)
                                                                        .speed(0.1)
                                                                        .range(0.0..=8.0)
                                                                        .prefix("W: "),
                                                                )
                                                                .changed();
                                                        }
                                                    });
                                                    changed |= edit_ui_font(ui, font, &font_list);
                                                }
                                                UiKind::ProgressBar {
                                                    value,
                                                    max,
                                                    fill_color,
                                                    bg_color,
                                                    trail_value,
                                                    trail_color,
                                                    segments,
                                                    slant_deg,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(value)
                                                                    .speed(1.0)
                                                                    .prefix("Val: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(max)
                                                                    .speed(1.0)
                                                                    .range(0.1..=100000.0)
                                                                    .prefix("Max: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Fill:");
                                                        changed |= edit_srgb_rgba(ui, fill_color);
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                    });
                                                    if self.settings.experience_mode != crate::config::ExperienceMode::VibeCoder {
                                                        ui.horizontal(|ui| {
                                                            let mut has_trail = trail_value.is_some();
                                                            if ui.checkbox(&mut has_trail, "Trail").changed() {
                                                                *trail_value = has_trail.then_some(*value);
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            if let Some(tv) = trail_value {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(tv)
                                                                            .speed(1.0)
                                                                            .prefix("T: "),
                                                                    )
                                                                    .changed();
                                                                changed |= edit_srgb_rgba(ui, trail_color);
                                                            }
                                                        });
                                                        ui.horizontal(|ui| {
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(segments)
                                                                        .range(0..=64)
                                                                        .prefix("Seg: "),
                                                                )
                                                                .changed();
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(slant_deg)
                                                                        .speed(0.5)
                                                                        .range(-45.0..=45.0)
                                                                        .prefix("Slant: ")
                                                                        .suffix("°"),
                                                                )
                                                                .changed();
                                                        });
                                                    }
                                                }
                                                UiKind::Keycap {
                                                    key,
                                                    label,
                                                    bg_color,
                                                    border_color,
                                                    text_color,
                                                    font_size,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        ui.label("Key:");
                                                        changed |= ui.text_edit_singleline(key).changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Label:");
                                                        let mut lbl_str = label.clone().unwrap_or_default();
                                                        if ui.text_edit_singleline(&mut lbl_str).changed() {
                                                            *label = (!lbl_str.trim().is_empty()).then_some(lbl_str);
                                                            changed = true;
                                                        }
                                                    });
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(font_size)
                                                                .speed(0.5)
                                                                .range(6.0..=72.0)
                                                                .prefix("Size: "),
                                                        )
                                                        .changed();
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                        ui.label("Border:");
                                                        changed |= edit_srgb_rgba(ui, border_color);
                                                        ui.label("Text:");
                                                        changed |= edit_srgb_rgba(ui, text_color);
                                                    });
                                                }
                                                UiKind::Button {
                                                    text,
                                                    font_size,
                                                    color,
                                                    hover_color,
                                                    text_color,
                                                    event,
                                                    font,
                                                    texture,
                                                    pixel_art,
                                                    nine_slice,
                                                    corner_radius,
                                                    border_color,
                                                    border_width,
                                                    pressed_color,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        ui.label(tr("Text:"));
                                                        changed |=
                                                            ui.text_edit_singleline(text).changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Event:");
                                                        changed |= ui
                                                            .text_edit_singleline(event)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(font_size)
                                                                    .speed(0.5)
                                                                    .range(8.0..=96.0)
                                                                    .prefix(tr("Size: ")),
                                                            )
                                                            .changed();
                                                        changed |= edit_srgb_rgba(ui, color);
                                                        changed |= edit_srgb_rgba(ui, hover_color);
                                                        changed |= edit_srgb_rgba(ui, text_color);
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(border_width)
                                                                    .speed(0.2)
                                                                    .range(0.0..=20.0)
                                                                    .prefix("BorderW: "),
                                                            )
                                                            .changed();
                                                        changed |= edit_srgb_rgba(ui, border_color);
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(corner_radius)
                                                                    .speed(0.5)
                                                                    .range(0.0..=64.0)
                                                                    .prefix("Radius: "),
                                                            )
                                                            .changed();
                                                    });
                                                    let mut has_pressed = pressed_color.is_some();
                                                    ui.horizontal(|ui| {
                                                        if ui.checkbox(&mut has_pressed, "Pressed").changed() {
                                                            *pressed_color = if has_pressed {
                                                                Some([0.2, 0.18, 0.42, 1.0])
                                                            } else {
                                                                None
                                                            };
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                        if let Some(pc) = pressed_color {
                                                            changed |= edit_srgb_rgba(ui, pc);
                                                        }
                                                    });
                                                    changed |= edit_ui_font(ui, font, &font_list);
                                                    let cur_tex = texture
                                                        .as_deref()
                                                        .filter(|s| !s.is_empty())
                                                        .unwrap_or("(solid)");
                                                    egui::ComboBox::from_id_salt("btn_tex_combo")
                                                        .selected_text(cur_tex)
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    texture.is_none(),
                                                                    "(solid)",
                                                                )
                                                                .clicked()
                                                            {
                                                                *texture = None;
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            for path in &texture_list {
                                                                if ui
                                                                    .selectable_label(
                                                                        texture.as_deref()
                                                                            == Some(path.as_str()),
                                                                        path,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    *texture = Some(path.clone());
                                                                    undo_needed = true;
                                                                    changed = true;
                                                                }
                                                            }
                                                        });
                                                    if texture.is_some() {
                                                        changed |= ui
                                                            .checkbox(pixel_art, "Pixel art")
                                                            .changed();
                                                    }
                                                    let mut use_9 = nine_slice.is_some();
                                                    if ui.checkbox(&mut use_9, "9-Slice").changed() {
                                                        *nine_slice = if use_9 {
                                                            Some([8.0, 8.0, 8.0, 8.0])
                                                        } else {
                                                            None
                                                        };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let Some(ns) = nine_slice {
                                                        ui.horizontal(|ui| {
                                                            for (idx, lbl) in
                                                                ["L:", "T:", "R:", "B:"].iter().enumerate()
                                                            {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(
                                                                            &mut ns[idx],
                                                                        )
                                                                        .speed(0.5)
                                                                        .range(0.0..=256.0)
                                                                        .prefix(*lbl),
                                                                    )
                                                                    .changed();
                                                            }
                                                        });
                                                    }
                                                }
                                                UiKind::Image {
                                                    texture,
                                                    color,
                                                    pixel_art,
                                                    sheet_grid,
                                                    frame,
                                                    nine_slice,
                                                } => {
                                                    let cur_tex = if texture.is_empty() {
                                                        "(none)"
                                                    } else {
                                                        texture.as_str()
                                                    };
                                                    egui::ComboBox::from_label("Texture")
                                                        .selected_text(cur_tex)
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    texture.is_empty(),
                                                                    "(none)",
                                                                )
                                                                .clicked()
                                                            {
                                                                texture.clear();
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            for path in &texture_list {
                                                                if ui
                                                                    .selectable_label(
                                                                        texture == path,
                                                                        path,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    *texture = path.clone();
                                                                    undo_needed = true;
                                                                    changed = true;
                                                                }
                                                            }
                                                        });
                                                    ui.horizontal(|ui| {
                                                        changed |= edit_srgb_rgba(ui, color);
                                                        changed |= ui
                                                            .checkbox(pixel_art, "Pixel art")
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut sheet_grid[0])
                                                                    .range(1..=64)
                                                                    .prefix("Cols: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut sheet_grid[1])
                                                                    .range(1..=64)
                                                                    .prefix("Rows: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(frame)
                                                                    .range(0..=4096)
                                                                    .prefix(tr("Frame: ")),
                                                            )
                                                            .changed();
                                                    });
                                                    let mut use_9 = nine_slice.is_some();
                                                    if ui.checkbox(&mut use_9, "9-Slice").changed() {
                                                        *nine_slice = if use_9 {
                                                            Some([8.0, 8.0, 8.0, 8.0])
                                                        } else {
                                                            None
                                                        };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if let Some(ns) = nine_slice {
                                                        ui.horizontal(|ui| {
                                                            for (idx, lbl) in
                                                                ["L:", "T:", "R:", "B:"].iter().enumerate()
                                                            {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(
                                                                            &mut ns[idx],
                                                                        )
                                                                        .speed(0.5)
                                                                        .range(0.0..=256.0)
                                                                        .prefix(*lbl),
                                                                    )
                                                                    .changed();
                                                            }
                                                        });
                                                    }
                                                }
                                                UiKind::HBox {
                                                    spacing,
                                                    padding,
                                                    bg_color,
                                                    ..
                                                }
                                                | UiKind::VBox {
                                                    spacing,
                                                    padding,
                                                    bg_color,
                                                    ..
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(spacing)
                                                                    .speed(0.5)
                                                                    .range(0.0..=200.0)
                                                                    .prefix("Spacing: "),
                                                            )
                                                            .changed();
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                    });
                                                    changed |= edit_padding(ui, padding);
                                                }
                                                UiKind::Margin { padding, bg_color } => {
                                                    ui.horizontal(|ui| {
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                    });
                                                    changed |= edit_padding(ui, padding);
                                                }
                                                UiKind::ScrollContainer {
                                                    scroll_y,
                                                    content_height,
                                                    spacing,
                                                    padding,
                                                    bg_color,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(scroll_y)
                                                                    .speed(1.0)
                                                                    .prefix("Scroll Y: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(content_height)
                                                                    .speed(2.0)
                                                                    .range(0.0..=10000.0)
                                                                    .prefix("Content H: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(spacing)
                                                                    .speed(0.5)
                                                                    .range(0.0..=200.0)
                                                                    .prefix("Spacing: "),
                                                            )
                                                            .changed();
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                    });
                                                    changed |= edit_padding(ui, padding);
                                                }
                                                UiKind::GridContainer {
                                                    columns,
                                                    spacing,
                                                    padding,
                                                    bg_color,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(columns)
                                                                    .range(1..=32)
                                                                    .prefix("Cols: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut spacing[0])
                                                                    .speed(0.5)
                                                                    .prefix("Gap X: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(&mut spacing[1])
                                                                    .speed(0.5)
                                                                    .prefix("Y: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Bg:");
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                    });
                                                    changed |= edit_padding(ui, padding);
                                                }
                                                UiKind::Slider {
                                                    value,
                                                    min,
                                                    max,
                                                    track_color,
                                                    fill_color,
                                                    knob_color,
                                                    event,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(value)
                                                                    .speed(0.05)
                                                                    .prefix("Val: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(min)
                                                                    .speed(0.1)
                                                                    .prefix("Min: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(max)
                                                                    .speed(0.1)
                                                                    .prefix("Max: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Event:");
                                                        changed |= ui
                                                            .text_edit_singleline(event)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= edit_srgb_rgba(ui, track_color);
                                                        changed |= edit_srgb_rgba(ui, fill_color);
                                                        changed |= edit_srgb_rgba(ui, knob_color);
                                                    });
                                                }
                                                UiKind::Toggle {
                                                    checked,
                                                    label,
                                                    font_size,
                                                    box_color,
                                                    check_color,
                                                    text_color,
                                                    event,
                                                    font,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        changed |= ui
                                                            .checkbox(checked, "Checked")
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(font_size)
                                                                    .range(6.0..=96.0)
                                                                    .prefix("Px: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Label:");
                                                        changed |= ui
                                                            .text_edit_singleline(label)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Event:");
                                                        changed |= ui
                                                            .text_edit_singleline(event)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= edit_srgb_rgba(ui, box_color);
                                                        changed |= edit_srgb_rgba(ui, check_color);
                                                        changed |= edit_srgb_rgba(ui, text_color);
                                                    });
                                                    let _ = font;
                                                }
                                                UiKind::TextInput {
                                                    text,
                                                    placeholder,
                                                    font_size,
                                                    bg_color,
                                                    border_color,
                                                    text_color,
                                                    event,
                                                    font,
                                                    max_len,
                                                } => {
                                                    ui.horizontal(|ui| {
                                                        ui.label(tr("Text:"));
                                                        changed |= ui
                                                            .text_edit_singleline(text)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Hint:");
                                                        changed |= ui
                                                            .text_edit_singleline(placeholder)
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label("Event:");
                                                        changed |= ui
                                                            .text_edit_singleline(event)
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(max_len)
                                                                    .range(1..=512)
                                                                    .prefix("Max: "),
                                                            )
                                                            .changed();
                                                        changed |= ui
                                                            .add(
                                                                egui::DragValue::new(font_size)
                                                                    .range(6.0..=96.0)
                                                                    .prefix("Px: "),
                                                            )
                                                            .changed();
                                                    });
                                                    ui.horizontal(|ui| {
                                                        changed |= edit_srgb_rgba(ui, bg_color);
                                                        changed |= edit_srgb_rgba(ui, border_color);
                                                        changed |= edit_srgb_rgba(ui, text_color);
                                                    });
                                                    let _ = font;
                                                }
                                            }
                                            if !is_vibe {
                                                egui::CollapsingHeader::new(tr("Advanced"))
                                                    .default_open(is_expert)
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            changed |= ui
                                                                .add(
                                                                    egui::DragValue::new(&mut u.letter_spacing)
                                                                        .speed(0.1)
                                                                        .range(-4.0..=24.0)
                                                                        .prefix("Track: "),
                                                                )
                                                                .changed();
                                                            changed |= ui
                                                                .checkbox(&mut u.tabular_nums, "Tabular Nums")
                                                                .changed();
                                                        });
                                                        ui.horizontal_wrapped(|ui| {
                                                            let mut has_sh = u.text_shadow.is_some();
                                                            if ui.checkbox(&mut has_sh, "Text Shadow").changed() {
                                                                u.text_shadow = has_sh.then_some(flopr_core::UiTextShadow::default());
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            if let Some(sh) = u.text_shadow.as_mut() {
                                                                changed |= edit_srgb_rgba(ui, &mut sh.color);
                                                                changed |= edit_vec2(ui, "Off", &mut sh.offset, 0.5);
                                                            }
                                                        });
                                                        ui.horizontal_wrapped(|ui| {
                                                            let mut has_ol = u.text_outline.is_some();
                                                            if ui.checkbox(&mut has_ol, "Text Outline").changed() {
                                                                u.text_outline = has_ol.then_some(flopr_core::UiTextOutline::default());
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            if let Some(ol) = u.text_outline.as_mut() {
                                                                changed |= edit_srgb_rgba(ui, &mut ol.color);
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(&mut ol.width)
                                                                            .speed(0.1)
                                                                            .range(0.0..=8.0)
                                                                            .prefix("W: "),
                                                                    )
                                                                    .changed();
                                                            }
                                                        });
                                                        ui.horizontal_wrapped(|ui| {
                                                            let mut has_w3d = u.world_anchor_3d.is_some();
                                                            if ui.checkbox(&mut has_w3d, "World Anchor 3D").changed() {
                                                                u.world_anchor_3d = has_w3d.then_some([0.0, 1.5, 0.0]);
                                                                undo_needed = true;
                                                                changed = true;
                                                            }
                                                            if let Some(pos) = u.world_anchor_3d.as_mut() {
                                                                changed |= edit_vec3(ui, "Pos", pos, 0.1);
                                                            }
                                                        });
                                                        ui.horizontal(|ui| {
                                                            ui.label("Anchor Entity:");
                                                            let mut ent_str = u.world_anchor_entity.clone().unwrap_or_default();
                                                            if ui.text_edit_singleline(&mut ent_str).changed() {
                                                                u.world_anchor_entity = (!ent_str.trim().is_empty()).then_some(ent_str);
                                                                changed = true;
                                                            }
                                                        });
                                                        if u.world_anchor_entity.is_some() || u.world_anchor_3d.is_some() {
                                                            changed |= edit_vec3(ui, "Anchor Off", &mut u.world_anchor_offset, 0.1);
                                                        }
                                                    });
                                            }
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.ui = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.shape2d.is_some() {
                                egui::CollapsingHeader::new(heading("Shape2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut sh) = data.shape2d {
                                            let kind_lbl = match sh.kind {
                                                ShapeKind2D::Rect { .. } => "Rect",
                                                ShapeKind2D::Circle { .. } => "Circle",
                                                ShapeKind2D::Ring { .. } => "Ring",
                                                ShapeKind2D::Polygon { .. } => "Polygon",
                                                ShapeKind2D::Star { .. } => "Star",
                                                ShapeKind2D::Polyline { .. } => "Polyline",
                                            };
                                            egui::ComboBox::from_label("Shape")
                                                .selected_text(kind_lbl)
                                                .show_ui(ui, |ui| {
                                                    if ui.selectable_label(matches!(sh.kind, ShapeKind2D::Rect { .. }), "Rect").clicked() {
                                                        sh.kind = ShapeKind2D::Rect { size: [160.0, 160.0], corner_radius: 16.0 };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if ui.selectable_label(matches!(sh.kind, ShapeKind2D::Circle { .. }), "Circle").clicked() {
                                                        sh.kind = ShapeKind2D::Circle { radius: 80.0, segments: 48 };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if ui.selectable_label(matches!(sh.kind, ShapeKind2D::Ring { .. }), "Ring").clicked() {
                                                        sh.kind = ShapeKind2D::Ring { outer_radius: 90.0, inner_radius: 60.0, segments: 48 };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if ui.selectable_label(matches!(sh.kind, ShapeKind2D::Polygon { .. }), "Polygon").clicked() {
                                                        sh.kind = ShapeKind2D::Polygon { radius: 80.0, sides: 6 };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                    if ui.selectable_label(matches!(sh.kind, ShapeKind2D::Star { .. }), "Star").clicked() {
                                                        sh.kind = ShapeKind2D::Star { outer_radius: 88.0, inner_radius: 40.0, points: 5 };
                                                        undo_needed = true;
                                                        changed = true;
                                                    }
                                                });
                                            match &mut sh.kind {
                                                ShapeKind2D::Rect { size, corner_radius } => {
                                                    changed |= edit_vec2(ui, "Size", size, 1.0);
                                                    changed |= ui.add(egui::DragValue::new(corner_radius).range(0.0..=200.0).speed(0.5).prefix("Radius: ")).changed();
                                                }
                                                ShapeKind2D::Circle { radius, segments } => {
                                                    changed |= ui.add(egui::DragValue::new(radius).range(1.0..=1000.0).speed(1.0).prefix("Radius: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(segments).range(8..=128).prefix("Segments: ")).changed();
                                                }
                                                ShapeKind2D::Ring { outer_radius, inner_radius, segments } => {
                                                    changed |= ui.add(egui::DragValue::new(outer_radius).range(2.0..=1000.0).speed(1.0).prefix("Outer: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(inner_radius).range(0.0..=999.0).speed(1.0).prefix("Inner: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(segments).range(8..=128).prefix("Segments: ")).changed();
                                                }
                                                ShapeKind2D::Polygon { radius, sides } => {
                                                    changed |= ui.add(egui::DragValue::new(radius).range(1.0..=1000.0).speed(1.0).prefix("Radius: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(sides).range(3..=64).prefix("Sides: ")).changed();
                                                }
                                                ShapeKind2D::Star { outer_radius, inner_radius, points } => {
                                                    changed |= ui.add(egui::DragValue::new(outer_radius).range(2.0..=1000.0).speed(1.0).prefix("Outer: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(inner_radius).range(1.0..=999.0).speed(1.0).prefix("Inner: ")).changed();
                                                    changed |= ui.add(egui::DragValue::new(points).range(3..=32).prefix("Points: ")).changed();
                                                }
                                                ShapeKind2D::Polyline { points, closed } => {
                                                    ui.label(format!("Points: {}", points.len()));
                                                    changed |= ui.checkbox(closed, "Closed").changed();
                                                }
                                            }
                                            ui.horizontal(|ui| {
                                                ui.label("Fill:");
                                                changed |= edit_srgb_rgba(ui, &mut sh.fill_color);
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Stroke:");
                                                changed |= edit_srgb_rgba(ui, &mut sh.stroke_color);
                                            });
                                            changed |= ui.add(egui::DragValue::new(&mut sh.stroke_width).range(0.0..=64.0).speed(0.25).prefix("Stroke W: ")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut sh.trim_start, 0.0..=1.0).text("Trim Start")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut sh.trim_end, 0.0..=1.0).text("Trim End")).changed();
                                            changed |= ui.add(egui::DragValue::new(&mut sh.trim_offset).speed(0.01).prefix("Trim Offset: ")).changed();
                                            changed |= ui.add(egui::DragValue::new(&mut sh.layer).prefix(tr("Layer: "))).changed();
                                            changed |= ui.checkbox(&mut sh.visible, tr("Visible")).changed();
                                        }
                                        if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                                            data.shape2d = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.mesh.is_some() {
                                egui::CollapsingHeader::new(heading("Mesh3D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut m) = data.mesh {
                                            changed |= crate::editor3d::inspector3d::draw_mesh3d_inspector(
                                                ui,
                                                m,
                                                &texture_list,
                                            );
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.mesh = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            let asset_slots = data
                                .mesh
                                .as_ref()
                                .filter(|m| m.kind == flopr_core::MeshKind::Asset)
                                .and_then(|m| m.asset_path.as_deref())
                                .and_then(|ap| {
                                    self.gpu
                                        .as_ref()
                                        .and_then(|g| g.scene_renderer.gltf_material_slots(ap))
                                });
                            let mut edit_id = self.inspector_edit;
                            crate::editor3d::inspector3d::draw_extra_3d_components(
                                ui,
                                &self.runtime.world,
                                &mut data,
                                &texture_list,
                                asset_slots.as_deref(),
                                exp_mode,
                                &mut edit_id,
                                &mut undo_needed,
                                &mut changed,
                            );
                            self.inspector_edit = edit_id;

                            if data.velocity.is_some() {
                                egui::CollapsingHeader::new(heading("Velocity", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut vel) = data.velocity {
                                            changed |=
                                                edit_vec3(ui, "Linear", &mut vel.linear, 0.5);
                                            changed |=
                                                edit_vec3(ui, "Angular", &mut vel.angular_deg, 1.0);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.velocity = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.collider2d.is_some() {
                                egui::CollapsingHeader::new(heading("Collider2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut col) = data.collider2d {
                                            let is_circle =
                                                matches!(col.shape, ColliderShape2D::Circle { .. });
                                            ui.horizontal(|ui| {
                                                ui.label("Shape:");
                                                if ui.selectable_label(!is_circle, "Box").clicked()
                                                    && is_circle
                                                {
                                                    col.shape = ColliderShape2D::Box;
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                                if ui
                                                    .selectable_label(is_circle, "Circle")
                                                    .clicked()
                                                    && !is_circle
                                                {
                                                    let r = col.half_extents[0]
                                                        .max(col.half_extents[1])
                                                        .max(1.0);
                                                    col.shape =
                                                        ColliderShape2D::Circle { radius: r };
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                            match &mut col.shape {
                                                ColliderShape2D::Box => {
                                                    changed |= edit_vec2(
                                                        ui,
                                                        "HalfExt",
                                                        &mut col.half_extents,
                                                        0.5,
                                                    );
                                                }
                                                ColliderShape2D::Circle { radius } => {
                                                    changed |= ui
                                                        .add(
                                                            egui::DragValue::new(radius)
                                                                .speed(0.5)
                                                                .range(0.5..=2000.0)
                                                                .prefix("Radius: "),
                                                        )
                                                        .changed();
                                                }
                                            }
                                            changed |=
                                                edit_vec2(ui, "Offset", &mut col.offset, 0.5);
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .checkbox(&mut col.is_static, "Static")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut col.is_trigger, "Trigger")
                                                    .changed();
                                                changed |= ui
                                                    .checkbox(&mut col.is_one_way, "One-way")
                                                    .changed();
                                                changed |=
                                                    ui.checkbox(&mut col.ccd, "CCD").changed();
                                            });
                                            changed |= ui
                                                .add(
                                                    egui::DragValue::new(&mut col.restitution)
                                                        .speed(0.02)
                                                        .range(0.0..=1.0)
                                                        .prefix(tr("Restitution: ")),
                                                )
                                                .changed();
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut col.layer)
                                                            .prefix(tr("Layer: ")),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut col.mask)
                                                            .prefix("Mask: "),
                                                    )
                                                    .changed();
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.collider2d = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.rigidbody2d.is_some() {
                                egui::CollapsingHeader::new(heading("RigidBody2D", 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut rb) = data.rigidbody2d {
                                            changed |= ui
                                                .add(
                                                    egui::DragValue::new(&mut rb.gravity_scale)
                                                        .speed(0.05)
                                                        .prefix("GravityScale: "),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::DragValue::new(&mut rb.drag)
                                                        .speed(0.1)
                                                        .range(0.0..=50.0)
                                                        .prefix("Drag: "),
                                                )
                                                .changed();
                                            changed |= ui
                                                .add(
                                                    egui::DragValue::new(&mut rb.max_speed)
                                                        .speed(5.0)
                                                        .range(0.0..=5000.0)
                                                        .prefix("MaxSpeed: "),
                                                )
                                                .changed();
                                            ui.horizontal(|ui| {
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut rb.mass)
                                                            .speed(0.05)
                                                            .range(0.01..=1000.0)
                                                            .prefix(tr("Mass: ")),
                                                    )
                                                    .changed();
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut rb.friction)
                                                            .speed(0.02)
                                                            .range(0.0..=2.0)
                                                            .prefix(tr("Friction: ")),
                                                    )
                                                    .changed();
                                            });
                                            ui.label(format!("Grounded: {}", rb.is_grounded));
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.rigidbody2d = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }

                            if data.script.is_some() {
                                egui::CollapsingHeader::new(heading(tr("Script (Rhai)"), 14.0))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        if let Some(ref mut sc) = data.script {
                                            egui::ComboBox::from_label("Script")
                                                .selected_text(&sc.path)
                                                .show_ui(ui, |ui| {
                                                    for p in &script_list {
                                                        if ui
                                                            .selectable_label(sc.path == *p, p)
                                                            .clicked()
                                                        {
                                                            sc.path = p.clone();
                                                            undo_needed = true;
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            changed |=
                                                ui.text_edit_singleline(&mut sc.path).changed();
                                            if ui.button(tr("Edit Script")).clicked() {
                                                self.open_script_in_editor(&sc.path.clone());
                                            }

                                            ui.strong("Script Params");
                                            let mut remove_key: Option<String> = None;
                                            let keys: Vec<String> =
                                                sc.params.keys().cloned().collect();
                                            for k in keys {
                                                if let Some(val) = sc.params.get_mut(&k) {
                                                    ui.horizontal(|ui| {
                                                        ui.label(format!("{k}:"));
                                                        match val {
                                                            ScriptValue::Float(v) => {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(v)
                                                                            .speed(0.5),
                                                                    )
                                                                    .changed();
                                                            }
                                                            ScriptValue::Int(v) => {
                                                                changed |= ui
                                                                    .add(
                                                                        egui::DragValue::new(v)
                                                                            .speed(1.0),
                                                                    )
                                                                    .changed();
                                                            }
                                                            ScriptValue::Bool(v) => {
                                                                changed |=
                                                                    ui.checkbox(v, "").changed();
                                                            }
                                                            ScriptValue::String(s) => {
                                                                changed |= ui
                                                                    .text_edit_singleline(s)
                                                                    .changed();
                                                            }
                                                            ScriptValue::Array(items) => {
                                                                ui.weak(format!(
                                                                    "[Array ({})]",
                                                                    items.len()
                                                                ));
                                                            }
                                                            ScriptValue::Map(entries) => {
                                                                ui.weak(format!(
                                                                    "{{Map ({})}}",
                                                                    entries.len()
                                                                ));
                                                            }
                                                        }
                                                        if ui.small_button("X").clicked() {
                                                            remove_key = Some(k);
                                                        }
                                                    });
                                                }
                                            }
                                            if let Some(rk) = remove_key {
                                                sc.params.remove(&rk);
                                                undo_needed = true;
                                                changed = true;
                                            }

                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut self.new_param_key,
                                                    )
                                                    .desired_width(85.0)
                                                    .hint_text("param"),
                                                );
                                                egui::ComboBox::from_id_salt("new_param_kind")
                                                    .selected_text(self.new_param_kind.label())
                                                    .width(65.0)
                                                    .show_ui(ui, |ui| {
                                                        for kind in [
                                                            ParamKind::Float,
                                                            ParamKind::Int,
                                                            ParamKind::Bool,
                                                            ParamKind::String,
                                                        ] {
                                                            ui.selectable_value(
                                                                &mut self.new_param_kind,
                                                                kind,
                                                                kind.label(),
                                                            );
                                                        }
                                                    });
                                                if ui.button("+").clicked()
                                                    && !self.new_param_key.trim().is_empty()
                                                {
                                                    let val = match self.new_param_kind {
                                                        ParamKind::Float => ScriptValue::Float(0.0),
                                                        ParamKind::Int => ScriptValue::Int(0),
                                                        ParamKind::Bool => ScriptValue::Bool(false),
                                                        ParamKind::String => {
                                                            ScriptValue::String(String::new())
                                                        }
                                                    };
                                                    sc.params.insert(
                                                        self.new_param_key.trim().to_string(),
                                                        val,
                                                    );
                                                    self.new_param_key.clear();
                                                    undo_needed = true;
                                                    changed = true;
                                                }
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr("Remove"))
                                                    .frame_when_inactive(false),
                                            )
                                            .clicked()
                                        {
                                            data.script = None;
                                            undo_needed = true;
                                            changed = true;
                                        }
                                    });
                            }
                        })
                });

                if undo_needed {
                    self.push_undo();
                }
                if changed {
                    let _ = self.runtime.world.update_entity_data(data);
                    self.scene_dirty = true;
                }
            });
    }

    fn draw_scene_inspector(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.runtime.world.playing {
                    ui.disable();
                }
                let mut light2d_ambient = self.runtime.world.light2d_ambient;
                let mut post_process = self.runtime.world.post_process;
                let mut ambient_color = self.runtime.world.ambient_color;
                let mut light_dir = self.runtime.world.light_dir;
                let mut changed = false;
                let mut undo_needed = false;

                let is_vibe = self.settings.experience_mode == crate::config::ExperienceMode::VibeCoder;
                let is_expert = self.settings.experience_mode == crate::config::ExperienceMode::Expert;
                egui::CollapsingHeader::new(heading(tr("2D Lighting"), 14.0))
                    .default_open(true)
                    .show(ui, |ui| {
                        let mut enabled = light2d_ambient.is_some();
                        if ui.checkbox(&mut enabled, tr("Enable 2D Lightmap")).changed() {
                            light2d_ambient = if enabled {
                                Some([0.16, 0.18, 0.26, 1.0])
                            } else {
                                None
                            };
                            undo_needed = true;
                            changed = true;
                        }
                        if let Some(ref mut amb) = light2d_ambient {
                            ui.horizontal(|ui| {
                                ui.weak("Ambient:");
                                changed |= edit_srgb_rgba(ui, amb);
                            });
                        }
                    });

                if !is_vibe {
                    egui::CollapsingHeader::new(heading(tr("Post-Processing"), 14.0))
                        .default_open(is_expert)
                        .show(ui, |ui| {
                            for (label, val, speed, range) in [
                                ("Bloom Int: ", &mut post_process.bloom_intensity, 0.02, 0.0..=5.0),
                                ("Bloom Thr: ", &mut post_process.bloom_threshold, 0.02, 0.0..=1.0),
                                ("Vignette: ", &mut post_process.vignette, 0.02, 0.0..=2.0),
                                (
                                    "Chromatic: ",
                                    &mut post_process.chromatic_aberration,
                                    0.001,
                                    -0.1..=0.1,
                                ),
                            ] {
                                let resp = ui.add(
                                    egui::DragValue::new(val)
                                        .speed(speed)
                                        .range(range)
                                        .prefix(label),
                                );
                                changed |= resp.changed();
                                undo_needed |= self.track_inspector_edit(&resp);
                            }
                            ui.horizontal(|ui| {
                                ui.weak(tr("Tint:"));
                                changed |= edit_srgb_rgba(ui, &mut post_process.tint);
                            });
                        });

                    egui::CollapsingHeader::new(heading(tr("Global / 3D Light"), 14.0))
                        .default_open(is_expert)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.weak("Ambient:");
                                changed |= edit_srgb_rgb(ui, &mut ambient_color);
                            });
                            changed |= edit_vec3(ui, "LightDir", &mut light_dir, 0.05);
                        });
                }

                if undo_needed {
                    self.push_undo();
                }
                if changed {
                    self.runtime.world.light2d_ambient = light2d_ambient;
                    self.runtime.world.post_process = post_process;
                    self.runtime.world.ambient_color = ambient_color;
                    self.runtime.world.light_dir = light_dir;
                    self.scene_dirty = true;
                }
                crate::editor3d::inspector3d::draw_environment3d_inspector(self, ui);
            });
    }

    fn draw_inspector_actions(&mut self, ui: &mut egui::Ui, data: &mut EntityData) -> bool {
        let mut changed = false;
        egui::Panel::bottom("inspector_actions")
            .exact_size(36.0)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui.separator();
                ui.add_enabled_ui(!self.runtime.world.playing, |ui| {
                    let (_, save) = egui::Sides::new().show(
                        ui,
                        |ui| {
                            ui.menu_button((Icon::Plus.atom(), "Add Component"), |ui| {
                                let mut all_opts = vec![
                                    ("Sprite2D", data.sprite.is_none()),
                                    ("Shape2D", data.shape2d.is_none()),
                                    ("SpriteAnimation", data.animation.is_none()),
                                    ("AnimationPlayer", data.anim_player.is_none()),
                                    ("TileMap2D", data.tilemap.is_none()),
                                    ("ParticleEmitter2D", data.particles.is_none()),
                                    ("PointLight2D", data.light2d.is_none()),
                                    ("UiElement", data.ui.is_none()),
                                    ("Mesh3D", data.mesh.is_none()),
                                ];
                                all_opts.extend(
                                    crate::editor3d::inspector3d::add_component_3d_options(data),
                                );
                                all_opts.extend([
                                    ("Velocity", data.velocity.is_none()),
                                    ("Collider2D", data.collider2d.is_none()),
                                    ("RigidBody2D", data.rigidbody2d.is_none()),
                                    ("Camera", data.camera.is_none()),
                                    ("Script (Rhai)", data.script.is_none()),
                                ]);
                                let mut options = all_opts
                                    .into_iter()
                                    .filter(|&(_, missing)| missing)
                                    .peekable();
                                if options.peek().is_none() {
                                    ui.weak(tr("All components are attached"));
                                }
                                for (label, _) in options {
                                    if !ui.button(label).clicked() {
                                        continue;
                                    }
                                    match label {
                                        "Sprite2D" => data.sprite = Some(Sprite2D::default()),
                                        "Shape2D" => data.shape2d = Some(Shape2D::default()),
                                        "SpriteAnimation" => {
                                            data.animation = Some(SpriteAnimation::default())
                                        }
                                        "AnimationPlayer" => {
                                            data.anim_player = Some(AnimationPlayer::default())
                                        }
                                        "TileMap2D" => data.tilemap = Some(TileMap2D::default()),
                                        "ParticleEmitter2D" => {
                                            data.particles = Some(ParticleEmitter2D::default())
                                        }
                                        "PointLight2D" => {
                                            data.light2d = Some(PointLight2D::default())
                                        }
                                        "UiElement" => data.ui = Some(UiElement::default()),
                                        "Mesh3D" => data.mesh = Some(Mesh3D::default()),
                                        "Velocity" => data.velocity = Some(Velocity::default()),
                                        "Collider2D" => {
                                            data.collider2d = Some(Collider2D::default())
                                        }
                                        "RigidBody2D" => {
                                            data.rigidbody2d = Some(RigidBody2D::default())
                                        }
                                        "Camera" => data.camera = Some(Camera::default()),
                                        "Script (Rhai)" => {
                                            let (_, scripts, _, _, _) =
                                                self.collect_project_assets();
                                            let path =
                                                scripts.into_iter().next().unwrap_or_else(|| {
                                                    String::from("scripts/player.rhai")
                                                });
                                            data.script = Some(Script {
                                                path,
                                                params: BTreeMap::new(),
                                            });
                                        }
                                        _ => {
                                            if !crate::editor3d::inspector3d::apply_add_component_3d(data, label) {
                                                continue;
                                            }
                                        }
                                    }
                                    changed = true;
                                    ui.close();
                                    break;
                                }
                            });
                        },
                        |ui| {
                            icon_button(ui, Icon::Save, "Save object as prefab", true, false)
                                .clicked()
                        },
                    );
                    if save {
                        let sanitized: String = data
                            .name
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || c == '_' {
                                    c.to_ascii_lowercase()
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        let path = format!("prefabs/{sanitized}.ron");
                        match self.runtime.world.save_prefab(data.id, &path) {
                            Ok(saved) => self.runtime.world.log(
                                LogLevel::Info,
                                "editor",
                                format!("Saved prefab {}", saved.display()),
                            ),
                            Err(err) => self.runtime.world.log(
                                LogLevel::Error,
                                "editor",
                                format!("Save prefab failed: {err}"),
                            ),
                        }
                    }
                });
            });
        changed
    }

    fn track_inspector_edit(&mut self, response: &egui::Response) -> bool {
        if !response.changed() || self.inspector_edit == Some(response.id) {
            return false;
        }
        self.inspector_edit = Some(response.id);
        true
    }
}

pub(crate) fn edit_vec3(ui: &mut egui::Ui, label: &str, v: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(format!("{label}:"));
        changed |= ui
            .add(egui::DragValue::new(&mut v[0]).speed(speed).prefix("x:"))
            .changed();
        changed |= ui
            .add(egui::DragValue::new(&mut v[1]).speed(speed).prefix("y:"))
            .changed();
        changed |= ui
            .add(egui::DragValue::new(&mut v[2]).speed(speed).prefix("z:"))
            .changed();
    });
    changed
}

pub(crate) fn edit_vec2(ui: &mut egui::Ui, label: &str, v: &mut [f32; 2], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(format!("{label}:"));
        changed |= ui
            .add(egui::DragValue::new(&mut v[0]).speed(speed).prefix("x:"))
            .changed();
        changed |= ui
            .add(egui::DragValue::new(&mut v[1]).speed(speed).prefix("y:"))
            .changed();
    });
    changed
}

fn edit_padding(ui: &mut egui::Ui, pad: &mut [f32; 4]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Pad:");
        for (lbl, val) in ["L:", "T:", "R:", "B:"].into_iter().zip(pad.iter_mut()) {
            changed |= ui
                .add(
                    egui::DragValue::new(val)
                        .speed(0.5)
                        .range(0.0..=200.0)
                        .prefix(lbl),
                )
                .changed();
        }
    });
    changed
}

/// Edits an sRGB `[f32; 4]` engine color via `egui`'s sRGBA widget (`color_edit_button_srgba`,
/// never `rgba_unmultiplied`, to avoid gamma mismatch in the inspector).
pub(crate) fn edit_srgb_rgba(ui: &mut egui::Ui, c: &mut [f32; 4]) -> bool {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut srgba = egui::Color32::from_rgba_unmultiplied(
        to_u8(c[0]),
        to_u8(c[1]),
        to_u8(c[2]),
        to_u8(c[3]),
    );
    if ui.color_edit_button_srgba(&mut srgba).changed() {
        c[0] = srgba.r() as f32 / 255.0;
        c[1] = srgba.g() as f32 / 255.0;
        c[2] = srgba.b() as f32 / 255.0;
        c[3] = srgba.a() as f32 / 255.0;
        return true;
    }
    false
}

/// Edits an sRGB `[f32; 3]` engine color via `egui`'s sRGB widget.
pub(crate) fn edit_srgb_rgb(ui: &mut egui::Ui, c: &mut [f32; 3]) -> bool {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut srgb = [to_u8(c[0]), to_u8(c[1]), to_u8(c[2])];
    if ui.color_edit_button_srgb(&mut srgb).changed() {
        c[0] = srgb[0] as f32 / 255.0;
        c[1] = srgb[1] as f32 / 255.0;
        c[2] = srgb[2] as f32 / 255.0;
        return true;
    }
    false
}

fn edit_ui_font(ui: &mut egui::Ui, font: &mut Option<String>, fonts: &[String]) -> bool {
    let mut changed = false;
    let cur = font.as_deref().unwrap_or("(Project Default)");
    egui::ComboBox::from_id_salt("ui_font_combo")
        .selected_text(cur)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(font.is_none(), "(Project Default)")
                .clicked()
            {
                *font = None;
                changed = true;
            }
            if ui
                .selectable_label(font.as_deref() == Some("system"), "system")
                .clicked()
            {
                *font = Some(String::from("system"));
                changed = true;
            }
            for f in fonts {
                if ui
                    .selectable_label(font.as_deref() == Some(f.as_str()), f)
                    .clicked()
                {
                    *font = Some(f.clone());
                    changed = true;
                }
            }
        });
    changed
}
