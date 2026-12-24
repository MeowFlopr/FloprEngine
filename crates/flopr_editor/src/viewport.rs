use crate::locale::tr;
use crate::icon::{Icon, icon_button};
use crate::theme::{self, draw_segmented_group, show_floating_pill, with_alpha};
use crate::{
    ACCENT, BORDER, EditorApp, EntityDrag, GizmoAxis, GizmoDrag, SceneTool, TileBrushMode,
    ViewportTab, editor_panel, editor_tab,
};
use egui::{Color32, TextureId, Vec2};
use flopr_core::{TileMap2D, ViewMode};

impl EditorApp {
    pub(crate) fn viewport_world_position(
        &self,
        rect: egui::Rect,
        pos: egui::Pos2,
        editor_camera: bool,
    ) -> [f32; 2] {
        let local = pos - rect.min;
        let pixels = [
            local.x * self.viewport_size[0] as f32 / rect.width(),
            local.y * self.viewport_size[1] as f32 / rect.height(),
        ];
        let camera = (editor_camera && self.use_editor_camera)
            .then_some((self.cam_2d_center, self.cam_2d_zoom));
        self.runtime
            .world
            .screen_to_world_2d(pixels, self.viewport_size, camera)
    }

    pub(crate) fn world_to_viewport_position(
        &self,
        rect: egui::Rect,
        world_xy: [f32; 2],
        editor_camera: bool,
    ) -> egui::Pos2 {
        let w = self.viewport_size[0].max(1) as f32;
        let h = self.viewport_size[1].max(1) as f32;
        let (center, zoom) = if editor_camera && self.use_editor_camera {
            (self.cam_2d_center, self.cam_2d_zoom.max(0.05))
        } else if let Some((tr, cam)) = self.runtime.world.active_camera() {
            match cam.mode {
                flopr_core::CameraMode::Ortho2D { zoom } => {
                    ([tr.position[0], tr.position[1]], zoom.max(0.05))
                }
                flopr_core::CameraMode::Perspective3D { .. }
                | flopr_core::CameraMode::Ortho3D { .. } => ([0.0, 0.0], 1.0),
            }
        } else {
            ([0.0, 0.0], 1.0)
        };
        let half_h = (h * 0.5) / zoom;
        let half_w = half_h * (w / h);
        let ndc_x = (world_xy[0] - center[0]) / half_w;
        let ndc_y = (world_xy[1] - center[1]) / half_h;
        let sx = (ndc_x + 1.0) * 0.5 * rect.width();
        let sy = (1.0 - ndc_y) * 0.5 * rect.height();
        egui::pos2(rect.min.x + sx, rect.min.y + sy)
    }

    pub(crate) fn draw_viewport(&mut self, ui: &mut egui::Ui, viewport_tex_id: TextureId) {
        egui::CentralPanel::default()
            .frame(editor_panel())
            .show(ui, |ui| {
                let previous_tab = self.viewport_tab;
                let show_tab_icons = ui.available_width() >= 400.0;
                let (tab, _) = egui::Sides::new().show(
                    ui,
                    |ui| {
                        let mut selected = previous_tab;
                        for (tab, icon, label) in [
                            (ViewportTab::Scene, Icon::Scene, "Scene"),
                            (ViewportTab::Game, Icon::Game, "Game"),
                            (ViewportTab::Script, Icon::Script, "Script"),
                        ] {
                            let response = editor_tab(
                                ui,
                                previous_tab == tab,
                                show_tab_icons.then_some(icon),
                                label,
                            );
                            if response.clicked() {
                                if tab == ViewportTab::Game {
                                    response.surrender_focus();
                                }
                                selected = tab;
                            }
                        }
                        selected
                    },
                    |ui| {
                        if self.viewport_tab == ViewportTab::Scene {
                            self.draw_view_menu(ui);
                        } else if self.viewport_tab == ViewportTab::Game {
                            ui.weak(if self.cursor_capture.is_locked_active() {
                                "Game camera · Shift+Esc to unlock cursor"
                            } else if self.runtime.world.playing {
                                "Game camera"
                            } else {
                                "Camera preview"
                            });
                        } else if let Some(path) = self.script_editor.active_path() {
                            ui.weak(path);
                        } else {
                            ui.weak(tr("No script open"));
                        }
                    },
                );
                self.select_viewport(tab);
                ui.separator();

                if self.viewport_tab == ViewportTab::Script {
                    self.draw_script_editor(ui);
                    return;
                }

                if self.viewport_tab == ViewportTab::Scene
                    && self.scene_tool == SceneTool::Tile
                    && let Some(sel_id) = self.selected_id
                    && let Some(ent) = self.runtime.world.get_entity_data(sel_id)
                    && let Some(tm_preview) = ent.tilemap
                {
                    self.draw_tile_brush_bar(ui);
                    self.draw_tile_palette(ui, &tm_preview);
                }

                let size = ui.available_size().max(Vec2::splat(1.0));
                let pixels = (size * ui.ctx().pixels_per_point()).round();
                self.viewport_size = [pixels.x.max(1.0) as u32, pixels.y.max(1.0) as u32];

                let response = ui.add(
                    egui::Image::new((viewport_tex_id, size)).sense(egui::Sense::click_and_drag()),
                );
                let p = theme::palette();
                ui.painter().rect_stroke(
                    response.rect,
                    if p.is_glass() { 10 } else { 8 },
                    egui::Stroke::new(
                        1.0,
                        if p.is_glass() {
                            p.glass_rim
                        } else {
                            with_alpha(p.border, 120)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );

                let pills_rect_id = egui::Id::unique("viewport_floating_pills_bounds");
                let prev_pills: (egui::Rect, egui::Rect, egui::Rect) = ui
                    .ctx()
                    .data(|d| d.get_temp(pills_rect_id))
                    .unwrap_or((egui::Rect::NOTHING, egui::Rect::NOTHING, egui::Rect::NOTHING));
                let pointer_over_pill = ui
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|pt| {
                        prev_pills.0.contains(pt)
                            || prev_pills.1.contains(pt)
                            || prev_pills.2.contains(pt)
                    });

                if !pointer_over_pill && !self.add_object.open {
                    match self.viewport_tab {
                        ViewportTab::Game if self.runtime.world.playing => {
                            self.handle_game_view(ui, &response)
                        }
                        ViewportTab::Scene => self.handle_scene_view(ui, &response),
                        ViewportTab::Game | ViewportTab::Script => {}
                    }
                }
                if self.viewport_tab == ViewportTab::Scene {
                    let pill_rects = self.draw_floating_scene_tools(ui, response.rect);
                    ui.ctx().data_mut(|d| d.insert_temp(pills_rect_id, pill_rects));
                }
                if self.ai_activity.draw_viewport_activity_pill(
                    ui,
                    response.rect,
                    self.runtime.world.project_root.as_deref(),
                ) {
                    self.bottom_tab = crate::BottomTab::AiActivity;
                    self.dock_open = true;
                }
            });
    }

    fn draw_view_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button((Icon::Inspector.atom(), "View"), |ui| {
            ui.checkbox(&mut self.show_grid, tr("Grid"));
            ui.checkbox(&mut self.show_colliders, tr("Colliders"));
            ui.checkbox(&mut self.show_camera_bounds, tr("Camera bounds"));
            ui.checkbox(&mut self.show_ui, "UI overlay");
            ui.checkbox(&mut self.use_editor_camera, tr("Editor camera"));
            ui.separator();
            ui.add_enabled_ui(self.runtime.world.view_mode == ViewMode::Mode2D, |ui| {
                ui.checkbox(&mut self.snap_enabled, tr("Snap to grid"));
                if self.snap_enabled {
                    ui.add(
                        egui::DragValue::new(&mut self.snap_size)
                            .speed(1.0)
                            .range(1.0..=256.0)
                            .prefix(tr("Step ")),
                    );
                }
            });
            ui.add_enabled_ui(self.runtime.world.view_mode == ViewMode::Mode3D, |ui| {
                ui.separator();
                ui.checkbox(&mut self.editor_3d.local_space, tr("3D Local Axes"));
                ui.checkbox(&mut self.editor_3d.snap_enabled, tr("3D Snap"));
                if self.editor_3d.snap_enabled {
                    ui.add(
                        egui::DragValue::new(&mut self.editor_3d.snap_move)
                            .speed(0.05)
                            .range(0.05..=10.0)
                            .prefix("Move "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.editor_3d.snap_rotate_deg)
                            .speed(1.0)
                            .range(1.0..=90.0)
                            .prefix("Rot "),
                    );
                }
            });
        });
        ui.add_enabled_ui(!self.runtime.world.playing, |ui| {
            draw_segmented_group(
                ui,
                "view_mode_seg",
                &mut self.runtime.world.view_mode,
                &[(ViewMode::Mode2D, "2D"), (ViewMode::Mode3D, "3D")],
            );
        });
    }

    fn draw_tile_brush_bar(&mut self, ui: &mut egui::Ui) {
        let mut active_tile_id = self.active_tile_id;
        let mut tile_brush_mode = self.tile_brush_mode;
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::DragValue::new(&mut active_tile_id).prefix("Tile #"));
            for (mode, label, tip) in [
                (
                    TileBrushMode::Paint,
                    "Brush",
                    "Left click to paint, right click to erase",
                ),
                (
                    TileBrushMode::Rect,
                    "Rectangle",
                    "Drag a rectangle to paint or erase",
                ),
                (TileBrushMode::Fill, "Fill", "Flood fill or erase a region"),
            ] {
                ui.selectable_value(&mut tile_brush_mode, mode, label)
                    .on_hover_text(tip);
            }
        });
        self.active_tile_id = active_tile_id;
        self.tile_brush_mode = tile_brush_mode;
    }

    fn draw_floating_scene_tools(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
    ) -> (egui::Rect, egui::Rect, egui::Rect) {
        if viewport_rect.width() < 240.0 || viewport_rect.height() < 80.0 {
            return (egui::Rect::NOTHING, egui::Rect::NOTHING, egui::Rect::NOTHING);
        }
        let playing = self.runtime.world.playing;
        let is_2d = self.runtime.world.view_mode == ViewMode::Mode2D;
        let use_editor_camera = self.use_editor_camera;
        let has_tilemap = self
            .selected_id
            .and_then(|id| self.runtime.world.get_entity_data(id))
            .is_some_and(|e| e.tilemap.is_some());
        if self.scene_tool == SceneTool::Tile && (!has_tilemap || !is_2d || playing) {
            self.scene_tool = SceneTool::Move;
        }
        let mut scene_tool = self.scene_tool;
        let glass_source = Some(crate::glass::Source::viewport(viewport_rect));

        let left_pos = viewport_rect.center_bottom() + egui::vec2(0.0, -10.0);
        let left_rect = egui::Area::new(egui::Id::unique("viewport_tools_pill"))
            .fixed_pos(left_pos)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                let frame_resp = show_floating_pill(ui, glass_source, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for (tool, icon, label, enabled) in [
                            (SceneTool::Select, Icon::Cursor, "Select · Q", !playing),
                            (SceneTool::Move, Icon::Move, "Move · W", !playing),
                            (SceneTool::Rotate, Icon::Rotate, "Rotate · E", !playing),
                            (SceneTool::Scale, Icon::Scale, "Scale · R", !playing),
                            (
                                SceneTool::Pan,
                                Icon::Hand,
                                "Pan camera · H",
                                use_editor_camera,
                            ),
                        ] {
                            if icon_button(ui, icon, label, enabled, scene_tool == tool).clicked() {
                                scene_tool = tool;
                            }
                        }
                        if has_tilemap
                            && icon_button(
                                ui,
                                Icon::Tile,
                                "Paint tiles · T",
                                !playing && is_2d,
                                scene_tool == SceneTool::Tile,
                            )
                            .clicked()
                        {
                            scene_tool = SceneTool::Tile;
                        }
                    });
                });
                frame_resp.response.rect
            })
            .inner;

        let mut right_rect = egui::Rect::NOTHING;
        if viewport_rect.width() >= 380.0 {
            let right_pos = viewport_rect.right_top() + egui::vec2(-10.0, 10.0);
            right_rect = egui::Area::new(egui::Id::unique("viewport_zoom_pill"))
                .fixed_pos(right_pos)
                .pivot(egui::Align2::RIGHT_TOP)
                .order(egui::Order::Middle)
                .show(ui.ctx(), |ui| {
                    let frame_resp = show_floating_pill(ui, glass_source, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            ui.add_enabled_ui(use_editor_camera, |ui| {
                                let entity = self
                                    .selected_id
                                    .and_then(|id| self.runtime.world.get_entity_data(id));
                                if icon_button(
                                    ui,
                                    Icon::Frame,
                                    "Frame selection",
                                    entity.is_some(),
                                    false,
                                )
                                .clicked()
                                    && let Some(entity) = entity
                                {
                                    let [x, y, z] = entity.transform.position;
                                    self.cam_2d_center = [x, y];
                                    self.cam_3d_target = [x, y, z];
                                }
                                if icon_button(ui, Icon::Minus, "Zoom out", true, false).clicked() {
                                    self.zoom_view(0.8);
                                }
                                let zoom = match self.runtime.world.view_mode {
                                    ViewMode::Mode2D => self.cam_2d_zoom,
                                    ViewMode::Mode3D => 10.0 / self.cam_3d_distance,
                                };
                                if ui
                                    .add(
                                        egui::Button::new(format!("{:.0}%", zoom * 100.0))
                                            .frame(false),
                                    )
                                    .on_hover_text(tr("Reset zoom"))
                                    .clicked()
                                {
                                    match self.runtime.world.view_mode {
                                        ViewMode::Mode2D => self.cam_2d_zoom = 1.0,
                                        ViewMode::Mode3D => self.cam_3d_distance = 10.0,
                                    }
                                }
                                if icon_button(ui, Icon::Plus, "Zoom in", true, false).clicked() {
                                    self.zoom_view(1.25);
                                }
                            });
                        });
                    });
                    frame_resp.response.rect
                })
                .inner;
        }

        let mut ctx_rect = egui::Rect::NOTHING;
        let mut do_delete = false;
        if !playing && self.selected_id.is_some() && viewport_rect.width() >= 420.0 {
            let ctx_pos = viewport_rect.center_top() + egui::vec2(0.0, 10.0);
            ctx_rect = egui::Area::new(egui::Id::unique("viewport_selection_ctx_pill"))
                .fixed_pos(ctx_pos)
                .pivot(egui::Align2::CENTER_TOP)
                .order(egui::Order::Middle)
                .show(ui.ctx(), |ui| {
                    let frame_resp = show_floating_pill(ui, glass_source, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (tool, icon, label) in [
                                (SceneTool::Move, Icon::Move, "Move · W"),
                                (SceneTool::Rotate, Icon::Rotate, "Rotate · E"),
                                (SceneTool::Scale, Icon::Scale, "Scale · R"),
                            ] {
                                if icon_button(ui, icon, label, true, scene_tool == tool).clicked() {
                                    scene_tool = tool;
                                }
                            }
                            ui.separator();
                            let snap_on = if is_2d {
                                self.snap_enabled
                            } else {
                                self.editor_3d.snap_enabled
                            };
                            if ui
                                .selectable_label(snap_on, tr("Snap"))
                                .on_hover_text(tr("Snap to grid"))
                                .clicked()
                            {
                                if is_2d {
                                    self.snap_enabled = !self.snap_enabled;
                                } else {
                                    self.editor_3d.snap_enabled = !self.editor_3d.snap_enabled;
                                }
                            }
                            if icon_button(ui, Icon::Trash, tr("Delete"), true, false).clicked() {
                                do_delete = true;
                            }
                        });
                    });
                    frame_resp.response.rect
                })
                .inner;
        }
        if do_delete {
            self.delete_selected();
        }

        self.scene_tool = scene_tool;
        (left_rect, right_rect, ctx_rect)
    }

    pub(crate) fn zoom_view(&mut self, factor: f32) {
        match self.runtime.world.view_mode {
            ViewMode::Mode2D => self.cam_2d_zoom = (self.cam_2d_zoom * factor).clamp(0.1, 8.0),
            ViewMode::Mode3D => {
                self.cam_3d_distance = (self.cam_3d_distance / factor).clamp(1.5, 80.0)
            }
        }
    }

    fn handle_game_view(&mut self, ui: &egui::Ui, response: &egui::Response) {
        if response.clicked() {
            self.cursor_capture.on_game_viewport_clicked();
            response.surrender_focus();
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        let rect = response.rect;
        if let Some(pos) = ui
            .input(|input| input.pointer.interact_pos())
            .filter(|pos| rect.contains(*pos))
        {
            let local = pos - rect.min;
            let vp_pos = [
                local.x * self.viewport_size[0] as f32 / rect.width(),
                local.y * self.viewport_size[1] as f32 / rect.height(),
            ];
            if self
                .cursor_capture
                .on_game_viewport_pointer(&mut self.runtime.world.input, vp_pos)
            {
                self.runtime.world.input.mouse_world =
                    self.viewport_world_position(rect, pos, false);
            }
        }
        let active = response.hovered() || response.dragged();
        for (name, button) in [
            ("left", egui::PointerButton::Primary),
            ("right", egui::PointerButton::Secondary),
            ("middle", egui::PointerButton::Middle),
        ] {
            let down = ui.input(|input| input.pointer.button_down(button));
            self.runtime
                .world
                .input
                .set_mouse_button(name, active && down);
        }
        if active {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.runtime.world.input.mouse_wheel += scroll / 40.0;
            }
        }
    }

    fn handle_scene_view(&mut self, ui: &egui::Ui, response: &egui::Response) {
        if self.runtime.world.view_mode == ViewMode::Mode3D {
            self.handle_scene_view_3d(ui, response);
            return;
        }
        let primary = egui::PointerButton::Primary;
        let secondary = egui::PointerButton::Secondary;
        let middle = egui::PointerButton::Middle;
        let rect = response.rect;
        let is_2d = self.runtime.world.view_mode == ViewMode::Mode2D;
        let pan_tool = self.scene_tool == SceneTool::Pan && self.use_editor_camera;
        let tile_tool = self.scene_tool == SceneTool::Tile && !self.runtime.world.playing && is_2d;

        if tile_tool {
            if self.use_editor_camera {
                if response.hovered() {
                    let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                    if scroll != 0.0 {
                        self.zoom_view((scroll * 0.002).exp());
                    }
                }
                if response.dragged_by(middle) {
                    let delta = response.drag_delta();
                    let scale = ui.ctx().pixels_per_point() / self.cam_2d_zoom;
                    self.cam_2d_center[0] -= delta.x * scale;
                    self.cam_2d_center[1] += delta.y * scale;
                }
            }
            self.paint_tilemap_2d(ui, response);
            return;
        }
        self.tile_painting = false;
        self.tile_rect_start = None;

        if self.use_editor_camera {
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    self.zoom_view((scroll * 0.002).exp());
                }
            }
            if response.dragged_by(secondary)
                || response.dragged_by(middle)
                || (pan_tool && response.dragged_by(primary))
            {
                let delta = response.drag_delta();
                if is_2d {
                    let scale = ui.ctx().pixels_per_point() / self.cam_2d_zoom;
                    self.cam_2d_center[0] -= delta.x * scale;
                    self.cam_2d_center[1] += delta.y * scale;
                } else if response.dragged_by(secondary) {
                    self.cam_3d_yaw -= delta.x * 0.008;
                    self.cam_3d_pitch = (self.cam_3d_pitch + delta.y * 0.008).clamp(-1.4, 1.4);
                } else {
                    self.cam_3d_target[0] -= delta.x * 0.02;
                    self.cam_3d_target[1] += delta.y * 0.02;
                }
            }
        }

        if self.runtime.world.playing || pan_tool {
            self.dragging_entity = None;
            self.gizmo_drag = None;
            self.marquee_start = None;
            return;
        }

        if is_2d
            && matches!(
                self.scene_tool,
                SceneTool::Move | SceneTool::Rotate | SceneTool::Scale
            )
        {
            let gizmo_handled = self.handle_gizmo_2d(ui, response);
            if gizmo_handled {
                return;
            }
        } else {
            self.gizmo_drag = None;
        }

        if is_2d && self.scene_tool == SceneTool::Select {
            self.handle_select_marquee_2d(ui, response);
            return;
        }
        self.marquee_start = None;

        if is_2d
            && response.clicked_by(primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
            let world = self.viewport_world_position(rect, pos, true);
            if let Some(picked) = self.runtime.world.pick_entity_2d(world) {
                if ctrl {
                    self.toggle_select(picked);
                } else {
                    self.select_single(Some(picked));
                }
            } else if !ctrl {
                self.select_single(None);
            }
        }

        if self.scene_tool != SceneTool::Move {
            self.dragging_entity = None;
            return;
        }
        if is_2d {
            self.move_entity_2d(ui, response);
        } else if let Some(id) = self.selected_id {
            if response.drag_started_by(primary) {
                self.push_undo();
            }
            if response.dragged_by(primary)
                && let Some(mut entity) = self.runtime.world.get_entity_data(id)
            {
                let delta = response.drag_delta();
                entity.transform.position[0] += delta.x * 0.02;
                entity.transform.position[1] -= delta.y * 0.02;
                let _ = self.runtime.world.update_entity_data(entity);
            }
        }
    }

    fn selected_entries_snapshot(&self) -> Vec<(u64, [f32; 3])> {
        let mut ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty()
            && let Some(id) = self.selected_id
        {
            ids.push(id);
        }
        ids.into_iter()
            .filter_map(|id| {
                self.runtime
                    .world
                    .get_entity_data(id)
                    .map(|e| (id, e.transform.position))
            })
            .collect()
    }

    fn handle_select_marquee_2d(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let rect = response.rect;
        let (press, release, pointer, down, ctrl) = pointer_events(ui);

        if let Some(pos) = press {
            let unobscured = ui
                .ctx()
                .layer_id_at(pos)
                .is_none_or(|layer| layer == response.layer_id);
            if response.interact_rect.contains(pos) && unobscured {
                self.marquee_start = Some(pos);
            }
        }

        if let Some(start) = self.marquee_start {
            let curr = release.or(pointer).unwrap_or(start);
            if curr.distance(start) > 5.0 {
                let mrect = egui::Rect::from_two_pos(start, curr).intersect(rect);
                ui.painter().rect_filled(
                    mrect,
                    0.0,
                    Color32::from_rgba_unmultiplied(157, 130, 255, 42),
                );
                ui.painter().rect_stroke(
                    mrect,
                    0.0,
                    egui::Stroke::new(1.5, ACCENT),
                    egui::StrokeKind::Inside,
                );
            }
            if let Some(end_pos) = release {
                self.marquee_start = None;
                if end_pos.distance(start) > 5.0 {
                    let w0 = self.viewport_world_position(rect, start, true);
                    let w1 = self.viewport_world_position(rect, end_pos, true);
                    let picked = self.runtime.world.pick_entities_in_rect_2d(w0, w1);
                    if !ctrl {
                        self.selected_ids.clear();
                    }
                    for id in &picked {
                        self.selected_ids.insert(*id);
                    }
                    self.selected_id = picked
                        .last()
                        .copied()
                        .or_else(|| self.selected_ids.iter().next().copied());
                } else {
                    let world = self.viewport_world_position(rect, end_pos, true);
                    if let Some(picked) = self.runtime.world.pick_entity_2d(world) {
                        if ctrl {
                            self.toggle_select(picked);
                        } else {
                            self.select_single(Some(picked));
                        }
                    } else if !ctrl {
                        self.select_single(None);
                    }
                }
            } else if !down {
                self.marquee_start = None;
            }
        }
    }

    fn handle_gizmo_2d(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        let Some(anchor_id) = self
            .selected_id
            .or_else(|| self.selected_ids.iter().next().copied())
        else {
            self.gizmo_drag = None;
            return false;
        };
        let Some(anchor_ent) = self.runtime.world.get_entity_data(anchor_id) else {
            self.gizmo_drag = None;
            return false;
        };
        let wt = self.runtime.world.world_transform(anchor_id);
        let center_world = [wt.position[0], wt.position[1]];
        let rect = response.rect;
        let center_screen = self.world_to_viewport_position(rect, center_world, true);
        let painter = ui.painter().with_clip_rect(rect);

        let red = Color32::from_rgb(240, 88, 96);
        let green = Color32::from_rgb(96, 214, 132);
        let yellow = Color32::from_rgb(245, 206, 78);
        let cyan = Color32::from_rgb(105, 198, 255);

        let (press, release, pointer, down, shift) = {
            let (p, r, pt, d, _) = pointer_events(ui);
            let sh = ui.input(|i| i.modifiers.shift);
            (p, r, pt, d, sh)
        };

        let axis_len = 52.0;
        let x_tip = center_screen + Vec2::new(axis_len, 0.0);
        let y_tip = center_screen + Vec2::new(0.0, -axis_len);
        let ring_r = 52.0;

        match self.scene_tool {
            SceneTool::Move => {
                painter.line_segment([center_screen, x_tip], egui::Stroke::new(2.5, red));
                painter.circle_filled(x_tip, 5.5, red);
                painter.line_segment([center_screen, y_tip], egui::Stroke::new(2.5, green));
                painter.circle_filled(y_tip, 5.5, green);
                let box_rect = egui::Rect::from_center_size(center_screen, Vec2::splat(11.0));
                painter.rect_filled(box_rect, 2.0, yellow);
            }
            SceneTool::Rotate => {
                painter.circle_stroke(center_screen, ring_r, egui::Stroke::new(2.2, cyan));
                let ang = anchor_ent.transform.rotation_deg[2].to_radians();
                let handle = center_screen + Vec2::new(ang.cos() * ring_r, -ang.sin() * ring_r);
                painter.line_segment([center_screen, handle], egui::Stroke::new(2.0, yellow));
                painter.circle_filled(handle, 6.0, yellow);
                painter.text(
                    center_screen + Vec2::new(0.0, -ring_r - 12.0),
                    egui::Align2::CENTER_BOTTOM,
                    format!("{:.1} deg", anchor_ent.transform.rotation_deg[2]),
                    egui::FontId::monospace(11.0),
                    yellow,
                );
            }
            SceneTool::Scale => {
                painter.line_segment([center_screen, x_tip], egui::Stroke::new(2.5, red));
                painter.rect_filled(
                    egui::Rect::from_center_size(x_tip, Vec2::splat(10.0)),
                    1.0,
                    red,
                );
                painter.line_segment([center_screen, y_tip], egui::Stroke::new(2.5, green));
                painter.rect_filled(
                    egui::Rect::from_center_size(y_tip, Vec2::splat(10.0)),
                    1.0,
                    green,
                );
                let box_rect = egui::Rect::from_center_size(center_screen, Vec2::splat(11.0));
                painter.rect_filled(box_rect, 2.0, yellow);
            }
            _ => {}
        }

        if let Some(pos) = press {
            let unobscured = ui
                .ctx()
                .layer_id_at(pos)
                .is_none_or(|layer| layer == response.layer_id);
            if response.interact_rect.contains(pos) && unobscured {
                let world_start = self.viewport_world_position(rect, pos, true);
                match self.scene_tool {
                    SceneTool::Move => {
                        let hit_axis = if pos.distance(x_tip) <= 12.0
                            || dist_to_segment(pos, center_screen, x_tip) <= 7.0
                        {
                            Some(GizmoAxis::X)
                        } else if pos.distance(y_tip) <= 12.0
                            || dist_to_segment(pos, center_screen, y_tip) <= 7.0
                        {
                            Some(GizmoAxis::Y)
                        } else if pos.distance(center_screen) <= 10.0 {
                            Some(GizmoAxis::Free)
                        } else {
                            None
                        };
                        if let Some(axis) = hit_axis {
                            self.gizmo_drag = Some(GizmoDrag::MoveAxis {
                                axis,
                                world_start,
                                entries: self.selected_entries_snapshot(),
                                pushed_undo: false,
                            });
                        }
                    }
                    SceneTool::Rotate => {
                        let dist = pos.distance(center_screen);
                        let dx = world_start[0] - center_world[0];
                        let dy = world_start[1] - center_world[1];
                        if (dist - ring_r).abs() <= 14.0 || dist <= ring_r + 14.0 {
                            let entries = self
                                .selected_entries_snapshot()
                                .into_iter()
                                .filter_map(|(id, _)| {
                                    self.runtime
                                        .world
                                        .get_entity_data(id)
                                        .map(|e| (id, e.transform.rotation_deg))
                                })
                                .collect();
                            self.gizmo_drag = Some(GizmoDrag::Rotate {
                                center: center_world,
                                start_angle: dy.atan2(dx),
                                entries,
                                pushed_undo: false,
                            });
                        }
                    }
                    SceneTool::Scale => {
                        let hit_axis = if pos.distance(x_tip) <= 12.0
                            || dist_to_segment(pos, center_screen, x_tip) <= 7.0
                        {
                            Some(GizmoAxis::X)
                        } else if pos.distance(y_tip) <= 12.0
                            || dist_to_segment(pos, center_screen, y_tip) <= 7.0
                        {
                            Some(GizmoAxis::Y)
                        } else if pos.distance(center_screen) <= 14.0 {
                            Some(GizmoAxis::Free)
                        } else {
                            None
                        };
                        let axis = hit_axis.unwrap_or(GizmoAxis::Free);
                        let dx = world_start[0] - center_world[0];
                        let dy = world_start[1] - center_world[1];
                        let entries = self
                            .selected_entries_snapshot()
                            .into_iter()
                            .filter_map(|(id, _)| {
                                self.runtime
                                    .world
                                    .get_entity_data(id)
                                    .map(|e| (id, e.transform.scale))
                            })
                            .collect();
                        if hit_axis.is_some()
                            || self.runtime.world.pick_entity_2d(world_start).is_some()
                        {
                            self.gizmo_drag = Some(GizmoDrag::Scale {
                                axis,
                                center: center_world,
                                start_delta: [dx, dy],
                                start_dist: dx.hypot(dy).max(1.0),
                                entries,
                                pushed_undo: false,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }

        let Some(mut drag) = self.gizmo_drag.take() else {
            return false;
        };

        if let Some(pos) = release.or(pointer) {
            let current = self.viewport_world_position(rect, pos, true);
            match &mut drag {
                GizmoDrag::MoveAxis {
                    axis,
                    world_start,
                    entries,
                    pushed_undo,
                } => {
                    let mut dx = current[0] - world_start[0];
                    let mut dy = current[1] - world_start[1];
                    match axis {
                        GizmoAxis::X => dy = 0.0,
                        GizmoAxis::Y => dx = 0.0,
                        GizmoAxis::Free => {}
                    }
                    if dx.abs() > 0.01 || dy.abs() > 0.01 {
                        if !*pushed_undo {
                            self.push_undo();
                            *pushed_undo = true;
                        }
                        for (id, orig) in entries.iter() {
                            if let Some(mut ent) = self.runtime.world.get_entity_data(*id) {
                                let nx = orig[0] + dx;
                                let ny = orig[1] + dy;
                                ent.transform.position[0] = if self.snap_enabled {
                                    (nx / self.snap_size).round() * self.snap_size
                                } else {
                                    nx
                                };
                                ent.transform.position[1] = if self.snap_enabled {
                                    (ny / self.snap_size).round() * self.snap_size
                                } else {
                                    ny
                                };
                                let _ = self.runtime.world.update_entity_data(ent);
                            }
                        }
                    }
                }
                GizmoDrag::Rotate {
                    center,
                    start_angle,
                    entries,
                    pushed_undo,
                } => {
                    let ang = (current[1] - center[1]).atan2(current[0] - center[0]);
                    let mut delta_deg = (ang - *start_angle).to_degrees();
                    if shift {
                        delta_deg = (delta_deg / 15.0).round() * 15.0;
                    }
                    if delta_deg.abs() > 0.05 {
                        if !*pushed_undo {
                            self.push_undo();
                            *pushed_undo = true;
                        }
                        for (id, orig_rot) in entries.iter() {
                            if let Some(mut ent) = self.runtime.world.get_entity_data(*id) {
                                ent.transform.rotation_deg[2] = orig_rot[2] + delta_deg;
                                let _ = self.runtime.world.update_entity_data(ent);
                            }
                        }
                    }
                }
                GizmoDrag::Scale {
                    axis,
                    center,
                    start_delta,
                    start_dist,
                    entries,
                    pushed_undo,
                } => {
                    let dx = current[0] - center[0];
                    let dy = current[1] - center[1];
                    let (sx_mul, sy_mul) = match axis {
                        GizmoAxis::X => {
                            let denom = if start_delta[0].abs() > 2.0 {
                                start_delta[0]
                            } else {
                                *start_dist
                            };
                            ((dx / denom).clamp(0.05, 20.0), 1.0)
                        }
                        GizmoAxis::Y => {
                            let denom = if start_delta[1].abs() > 2.0 {
                                start_delta[1]
                            } else {
                                *start_dist
                            };
                            (1.0, (dy / denom).clamp(0.05, 20.0))
                        }
                        GizmoAxis::Free => {
                            let u = (dx.hypot(dy) / *start_dist).clamp(0.05, 20.0);
                            (u, u)
                        }
                    };
                    let (fx, fy) = if shift {
                        let u = if (sx_mul - 1.0).abs() >= (sy_mul - 1.0).abs() {
                            sx_mul
                        } else {
                            sy_mul
                        };
                        (u, u)
                    } else {
                        (sx_mul, sy_mul)
                    };
                    if (fx - 1.0).abs() > 0.005 || (fy - 1.0).abs() > 0.005 {
                        if !*pushed_undo {
                            self.push_undo();
                            *pushed_undo = true;
                        }
                        for (id, orig_scale) in entries.iter() {
                            if let Some(mut ent) = self.runtime.world.get_entity_data(*id) {
                                ent.transform.scale[0] = orig_scale[0] * fx;
                                ent.transform.scale[1] = orig_scale[1] * fy;
                                let _ = self.runtime.world.update_entity_data(ent);
                            }
                        }
                    }
                }
            }
        }

        if down && release.is_none() {
            self.gizmo_drag = Some(drag);
        }
        true
    }

    fn move_entity_2d(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let (press, release, pointer, down, ctrl) = pointer_events(ui);

        if let Some(pos) = press {
            self.dragging_entity = None;
            let unobscured = ui
                .ctx()
                .layer_id_at(pos)
                .is_none_or(|layer| layer == response.layer_id);
            if response.interact_rect.contains(pos) && unobscured {
                let world_start = self.viewport_world_position(response.rect, pos, true);
                if let Some(id) = self.runtime.world.pick_entity_2d(world_start) {
                    if !ctrl && !self.is_selected(id) {
                        self.select_single(Some(id));
                    }
                    let entries = if self.is_selected(id) && !self.selected_ids.is_empty() {
                        self.selected_entries_snapshot()
                    } else if let Some(entity) = self.runtime.world.get_entity_data(id) {
                        vec![(id, entity.transform.position)]
                    } else {
                        Vec::new()
                    };
                    if !entries.is_empty() {
                        self.dragging_entity = Some(EntityDrag {
                            pointer_start: pos,
                            world_start,
                            entries,
                            moved: false,
                        });
                    }
                }
            }
        }

        let Some(mut drag) = self.dragging_entity.take() else {
            return;
        };
        if let Some(pos) = release.or(pointer)
            && (drag.moved || pos.distance(drag.pointer_start) > 6.0)
        {
            if !drag.moved {
                self.push_undo();
                drag.moved = true;
            }
            let current = self.viewport_world_position(response.rect, pos, true);
            let dx = current[0] - drag.world_start[0];
            let dy = current[1] - drag.world_start[1];
            for &(id, orig_pos) in &drag.entries {
                if let Some(mut entity) = self.runtime.world.get_entity_data(id) {
                    let nx = orig_pos[0] + dx;
                    let ny = orig_pos[1] + dy;
                    entity.transform.position[0] = if self.snap_enabled {
                        (nx / self.snap_size).round() * self.snap_size
                    } else {
                        nx
                    };
                    entity.transform.position[1] = if self.snap_enabled {
                        (ny / self.snap_size).round() * self.snap_size
                    } else {
                        ny
                    };
                    let _ = self.runtime.world.update_entity_data(entity);
                }
            }
        }
        if down && release.is_none() {
            self.dragging_entity = Some(drag);
        }
    }

    fn paint_tilemap_2d(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let Some(sel_id) = self.selected_id else {
            return;
        };
        let (lmb, rmb, pointer) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.secondary_down(),
                i.pointer.interact_pos(),
            )
        });
        let Some(mut entity) = self.runtime.world.get_entity_data(sel_id) else {
            return;
        };
        if entity.tilemap.is_none() {
            return;
        }
        let wt = self.runtime.world.world_transform(sel_id);
        let tw = entity.tilemap.as_ref().unwrap().tile_size[0].abs() * wt.scale[0].abs();
        let th = entity.tilemap.as_ref().unwrap().tile_size[1].abs() * wt.scale[1].abs();
        if tw <= 0.01 || th <= 0.01 {
            return;
        }

        let cell_at = |pos: egui::Pos2| -> (i32, i32) {
            let world_xy = self.viewport_world_position(response.rect, pos, true);
            (
                ((world_xy[0] - wt.position[0]) / tw).floor() as i32,
                ((world_xy[1] - wt.position[1]) / th).floor() as i32,
            )
        };

        match self.tile_brush_mode {
            TileBrushMode::Paint => {
                if !(lmb || rmb) {
                    self.tile_painting = false;
                    return;
                }
                let Some(pos) = pointer else {
                    return;
                };
                if !response.interact_rect.contains(pos) {
                    return;
                }
                let cell = cell_at(pos);
                let tm = entity.tilemap.as_mut().unwrap();
                let changed = if lmb {
                    tm.tiles.get(&cell) != Some(&self.active_tile_id)
                } else {
                    tm.tiles.contains_key(&cell)
                };
                if changed {
                    if !self.tile_painting {
                        self.push_undo();
                        self.tile_painting = true;
                    }
                    if lmb {
                        tm.tiles.insert(cell, self.active_tile_id);
                    } else {
                        tm.tiles.remove(&cell);
                    }
                    let _ = self.runtime.world.update_entity_data(entity);
                }
            }
            TileBrushMode::Rect => {
                if self.tile_rect_start.is_none() {
                    if (lmb || rmb)
                        && let Some(pos) = pointer
                        && response.interact_rect.contains(pos)
                    {
                        self.tile_rect_start = Some(cell_at(pos));
                        self.tile_rect_erase = rmb && !lmb;
                    }
                } else if let Some(start_cell) = self.tile_rect_start {
                    let curr_cell = pointer.map(&cell_at).unwrap_or(start_cell);
                    let min_c = start_cell.0.min(curr_cell.0);
                    let max_c = start_cell.0.max(curr_cell.0);
                    let min_r = start_cell.1.min(curr_cell.1);
                    let max_r = start_cell.1.max(curr_cell.1);
                    let p0 = self.world_to_viewport_position(
                        response.rect,
                        [
                            wt.position[0] + min_c as f32 * tw,
                            wt.position[1] + (max_r + 1) as f32 * th,
                        ],
                        true,
                    );
                    let p1 = self.world_to_viewport_position(
                        response.rect,
                        [
                            wt.position[0] + (max_c + 1) as f32 * tw,
                            wt.position[1] + min_r as f32 * th,
                        ],
                        true,
                    );
                    let preview_rect = egui::Rect::from_two_pos(p0, p1).intersect(response.rect);
                    let fill_col = if self.tile_rect_erase {
                        Color32::from_rgba_unmultiplied(240, 90, 96, 55)
                    } else {
                        Color32::from_rgba_unmultiplied(157, 130, 255, 55)
                    };
                    let painter = ui.painter().with_clip_rect(response.rect);
                    painter.rect_filled(preview_rect, 0.0, fill_col);
                    painter.rect_stroke(
                        preview_rect,
                        0.0,
                        egui::Stroke::new(1.5, ACCENT),
                        egui::StrokeKind::Inside,
                    );
                    if !(lmb || rmb) {
                        self.tile_rect_start = None;
                        let val = (!self.tile_rect_erase).then_some(self.active_tile_id);
                        let mut preview_tm = entity.tilemap.clone().unwrap();
                        if preview_tm.fill_rect(start_cell, curr_cell, val) > 0 {
                            self.push_undo();
                            entity.tilemap = Some(preview_tm);
                            let _ = self.runtime.world.update_entity_data(entity);
                        }
                    }
                }
            }
            TileBrushMode::Fill => {
                let just_lmb = response.clicked_by(egui::PointerButton::Primary);
                let just_rmb = response.clicked_by(egui::PointerButton::Secondary);
                if (just_lmb || just_rmb)
                    && let Some(pos) = pointer
                    && response.interact_rect.contains(pos)
                {
                    let start_cell = cell_at(pos);
                    let val = if just_lmb {
                        Some(self.active_tile_id)
                    } else {
                        None
                    };
                    let mut preview_tm = entity.tilemap.clone().unwrap();
                    if preview_tm.flood_fill(start_cell, val, 4096) > 0 {
                        self.push_undo();
                        entity.tilemap = Some(preview_tm);
                        let _ = self.runtime.world.update_entity_data(entity);
                    }
                }
            }
        }
    }

    pub(crate) fn draw_tile_palette(&mut self, ui: &mut egui::Ui, tm: &TileMap2D) {
        let cols = tm.sheet_grid[0].max(1);
        let rows = tm.sheet_grid[1].max(1);
        let total = (cols * rows).min(64);
        let tex_id = tm
            .tileset
            .as_deref()
            .and_then(|path| self.get_or_load_egui_texture(ui.ctx(), path));
        let palette = [
            Color32::from_rgb(82, 122, 158),
            Color32::from_rgb(112, 143, 92),
            Color32::from_rgb(148, 107, 87),
            Color32::from_rgb(128, 107, 158),
            Color32::from_rgb(163, 143, 77),
            Color32::from_rgb(92, 153, 143),
        ];

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for tid in 0..total {
                let selected = self.active_tile_id == tid;
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
                if let Some(tid_tex) = tex_id {
                    let cx = tid % cols;
                    let cy = tid / cols;
                    let du = 1.0 / cols as f32;
                    let dv = 1.0 / rows as f32;
                    let u0 = cx as f32 * du;
                    let v0 = cy as f32 * dv;
                    let uv =
                        egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u0 + du, v0 + dv));
                    ui.painter()
                        .image(tid_tex, rect.shrink(2.0), uv, Color32::WHITE);
                } else {
                    let c = palette[(tid as usize) % palette.len()];
                    ui.painter().rect_filled(rect.shrink(2.0), 3.0, c);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{tid}"),
                        egui::FontId::monospace(11.0),
                        Color32::WHITE,
                    );
                }
                let stroke = if selected {
                    egui::Stroke::new(2.0, ACCENT)
                } else {
                    egui::Stroke::new(1.0, BORDER)
                };
                ui.painter()
                    .rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
                if resp.on_hover_text(format!("Tile #{tid}")).clicked() {
                    self.active_tile_id = tid;
                    self.scene_tool = SceneTool::Tile;
                }
            }
        });
    }
}

fn pointer_events(
    ui: &egui::Ui,
) -> (
    Option<egui::Pos2>,
    Option<egui::Pos2>,
    Option<egui::Pos2>,
    bool,
    bool,
) {
    ui.input(|input| {
        let mut press = None;
        let mut release = None;
        for event in &input.raw.events {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } = event
            {
                if *pressed {
                    press = Some(*pos);
                    release = None;
                } else {
                    release = Some(*pos);
                }
            }
        }
        (
            press,
            release,
            input.pointer.interact_pos(),
            input.pointer.primary_down(),
            input.modifiers.command || input.modifiers.ctrl,
        )
    })
}

fn dist_to_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}
