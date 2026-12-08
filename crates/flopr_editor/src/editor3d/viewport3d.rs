use crate::editor3d::gizmo3d::handle_gizmo_3d;
use crate::editor3d::picking3d::pick_scene_3d;
use crate::{EditorApp, SceneTool};
use glam::Vec3;

impl EditorApp {
    pub(crate) fn handle_scene_view_3d(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let primary = egui::PointerButton::Primary;
        let secondary = egui::PointerButton::Secondary;
        let middle = egui::PointerButton::Middle;
        let rect = response.rect;
        let pan_tool = self.scene_tool == SceneTool::Pan && self.use_editor_camera;

        if self.use_editor_camera {
            let rmb_down = response.dragged_by(secondary)
                || (response.hovered() && ui.input(|i| i.pointer.button_down(secondary)));
            let alt_down = ui.input(|i| i.modifiers.alt);
            let scroll = if response.hovered() {
                ui.input(|i| i.smooth_scroll_delta.y)
            } else {
                0.0
            };

            if rmb_down {
                let (mut eye, fwd, right, up) = self.editor_3d.eye_and_basis(
                    self.cam_3d_target,
                    self.cam_3d_yaw,
                    self.cam_3d_pitch,
                    self.cam_3d_distance,
                );
                let move_vec = ui.input(|i| {
                    let mut m = Vec3::ZERO;
                    if i.key_down(egui::Key::W) {
                        m += fwd;
                    }
                    if i.key_down(egui::Key::S) {
                        m -= fwd;
                    }
                    if i.key_down(egui::Key::D) {
                        m += right;
                    }
                    if i.key_down(egui::Key::A) {
                        m -= right;
                    }
                    if i.key_down(egui::Key::E) || i.key_down(egui::Key::Space) {
                        m += up;
                    }
                    if i.key_down(egui::Key::Q) {
                        m -= up;
                    }
                    m
                });

                if scroll.abs() > 0.0 {
                    self.editor_3d.fly_speed =
                        (self.editor_3d.fly_speed * (scroll * 0.002).exp()).clamp(0.5, 80.0);
                }

                if move_vec.length_squared() > 1e-5 {
                    if !self.editor_3d.fly_mode {
                        self.editor_3d.fly_mode = true;
                        self.editor_3d.fly_pos = eye.to_array();
                    }
                    let boost = if ui.input(|i| i.modifiers.shift) {
                        2.5
                    } else {
                        1.0
                    };
                    let dt = self.last_dt.clamp(0.001, 0.05);
                    eye += move_vec.normalize() * (self.editor_3d.fly_speed * boost * dt);
                    self.editor_3d.fly_pos = eye.to_array();
                    self.cam_3d_target = (eye + fwd * self.cam_3d_distance.max(2.0)).to_array();
                }

                if response.dragged_by(secondary) {
                    let delta = response.drag_delta();
                    self.cam_3d_yaw -= delta.x * 0.006;
                    self.cam_3d_pitch = (self.cam_3d_pitch + delta.y * 0.006).clamp(-1.48, 1.48);
                }
            } else {
                if self.editor_3d.fly_mode {
                    let (eye, fwd, _, _) = self.editor_3d.eye_and_basis(
                        self.cam_3d_target,
                        self.cam_3d_yaw,
                        self.cam_3d_pitch,
                        self.cam_3d_distance,
                    );
                    self.cam_3d_target = (eye + fwd * self.cam_3d_distance.max(2.0)).to_array();
                    self.editor_3d.fly_mode = false;
                }
                if scroll != 0.0 {
                    self.zoom_view((scroll * 0.002).exp());
                }
                if alt_down && response.dragged_by(primary) {
                    let delta = response.drag_delta();
                    self.cam_3d_yaw -= delta.x * 0.007;
                    self.cam_3d_pitch = (self.cam_3d_pitch + delta.y * 0.007).clamp(-1.48, 1.48);
                } else if response.dragged_by(middle) || (pan_tool && response.dragged_by(primary)) {
                    let delta = response.drag_delta();
                    let (_, _, right, up) = self.editor_3d.eye_and_basis(
                        self.cam_3d_target,
                        self.cam_3d_yaw,
                        self.cam_3d_pitch,
                        self.cam_3d_distance,
                    );
                    let pan_scale = self.cam_3d_distance.max(1.0) * 0.0018;
                    let shift = -right * (delta.x * pan_scale) + up * (delta.y * pan_scale);
                    let tgt = Vec3::from_array(self.cam_3d_target) + shift;
                    self.cam_3d_target = tgt.to_array();
                }
            }

            if ui.input(|i| i.key_pressed(egui::Key::F))
                && !ui.ctx().egui_wants_keyboard_input()
                && let Some(sel_id) = self.selected_id
                && let Some(ent) = self.runtime.world.get_entity_data(sel_id)
            {
                self.editor_3d.fly_mode = false;
                self.cam_3d_target = ent.transform.position;
            }
        }

        if self.runtime.world.playing || pan_tool {
            self.editor_3d.gizmo_drag = None;
            return;
        }

        if matches!(
            self.scene_tool,
            SceneTool::Move | SceneTool::Rotate | SceneTool::Scale
        ) && handle_gizmo_3d(self, ui, response)
        {
            return;
        }

        if response.clicked_by(primary)
            && !ui.input(|i| i.modifiers.alt)
            && let Some(pos) = response.interact_pointer_pos()
        {
            pick_scene_3d(self, ui, rect, pos);
        }
    }
}
