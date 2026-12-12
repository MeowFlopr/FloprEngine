use crate::locale::tr;
use crate::{ACCENT, BORDER, EditorApp, MUTED, PRIMARY, sanitize_asset_stem};
use egui::{Color32, RichText, Vec2};
use flopr_core::LogLevel;
use flopr_pixel::{Canvas, Palette, Rgba, TRANSPARENT, pack_spritesheet, save_spritesheet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteTool {
    Pencil,
    Eraser,
    Fill,
    Eyedropper,
}

impl SpriteTool {
    fn label(self) -> &'static str {
        match self {
            Self::Pencil => "Pencil",
            Self::Eraser => "Eraser",
            Self::Fill => "Fill",
            Self::Eyedropper => "Eyedropper",
        }
    }
}

pub(crate) struct SpriteEditorState {
    pub(crate) open: bool,
    pub(crate) frames: Vec<Canvas>,
    pub(crate) active_frame: usize,
    pub(crate) tool: SpriteTool,
    pub(crate) active_color: Rgba,
    pub(crate) outline_color: Rgba,
    pub(crate) palette_name: String,
    pub(crate) symmetry_x: bool,
    pub(crate) show_grid: bool,
    pub(crate) zoom: f32,
    pub(crate) save_path: String,
    pub(crate) status: String,
    pub(crate) undo_stack: Vec<Vec<Canvas>>,
    pub(crate) redo_stack: Vec<Vec<Canvas>>,
    pub(crate) stroke_active: bool,
    pub(crate) anim_playing: bool,
    pub(crate) anim_fps: f32,
    pub(crate) anim_accum: f32,
    pub(crate) anim_preview_frame: usize,
    pub(crate) canvas_texture: Option<egui::TextureHandle>,
    pub(crate) preview_texture: Option<egui::TextureHandle>,
    pub(crate) texture_dirty: bool,
    pub(crate) preview_frame_rendered: usize,
}

impl Default for SpriteEditorState {
    fn default() -> Self {
        let initial = Canvas::new(24, 24).unwrap_or_else(|_| {
            Canvas::from_rgba(1, 1, vec![TRANSPARENT]).expect("1x1 canvas")
        });
        Self {
            open: false,
            frames: vec![initial],
            active_frame: 0,
            tool: SpriteTool::Pencil,
            active_color: [255, 255, 255, 255],
            outline_color: [24, 20, 37, 255],
            palette_name: String::from("edg32"),
            symmetry_x: false,
            show_grid: true,
            zoom: 14.0,
            save_path: String::from("assets/textures/new_sprite.png"),
            status: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            stroke_active: false,
            anim_playing: false,
            anim_fps: 6.0,
            anim_accum: 0.0,
            anim_preview_frame: 0,
            canvas_texture: None,
            preview_texture: None,
            texture_dirty: true,
            preview_frame_rendered: usize::MAX,
        }
    }
}

impl SpriteEditorState {
    pub(crate) fn new_canvas(&mut self, w: u32, h: u32) {
        if let Ok(canvas) = Canvas::new(w, h) {
            self.push_undo();
            self.frames = vec![canvas];
            self.active_frame = 0;
            self.anim_preview_frame = 0;
            self.texture_dirty = true;
            self.preview_frame_rendered = usize::MAX;
            self.status = format!("New {w}x{h} canvas");
        }
    }

    pub(crate) fn load_from_png(&mut self, full_path: &Path, rel_path: &str) -> Result<(), String> {
        let canvas = Canvas::from_png(full_path).map_err(|e| e.to_string())?;
        self.push_undo();
        let w = canvas.width();
        let h = canvas.height();
        self.frames = vec![canvas];
        self.active_frame = 0;
        self.anim_preview_frame = 0;
        self.save_path = rel_path.replace('\\', "/");
        self.texture_dirty = true;
        self.preview_frame_rendered = usize::MAX;
        self.status = format!("Loaded {w}x{h} from {}", self.save_path);
        Ok(())
    }

    pub(crate) fn push_undo(&mut self) {
        self.undo_stack.push(self.frames.clone());
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub(crate) fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.frames.clone());
            self.frames = prev;
            if self.active_frame >= self.frames.len() {
                self.active_frame = self.frames.len().saturating_sub(1);
            }
            self.texture_dirty = true;
            self.preview_frame_rendered = usize::MAX;
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.frames.clone());
            self.frames = next;
            if self.active_frame >= self.frames.len() {
                self.active_frame = self.frames.len().saturating_sub(1);
            }
            self.texture_dirty = true;
            self.preview_frame_rendered = usize::MAX;
        }
    }

    fn active_canvas_mut(&mut self) -> Option<&mut Canvas> {
        self.frames.get_mut(self.active_frame)
    }

    fn apply_point_tool(&mut self, px: i32, py: i32, force_erase: bool) {
        let tool = if force_erase {
            SpriteTool::Eraser
        } else {
            self.tool
        };
        let active_color = self.active_color;
        let symmetry_x = self.symmetry_x;
        match tool {
            SpriteTool::Pencil | SpriteTool::Eraser => {
                let col = if tool == SpriteTool::Eraser {
                    TRANSPARENT
                } else {
                    active_color
                };
                if let Some(canvas) = self.active_canvas_mut() {
                    canvas.set_pixel(px, py, col);
                    if symmetry_x {
                        let mx = canvas.width() as i32 - 1 - px;
                        canvas.set_pixel(mx, py, col);
                    }
                    self.texture_dirty = true;
                    self.preview_frame_rendered = usize::MAX;
                }
            }
            SpriteTool::Fill => {
                if let Some(canvas) = self.active_canvas_mut() {
                    canvas.flood_fill(px, py, active_color);
                    if symmetry_x {
                        let mx = canvas.width() as i32 - 1 - px;
                        canvas.flood_fill(mx, py, active_color);
                    }
                    self.texture_dirty = true;
                    self.preview_frame_rendered = usize::MAX;
                }
            }
            SpriteTool::Eyedropper => {
                if let Some(canvas) = self.frames.get(self.active_frame) {
                    let sampled = canvas.get_pixel(px, py);
                    if sampled[3] > 0 {
                        self.active_color = sampled;
                        self.tool = SpriteTool::Pencil;
                    }
                }
            }
        }
    }
}

impl EditorApp {
    pub(crate) fn open_sprite_in_editor(&mut self, rel_path: Option<&str>) {
        self.sprite_editor.open = true;
        if let Some(rel) = rel_path {
            let trimmed = rel.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                let full = if p.is_absolute() {
                    p
                } else if let Some(root) = &self.runtime.world.project_root {
                    root.join(p)
                } else {
                    p
                };
                if full.is_file() {
                    if let Err(err) = self.sprite_editor.load_from_png(&full, trimmed) {
                        self.sprite_editor.status = format!("[ERR] {err}");
                    }
                } else {
                    self.sprite_editor.save_path = trimmed.replace('\\', "/");
                }
            }
        }
    }

    pub(crate) fn draw_sprite_editor_window(&mut self, ctx: &egui::Context, dt: f32) {
        if !self.sprite_editor.open {
            return;
        }
        let (_, _, _, textures, _) = self.collect_project_assets();
        let mut open = self.sprite_editor.open;
        let mut save_requested = false;
        let mut export_as_requested = false;
        let mut load_rel_requested: Option<String> = None;

        egui::Window::new(tr("Sprite Editor"))
            .open(&mut open)
            .default_size([860.0, 580.0])
            .min_size([620.0, 440.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("New:");
                    for sz in [16_u32, 24, 32, 64] {
                        if ui.button(format!("{sz}x{sz}")).clicked() {
                            self.sprite_editor.new_canvas(sz, sz);
                        }
                    }
                    ui.separator();
                    egui::ComboBox::from_id_salt("sprite_editor_open_tex")
                        .selected_text(tr("Open PNG..."))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            if textures.is_empty() {
                                ui.weak(tr("No PNGs in assets/textures"));
                            }
                            for t in &textures {
                                if ui.button(t).clicked() {
                                    load_rel_requested = Some(t.clone());
                                    ui.close();
                                }
                            }
                        });
                    ui.separator();
                    ui.label(tr("Path:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sprite_editor.save_path)
                            .desired_width(210.0),
                    );
                    if ui
                        .add(egui::Button::new(tr("Save PNG")).fill(PRIMARY))
                        .clicked()
                    {
                        save_requested = true;
                    }
                    if ui.button(tr("Export As...")).clicked() {
                        export_as_requested = true;
                    }
                    if !self.sprite_editor.status.is_empty() {
                        ui.label(
                            RichText::new(&self.sprite_editor.status)
                                .small()
                                .color(MUTED),
                        );
                    }
                });
                ui.separator();

                egui::Panel::left("sprite_editor_tools")
                    .resizable(false)
                    .exact_size(215.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.strong("Tools");
                            ui.horizontal_wrapped(|ui| {
                                for tool in [
                                    SpriteTool::Pencil,
                                    SpriteTool::Eraser,
                                    SpriteTool::Fill,
                                    SpriteTool::Eyedropper,
                                ] {
                                    let active = self.sprite_editor.tool == tool;
                                    if ui.selectable_label(active, tool.label()).clicked() {
                                        self.sprite_editor.tool = tool;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.sprite_editor.symmetry_x, tr("Symmetry X"));
                                ui.checkbox(&mut self.sprite_editor.show_grid, tr("Grid"));
                            });
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        !self.sprite_editor.undo_stack.is_empty(),
                                        egui::Button::new(tr("Undo")),
                                    )
                                    .clicked()
                                {
                                    self.sprite_editor.undo();
                                }
                                if ui
                                    .add_enabled(
                                        !self.sprite_editor.redo_stack.is_empty(),
                                        egui::Button::new(tr("Redo")),
                                    )
                                    .clicked()
                                {
                                    self.sprite_editor.redo();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Zoom:");
                                ui.add(
                                    egui::Slider::new(&mut self.sprite_editor.zoom, 4.0..=32.0)
                                        .step_by(1.0),
                                );
                            });

                            ui.separator();
                            ui.strong("Quick Filters");
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Auto Outline").clicked() {
                                    self.sprite_editor.push_undo();
                                    let col = self.sprite_editor.outline_color;
                                    let idx = self.sprite_editor.active_frame;
                                    if let Some(c) = self.sprite_editor.frames.get_mut(idx) {
                                        *c = c.auto_outline(col, true);
                                        self.sprite_editor.texture_dirty = true;
                                        self.sprite_editor.preview_frame_rendered = usize::MAX;
                                    }
                                }
                                if ui.button("Auto Shadow").clicked() {
                                    self.sprite_editor.push_undo();
                                    let idx = self.sprite_editor.active_frame;
                                    if let Some(c) = self.sprite_editor.frames.get_mut(idx) {
                                        *c = c.auto_shadow(1, 1, [0, 0, 0, 120]);
                                        self.sprite_editor.texture_dirty = true;
                                        self.sprite_editor.preview_frame_rendered = usize::MAX;
                                    }
                                }
                                if ui.button(tr("Mirror L->R")).clicked() {
                                    self.sprite_editor.push_undo();
                                    let idx = self.sprite_editor.active_frame;
                                    if let Some(c) = self.sprite_editor.frames.get_mut(idx) {
                                        c.mirror_horizontal(true);
                                        self.sprite_editor.texture_dirty = true;
                                        self.sprite_editor.preview_frame_rendered = usize::MAX;
                                    }
                                }
                                if ui.button(tr("Clear")).clicked() {
                                    self.sprite_editor.push_undo();
                                    let idx = self.sprite_editor.active_frame;
                                    if let Some(c) = self.sprite_editor.frames.get_mut(idx) {
                                        c.clear();
                                        self.sprite_editor.texture_dirty = true;
                                        self.sprite_editor.preview_frame_rendered = usize::MAX;
                                    }
                                }
                            });

                            ui.separator();
                            ui.strong("Color & Palette");
                            ui.horizontal(|ui| {
                                ui.label(tr("Active:"));
                                edit_rgba_u8(ui, &mut self.sprite_editor.active_color);
                                ui.label(tr("Outline:"));
                                edit_rgba_u8(ui, &mut self.sprite_editor.outline_color);
                            });
                            egui::ComboBox::from_label("Palette")
                                .selected_text(&self.sprite_editor.palette_name)
                                .show_ui(ui, |ui| {
                                    for name in Palette::builtin_names() {
                                        ui.selectable_value(
                                            &mut self.sprite_editor.palette_name,
                                            (*name).to_string(),
                                            *name,
                                        );
                                    }
                                });
                            if let Ok(pal) = Palette::load(&self.sprite_editor.palette_name) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                                    for (name, rgba) in pal.colors() {
                                        let col = Color32::from_rgba_unmultiplied(
                                            rgba[0], rgba[1], rgba[2], rgba[3],
                                        );
                                        let is_active = self.sprite_editor.active_color == *rgba;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::splat(18.0),
                                            egui::Sense::click(),
                                        );
                                        ui.painter().rect_filled(rect, 2.0, col);
                                        if is_active {
                                            ui.painter().rect_stroke(
                                                rect,
                                                2.0,
                                                egui::Stroke::new(2.0, Color32::WHITE),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                        if resp.on_hover_text(name).clicked() {
                                            self.sprite_editor.active_color = *rgba;
                                            if self.sprite_editor.tool == SpriteTool::Eraser {
                                                self.sprite_editor.tool = SpriteTool::Pencil;
                                            }
                                        }
                                    }
                                });
                            }
                        });
                    });

                egui::Panel::right("sprite_editor_frames")
                    .resizable(false)
                    .exact_size(185.0)
                    .show(ui, |ui| {
                        ui.strong(format!("Frames ({})", self.sprite_editor.frames.len()));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(tr("+ Frame")).clicked() {
                                self.sprite_editor.push_undo();
                                let (w, h) = self
                                    .sprite_editor
                                    .frames
                                    .first()
                                    .map(|c| (c.width(), c.height()))
                                    .unwrap_or((24, 24));
                                if let Ok(blank) = Canvas::new(w, h) {
                                    self.sprite_editor.frames.push(blank);
                                    self.sprite_editor.active_frame =
                                        self.sprite_editor.frames.len() - 1;
                                    self.sprite_editor.texture_dirty = true;
                                }
                            }
                            if ui.button(tr("Duplicate")).clicked()
                                && let Some(cur) = self
                                    .sprite_editor
                                    .frames
                                    .get(self.sprite_editor.active_frame)
                                    .cloned()
                            {
                                self.sprite_editor.push_undo();
                                let insert_at = self.sprite_editor.active_frame + 1;
                                self.sprite_editor.frames.insert(insert_at, cur);
                                self.sprite_editor.active_frame = insert_at;
                                self.sprite_editor.texture_dirty = true;
                            }
                            if ui
                                .add_enabled(
                                    self.sprite_editor.frames.len() > 1,
                                    egui::Button::new(tr("Delete")),
                                )
                                .clicked()
                            {
                                self.sprite_editor.push_undo();
                                let idx = self.sprite_editor.active_frame;
                                self.sprite_editor.frames.remove(idx);
                                if self.sprite_editor.active_frame >= self.sprite_editor.frames.len()
                                {
                                    self.sprite_editor.active_frame =
                                        self.sprite_editor.frames.len() - 1;
                                }
                                self.sprite_editor.texture_dirty = true;
                                self.sprite_editor.preview_frame_rendered = usize::MAX;
                            }
                        });
                        egui::ScrollArea::vertical()
                            .max_height(150.0)
                            .show(ui, |ui| {
                                let count = self.sprite_editor.frames.len();
                                for i in 0..count {
                                    let selected = i == self.sprite_editor.active_frame;
                                    if ui
                                        .selectable_label(selected, format!("Frame {}", i + 1))
                                        .clicked()
                                    {
                                        self.sprite_editor.active_frame = i;
                                        self.sprite_editor.texture_dirty = true;
                                    }
                                }
                            });

                        ui.separator();
                        ui.strong("Animation Preview");
                        if self.sprite_editor.anim_playing && self.sprite_editor.frames.len() > 1 {
                            let step_dur = (1.0 / self.sprite_editor.anim_fps.max(1.0)).max(0.01);
                            self.sprite_editor.anim_accum += dt;
                            if self.sprite_editor.anim_accum >= step_dur {
                                self.sprite_editor.anim_accum = 0.0;
                                self.sprite_editor.anim_preview_frame =
                                    (self.sprite_editor.anim_preview_frame + 1)
                                        % self.sprite_editor.frames.len();
                            }
                        } else if !self.sprite_editor.anim_playing {
                            self.sprite_editor.anim_preview_frame = self.sprite_editor.active_frame;
                        }
                        if self.sprite_editor.anim_preview_frame >= self.sprite_editor.frames.len() {
                            self.sprite_editor.anim_preview_frame = 0;
                        }
                        let preview_idx = self.sprite_editor.anim_preview_frame;
                        if (self.sprite_editor.preview_frame_rendered != preview_idx
                            || self.sprite_editor.preview_texture.is_none())
                            && let Some(frame) = self.sprite_editor.frames.get(preview_idx)
                        {
                            let cimg = egui::ColorImage::from_rgba_unmultiplied(
                                [frame.width() as usize, frame.height() as usize],
                                &frame.to_rgba_bytes(),
                            );
                            self.sprite_editor.preview_texture = Some(ctx.load_texture(
                                "sprite_editor_preview",
                                cimg,
                                egui::TextureOptions::NEAREST,
                            ));
                            self.sprite_editor.preview_frame_rendered = preview_idx;
                        }
                        let (p_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(96.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(p_rect, 4.0, Color32::from_rgb(16, 20, 28));
                        if let Some(tex) = &self.sprite_editor.preview_texture {
                            ui.painter().image(
                                tex.id(),
                                p_rect.shrink(4.0),
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        }
                        ui.painter().rect_stroke(
                            p_rect,
                            4.0,
                            egui::Stroke::new(1.0, BORDER),
                            egui::StrokeKind::Inside,
                        );
                        ui.horizontal(|ui| {
                            let play_txt = if self.sprite_editor.anim_playing {
                                "Pause"
                            } else {
                                "Play"
                            };
                            if ui.button(play_txt).clicked() {
                                self.sprite_editor.anim_playing = !self.sprite_editor.anim_playing;
                            }
                            ui.add(
                                egui::DragValue::new(&mut self.sprite_editor.anim_fps)
                                    .range(1.0..=30.0)
                                    .speed(0.2)
                                    .prefix("FPS:"),
                            );
                        });
                        if self.sprite_editor.frames.len() > 1 {
                            ui.label(
                                RichText::new(format!(
                                    "Export grid: [{}, 1]",
                                    self.sprite_editor.frames.len()
                                ))
                                .small()
                                .color(MUTED),
                            );
                        }
                    });

                egui::CentralPanel::default().show(ui, |ui| {
                    if (self.sprite_editor.texture_dirty
                        || self.sprite_editor.canvas_texture.is_none())
                        && let Some(frame) =
                            self.sprite_editor.frames.get(self.sprite_editor.active_frame)
                    {
                        let cimg = egui::ColorImage::from_rgba_unmultiplied(
                            [frame.width() as usize, frame.height() as usize],
                            &frame.to_rgba_bytes(),
                        );
                        self.sprite_editor.canvas_texture = Some(ctx.load_texture(
                            "sprite_editor_canvas",
                            cimg,
                            egui::TextureOptions::NEAREST,
                        ));
                        self.sprite_editor.texture_dirty = false;
                    }

                    let Some((cw, ch)) = self
                        .sprite_editor
                        .frames
                        .get(self.sprite_editor.active_frame)
                        .map(|c| (c.width(), c.height()))
                    else {
                        return;
                    };

                    let zoom = self.sprite_editor.zoom;
                    let canvas_size = Vec2::new(cw as f32 * zoom, ch as f32 * zoom);
                    egui::ScrollArea::both().show(ui, |ui| {
                        let (rect, resp) = ui.allocate_exact_size(
                            canvas_size,
                            egui::Sense::click_and_drag(),
                        );
                        let painter = ui.painter_at(rect);
                        for py in 0..ch {
                            for px in 0..cw {
                                let tile_col = if (px + py) % 2 == 0 {
                                    Color32::from_rgb(36, 40, 50)
                                } else {
                                    Color32::from_rgb(26, 29, 38)
                                };
                                let p_min = egui::pos2(
                                    rect.min.x + px as f32 * zoom,
                                    rect.min.y + py as f32 * zoom,
                                );
                                painter.rect_filled(
                                    egui::Rect::from_min_size(p_min, Vec2::splat(zoom)),
                                    0.0,
                                    tile_col,
                                );
                            }
                        }
                        if let Some(tex) = &self.sprite_editor.canvas_texture {
                            painter.image(
                                tex.id(),
                                rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        }
                        if self.sprite_editor.show_grid && zoom >= 6.0 {
                            let stroke =
                                egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26));
                            for gx in 0..=cw {
                                let x = rect.min.x + gx as f32 * zoom;
                                painter.vline(x, rect.y_range(), stroke);
                            }
                            for gy in 0..=ch {
                                let y = rect.min.y + gy as f32 * zoom;
                                painter.hline(rect.x_range(), y, stroke);
                            }
                        }
                        if self.sprite_editor.symmetry_x {
                            let mid_x = rect.min.x + (cw as f32 * 0.5) * zoom;
                            painter.vline(
                                mid_x,
                                rect.y_range(),
                                egui::Stroke::new(1.5, ACCENT),
                            );
                        }

                        if let Some(pos) = resp.hover_pos() {
                            let px = ((pos.x - rect.min.x) / zoom).floor() as i32;
                            let py = ((pos.y - rect.min.y) / zoom).floor() as i32;
                            if px >= 0 && py >= 0 && (px as u32) < cw && (py as u32) < ch {
                                let hl = egui::Rect::from_min_size(
                                    egui::pos2(
                                        rect.min.x + px as f32 * zoom,
                                        rect.min.y + py as f32 * zoom,
                                    ),
                                    Vec2::splat(zoom),
                                );
                                painter.rect_stroke(
                                    hl,
                                    0.0,
                                    egui::Stroke::new(1.5, Color32::WHITE),
                                    egui::StrokeKind::Inside,
                                );

                                let primary_down =
                                    ui.input(|i| i.pointer.primary_down());
                                let secondary_down =
                                    ui.input(|i| i.pointer.secondary_down());
                                let primary_pressed =
                                    ui.input(|i| i.pointer.primary_pressed());
                                let secondary_pressed =
                                    ui.input(|i| i.pointer.secondary_pressed());

                                if (primary_pressed || secondary_pressed)
                                    && !self.sprite_editor.stroke_active
                                {
                                    if self.sprite_editor.tool != SpriteTool::Eyedropper
                                        || secondary_pressed
                                    {
                                        self.sprite_editor.push_undo();
                                    }
                                    self.sprite_editor.stroke_active = true;
                                }
                                if (resp.clicked() || resp.dragged())
                                    && (primary_down || secondary_down)
                                {
                                    self.sprite_editor.apply_point_tool(
                                        px,
                                        py,
                                        secondary_down,
                                    );
                                }
                            }
                        }
                        if !ui.input(|i| i.pointer.any_down()) {
                            self.sprite_editor.stroke_active = false;
                        }
                    });
                });
            });

        if !open {
            self.sprite_editor.open = false;
        }

        if let Some(rel) = load_rel_requested {
            self.open_sprite_in_editor(Some(&rel));
        }

        if save_requested {
            self.save_sprite_editor_png(None);
        }
        if export_as_requested {
            let base_dir = self
                .runtime
                .world
                .project_root
                .as_ref()
                .map(|r| r.join("assets").join("textures"))
                .unwrap_or_else(|| PathBuf::from(&self.settings.exports_dir).join("sprites"));
            let default_name = Path::new(self.sprite_editor.save_path.trim())
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if s.to_ascii_lowercase().ends_with(".png") {
                        s.to_string()
                    } else {
                        format!("{s}.png")
                    }
                })
                .unwrap_or_else(|| String::from("sprite.png"));
            if let Some(chosen) =
                crate::config::save_file_dialog(&base_dir, &default_name, "PNG Image", &["png"])
            {
                self.save_sprite_editor_png(Some(chosen));
            }
        }
    }

    fn save_sprite_editor_png(&mut self, explicit_path: Option<PathBuf>) {
        let project_root = self.runtime.world.project_root.clone();
        let (full, rel_display) = if let Some(abs) = explicit_path {
            let disp = abs.display().to_string();
            (abs, disp)
        } else {
            let raw = self.sprite_editor.save_path.trim();
            let raw_path = Path::new(raw);
            if raw_path.is_absolute() {
                let mut p = raw_path.to_path_buf();
                if p.extension().is_none() {
                    p.set_extension("png");
                }
                let disp = p.display().to_string();
                (p, disp)
            } else if let Some(root) = &project_root {
                let raw_rel = raw.replace('\\', "/");
                let rel = if raw_rel.is_empty() {
                    String::from("assets/textures/new_sprite.png")
                } else if raw_rel.contains('/') {
                    if raw_rel.to_ascii_lowercase().ends_with(".png") {
                        raw_rel
                    } else {
                        format!("{raw_rel}.png")
                    }
                } else {
                    let stem = sanitize_asset_stem(raw_rel.trim_end_matches(".png"));
                    format!("assets/textures/{stem}.png")
                };
                (root.join(&rel), rel)
            } else {
                let name_part = raw_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("new_sprite");
                let stem = sanitize_asset_stem(name_part);
                let out = PathBuf::from(&self.settings.exports_dir)
                    .join("sprites")
                    .join(format!("{stem}.png"));
                let disp = out.display().to_string();
                (out, disp)
            }
        };
        if let Some(parent) = full.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            self.sprite_editor.status = format!("[ERR] {err}");
            return;
        }
        let save_res = if self.sprite_editor.frames.len() <= 1 {
            if let Some(frame) = self.sprite_editor.frames.first() {
                frame.save_png(&full).map(|()| ([1, 1], frame.width(), frame.height()))
            } else {
                return;
            }
        } else {
            let _ = pack_spritesheet(&self.sprite_editor.frames, None);
            save_spritesheet(&self.sprite_editor.frames, &full, None)
        };
        match save_res {
            Ok((grid, w, h)) => {
                self.sprite_editor.save_path = rel_display.clone();
                self.sprite_editor.status = format!("Saved {w}x{h} grid [{}, {}]", grid[0], grid[1]);
                self.egui_textures.remove(&full);
                if project_root.is_some() {
                    self.pending_texture_invalidations.push(rel_display.clone());
                }
                self.runtime.world.log(
                    LogLevel::Info,
                    "sprite_editor",
                    format!("Saved {rel_display} ({w}x{h})"),
                );
            }
            Err(err) => {
                self.sprite_editor.status = format!("[ERR] {err}");
            }
        }
    }
}

fn edit_rgba_u8(ui: &mut egui::Ui, rgba: &mut Rgba) {
    let mut srgba = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
    if ui.color_edit_button_srgba(&mut srgba).changed() {
        *rgba = [srgba.r(), srgba.g(), srgba.b(), srgba.a()];
    }
}
