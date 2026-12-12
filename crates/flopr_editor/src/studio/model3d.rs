use crate::config::{EditorSettings, pick_file_dialog, save_file_dialog};
use crate::icon::Icon;
use crate::locale::tr;
use crate::theme::{self, draw_primary_button, draw_tonal_button, heading, with_alpha};
use egui::{Color32, ColorImage, CornerRadius, Rect, RichText, Stroke, TextureHandle, Vec2};
use flopr_mesh::compile_rhai_to_glb_with_options;
use std::fs;
use std::path::{Path, PathBuf};

pub const MODEL_TEMPLATES: &[(&str, &str)] = &[
    (
        "Crystal Obelisk",
        r##"model_name("CrystalObelisk");
model_anchor_to_ground(true);
mat("stone", #{ color: "#3b4252", metallic: 0.05, roughness: 0.85 });
mat("crystal", #{ color: "#4ecdc4", metallic: 0.1, roughness: 0.18, emissive: "#2ee6d6", emissive_strength: 1.6 });
let base = bevel_cylinder(0.62, 0.48, 0.0, 0.35, 0.04, 1, 6).translate(0, 0.175, 0);
let spire = bevel_cylinder(0.32, 0.06, 0.0, 1.35, 0.03, 1, 6).translate(0, 1.05, 0);
add_part("base", base, "stone");
add_part("spire", spire, "crystal");
"##,
    ),
    (
        "Stylized Crate",
        r##"model_name("StylizedCrate");
model_anchor_to_ground(true);
mat("wood", #{ color: "#8d5b34", metallic: 0.0, roughness: 0.72, pattern: "Wood", pattern_amount: 0.5 });
mat("iron", #{ color: "#4c566a", metallic: 0.8, roughness: 0.35 });
let core = bevel_box([0.92, 0.92, 0.92], 0.04, 1).translate(0, 0.5, 0);
let trim_b = bevel_box([1.0, 0.12, 1.0], 0.02, 1).translate(0, 0.1, 0);
let trim_t = bevel_box([1.0, 0.12, 1.0], 0.02, 1).translate(0, 0.9, 0);
add_part("core", core, "wood");
add_part("trim_bottom", trim_b, "iron");
add_part("trim_top", trim_t, "iron");
"##,
    ),
    (
        "Pine Tree",
        r##"model_name("PineTree");
model_anchor_to_ground(true);
clay_mat("bark", "#6e472b", "#3d2516", 0.25);
clay_mat("foliage", "#2d7d46", "#16402a", 0.35);
let trunk = cylinder(0.16, 0.10, 0.85, 8).translate(0, 0.425, 0);
let tier1 = cylinder(0.75, 0.18, 0.85, 9).translate(0, 1.05, 0);
let tier2 = cylinder(0.56, 0.12, 0.75, 9).translate(0, 1.62, 0);
let tier3 = cylinder(0.36, 0.02, 0.65, 9).translate(0, 2.15, 0);
add_part("trunk", trunk, "bark");
add_part("tier1", tier1, "foliage");
add_part("tier2", tier2, "foliage");
add_part("tier3", tier3, "foliage");
"##,
    ),
    (
        "Lantern Prop",
        r##"model_name("LanternProp");
model_anchor_to_ground(true);
mat("metal", #{ color: "#2b303b", metallic: 0.85, roughness: 0.32 });
mat("glow", #{ color: "#ffd166", emissive: "#ff9f1c", emissive_strength: 2.4, roughness: 0.2 });
let foot = bevel_cylinder(0.28, 0.22, 0.0, 0.12, 0.02, 1, 8).translate(0, 0.06, 0);
let glass = cylinder(0.16, 0.19, 0.42, 8).translate(0, 0.33, 0);
let cap = bevel_cylinder(0.26, 0.05, 0.0, 0.18, 0.02, 1, 8).translate(0, 0.63, 0);
add_part("foot", foot, "metal");
add_part("glass", glass, "glow");
add_part("cap", cap, "metal");
"##,
    ),
];

#[derive(Clone)]
pub struct Model3DPreviewRequest {
    pub path: PathBuf,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
}

pub struct Model3DStudioState {
    pub template_idx: usize,
    pub output_name: String,
    pub target_triangles: u32,
    pub script: String,
    pub status: String,
    pub stats_text: String,
    pub compiled_glb: Option<Vec<u8>>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub preview_tex: Option<TextureHandle>,
    pub preview_dirty: bool,
}

impl Default for Model3DStudioState {
    fn default() -> Self {
        let mut s = Self {
            template_idx: 0,
            output_name: String::from("crystal_obelisk"),
            target_triangles: 6000,
            script: String::new(),
            status: String::new(),
            stats_text: String::new(),
            compiled_glb: None,
            aabb_min: [-0.5, 0.0, -0.5],
            aabb_max: [0.5, 1.5, 0.5],
            yaw_deg: 35.0,
            pitch_deg: 18.0,
            preview_tex: None,
            preview_dirty: true,
        };
        s.apply_template(0);
        s
    }
}

impl Model3DStudioState {
    pub fn apply_template(&mut self, idx: usize) {
        self.template_idx = idx.min(MODEL_TEMPLATES.len() - 1);
        let (name, src) = MODEL_TEMPLATES[self.template_idx];
        self.output_name = name.to_ascii_lowercase().replace(' ', "_");
        self.script = src.to_string();
        self.preview_dirty = true;
        self.status.clear();
    }

    pub fn build_model(&mut self) -> Option<Model3DPreviewRequest> {
        let budget = (self.target_triangles > 0).then_some(self.target_triangles);
        match compile_rhai_to_glb_with_options(&self.script, None, budget, None) {
            Ok((compiled, _spec)) => {
                self.aabb_min = compiled.aabb_min;
                self.aabb_max = compiled.aabb_max;
                self.stats_text = format!(
                    "{} tris | {} verts | {} parts | {:.1} KB",
                    compiled.triangle_count,
                    compiled.vertex_count,
                    compiled.part_count,
                    compiled.glb_bytes.len() as f32 / 1024.0
                );
                if !compiled.warnings.is_empty() {
                    self.status = format!("Built ({} warnings)", compiled.warnings.len());
                } else {
                    self.status = String::from("Compiled GLB");
                }
                let preview_path = std::env::temp_dir().join("flopr_studio_preview.glb");
                let _ = fs::write(&preview_path, &compiled.glb_bytes);
                self.compiled_glb = Some(compiled.glb_bytes);
                self.preview_dirty = false;
                Some(self.make_preview_request(preview_path))
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
                None
            }
        }
    }

    pub fn make_preview_request(&self, path: PathBuf) -> Model3DPreviewRequest {
        Model3DPreviewRequest {
            path,
            aabb_min: self.aabb_min,
            aabb_max: self.aabb_max,
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg,
        }
    }

    pub fn finish_preview(&mut self, ctx: &egui::Context, image: ColorImage) {
        let tex = ctx.load_texture("studio_model3d_preview", image, egui::TextureOptions::LINEAR);
        self.preview_tex = Some(tex);
    }

    fn save_glb_to(&mut self, path: &Path) {
        if self.compiled_glb.is_none() || self.preview_dirty {
            let _ = self.build_model();
        }
        let Some(bytes) = self.compiled_glb.as_ref() else {
            return;
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.status = format!("[ERR] {err}");
            return;
        }
        match fs::write(path, bytes) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(err) => self.status = format!("[ERR] {err}"),
        }
    }

    fn save_rhai_to(&mut self, path: &Path) {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.status = format!("[ERR] {err}");
            return;
        }
        match fs::write(path, &self.script) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(err) => self.status = format!("[ERR] {err}"),
        }
    }
}

pub fn draw(
    ui: &mut egui::Ui,
    state: &mut Model3DStudioState,
    settings: &EditorSettings,
) -> Option<Model3DPreviewRequest> {
    let p = theme::palette();
    let mut preview_req = None;
    if state.compiled_glb.is_none() && state.status.is_empty() {
        preview_req = state.build_model();
    }

    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Template:"));
        egui::ComboBox::from_id_salt("studio_m3d_tpl")
            .selected_text(MODEL_TEMPLATES[state.template_idx].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in MODEL_TEMPLATES.iter().enumerate() {
                    if ui.selectable_label(state.template_idx == i, *name).clicked() {
                        state.apply_template(i);
                        preview_req = state.build_model();
                    }
                }
            });

        let models_dir = PathBuf::from(&settings.exports_dir).join("models");
        if draw_tonal_button(ui, Some(Icon::Folder), tr("Load .rhai..."), Vec2::new(112.0, 30.0))
            .clicked()
            && let Some(chosen) =
                pick_file_dialog(&models_dir, "Model3D Rhai", &["rhai", "model3d.rhai"])
        {
            match fs::read_to_string(&chosen) {
                Ok(src) => {
                    state.script = src;
                    if let Some(stem) = chosen.file_stem().and_then(|s| s.to_str()) {
                        state.output_name = stem.trim_end_matches(".model3d").to_string();
                    }
                    preview_req = state.build_model();
                }
                Err(err) => state.status = format!("[ERR] {err}"),
            }
        }

        ui.label(tr("Triangles:"));
        ui.add(
            egui::DragValue::new(&mut state.target_triangles)
                .range(500..=30000)
                .speed(100),
        );
    });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Name:"));
        ui.add(egui::TextEdit::singleline(&mut state.output_name).desired_width(170.0));
        if draw_primary_button(
            ui,
            Some(Icon::Cube),
            tr("Build & Preview 3D"),
            Vec2::new(146.0, 30.0),
            p.primary,
        )
        .clicked()
        {
            preview_req = state.build_model();
        }
        let models_dir = PathBuf::from(&settings.exports_dir).join("models");
        let stem = sanitize_stem(&state.output_name, "model");
        if draw_tonal_button(ui, Some(Icon::Save), tr("Save .glb"), Vec2::new(98.0, 30.0)).clicked()
        {
            state.save_glb_to(&models_dir.join(format!("{stem}.glb")));
        }
        if draw_tonal_button(ui, None, tr("Export .glb As..."), Vec2::new(124.0, 30.0)).clicked()
            && let Some(chosen) =
                save_file_dialog(&models_dir, &format!("{stem}.glb"), "glTF Binary", &["glb"])
        {
            state.save_glb_to(&chosen);
        }
        if draw_tonal_button(ui, None, tr("Save .model3d.rhai"), Vec2::new(130.0, 30.0)).clicked() {
            state.save_rhai_to(&models_dir.join(format!("{stem}.model3d.rhai")));
        }
        if !state.status.is_empty() {
            ui.label(RichText::new(&state.status).small().color(p.muted));
        }
    });

    ui.add_space(10.0);
    let avail = ui.available_size();
    let preview_side = (avail.x * 0.42).clamp(240.0, 420.0);
    ui.horizontal_top(|ui| {
        egui::Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
            .corner_radius(14)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(preview_side);
                ui.horizontal(|ui| {
                    ui.label(heading(tr("3D Viewport"), 14.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr("Reset View")).clicked() {
                            state.yaw_deg = 35.0;
                            state.pitch_deg = 18.0;
                            let preview_path = std::env::temp_dir().join("flopr_studio_preview.glb");
                            if preview_path.is_file() {
                                preview_req = Some(state.make_preview_request(preview_path));
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                let box_sz = preview_side - 24.0;
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::splat(box_sz), egui::Sense::drag());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(20, 23, 29));
                if resp.dragged() {
                    let delta = resp.drag_delta();
                    state.yaw_deg = (state.yaw_deg + delta.x * 0.65) % 360.0;
                    state.pitch_deg = (state.pitch_deg + delta.y * 0.45).clamp(-65.0, 75.0);
                }
                if resp.drag_stopped() {
                    let preview_path = std::env::temp_dir().join("flopr_studio_preview.glb");
                    if preview_path.is_file() {
                        preview_req = Some(state.make_preview_request(preview_path));
                    }
                }
                if let Some(tex) = &state.preview_tex {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        tr("Click 'Build & Preview 3D'"),
                        egui::FontId::proportional(13.0),
                        p.muted,
                    );
                }
                ui.add_space(4.0);
                if !state.stats_text.is_empty() {
                    ui.label(RichText::new(&state.stats_text).small().color(p.muted));
                }
            });

        ui.add_space(8.0);
        egui::Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
            .corner_radius(14)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_min_width((avail.x - preview_side - 44.0).max(260.0));
                ui.label(heading(tr("Rhai 3D Script (.model3d.rhai)"), 14.0));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("studio_m3d_script_scroll")
                    .max_height((avail.y - 40.0).max(280.0))
                    .show(ui, |ui| {
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut state.script)
                                .code_editor()
                                .desired_rows(18)
                                .desired_width(f32::INFINITY),
                        );
                        if resp.changed() {
                            state.preview_dirty = true;
                        }
                    });
            });
    });

    preview_req
}

fn sanitize_stem(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_model3d_templates_compile_cleanly() {
        for idx in 0..MODEL_TEMPLATES.len() {
            let mut state = Model3DStudioState::default();
            state.apply_template(idx);
            let (compiled, _spec) =
                compile_rhai_to_glb_with_options(&state.script, None, Some(6000), None)
                    .expect("compile starter model3d");
            assert!(compiled.triangle_count > 0);
            assert!(!compiled.glb_bytes.is_empty());
        }
    }
}
