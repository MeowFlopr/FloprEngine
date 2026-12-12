use crate::config::{EditorSettings, save_file_dialog};
use crate::icon::Icon;
use crate::locale::tr;
use crate::theme::{self, draw_primary_button, draw_tonal_button, heading, with_alpha};
use egui::{Color32, ColorImage, CornerRadius, Rect, RichText, Stroke, TextureHandle, Vec2};
use flopr_art::{
    ArtLayer, ArtSpec, BlendMode, ColorStop, CornerRadii, DropShadowSpec, FillStyle, InnerAoSpec,
    OutlineSpec, SdfNode, SdfShape, ShadingMode, SurfaceTexture, render_spec,
};
use std::fs;
use std::path::{Path, PathBuf};

const ART_TEMPLATES: &[&str] = &["Crystal Gem", "Health Potion", "Cyber Badge", "Forest Slime"];
const ART_PALETTES: &[&str] = &["fantasy", "pastel", "hollow", "cyberpunk", "cozy", "cel_anime"];
const ART_SIZES: &[u32] = &[128, 256, 512, 1024];

pub struct Art2DStudioState {
    pub template_idx: usize,
    pub output_name: String,
    pub width: u32,
    pub height: u32,
    pub ssaa: u32,
    pub palette: String,
    pub spec_text: String,
    pub status: String,
    pub preview: Option<TextureHandle>,
    pub last_rgba: Option<(u32, u32, Vec<u8>)>,
}

impl Default for Art2DStudioState {
    fn default() -> Self {
        let mut s = Self {
            template_idx: 0,
            output_name: String::from("crystal_gem"),
            width: 256,
            height: 256,
            ssaa: 2,
            palette: String::from("fantasy"),
            spec_text: String::new(),
            status: String::new(),
            preview: None,
            last_rgba: None,
        };
        s.apply_template(0);
        s
    }
}

impl Art2DStudioState {
    pub fn apply_template(&mut self, idx: usize) {
        self.template_idx = idx.min(ART_TEMPLATES.len() - 1);
        let spec = build_starter_art_spec(self.template_idx);
        self.width = spec.width;
        self.height = spec.height;
        self.ssaa = spec.ssaa;
        self.palette = spec.palette.clone().unwrap_or_else(|| String::from("fantasy"));
        self.output_name = ART_TEMPLATES[self.template_idx]
            .to_ascii_lowercase()
            .replace(' ', "_");
        if let Ok(ron_text) = spec.to_ron_pretty() {
            self.spec_text = ron_text;
        }
        self.status.clear();
    }

    pub fn parse_effective_spec(&self) -> Result<ArtSpec, String> {
        let trimmed = self.spec_text.trim();
        let mut spec = if trimmed.starts_with('{') {
            serde_json::from_str::<ArtSpec>(trimmed).map_err(|e| format!("JSON: {e}"))?
        } else {
            ArtSpec::from_ron(trimmed).map_err(|e| format!("RON: {e}"))?
        };
        spec.width = self.width.clamp(32, 2048);
        spec.height = self.height.clamp(32, 2048);
        spec.ssaa = self.ssaa.clamp(1, 4);
        if !self.palette.trim().is_empty() {
            spec.palette = Some(self.palette.clone());
        }
        Ok(spec)
    }

    pub fn render_preview(&mut self, ctx: Option<&egui::Context>) {
        let spec = match self.parse_effective_spec() {
            Ok(s) => s,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        match render_spec(&spec) {
            Ok(rendered) => {
                let w = rendered.canvas.width();
                let h = rendered.canvas.height();
                let pixels = rendered.canvas.pixels().to_vec();
                if let Some(c) = ctx {
                    let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
                    let tex = c.load_texture("studio_art2d_preview", img, egui::TextureOptions::LINEAR);
                    self.preview = Some(tex);
                }
                self.last_rgba = Some((w, h, pixels));
                self.status = format!("Rendered {w}x{h} (SSAA {}x)", spec.ssaa);
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
            }
        }
    }

    fn save_png_to(&mut self, path: &Path) {
        let spec = match self.parse_effective_spec() {
            Ok(s) => s,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        match render_spec(&spec) {
            Ok(rendered) => {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                    && let Err(err) = fs::create_dir_all(parent)
                {
                    self.status = format!("[ERR] {err}");
                    return;
                }
                match rendered.canvas.save_png(path) {
                    Ok(()) => {
                        self.status = format!("Saved {}", path.display());
                    }
                    Err(err) => {
                        self.status = format!("[ERR] {err}");
                    }
                }
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
            }
        }
    }

    fn save_ron_to(&mut self, path: &Path) {
        let spec = match self.parse_effective_spec() {
            Ok(s) => s,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        let ron_text = match spec.to_ron_pretty() {
            Ok(t) => t,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.status = format!("[ERR] {err}");
            return;
        }
        match fs::write(path, ron_text) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(err) => self.status = format!("[ERR] {err}"),
        }
    }
}

pub fn draw(ui: &mut egui::Ui, state: &mut Art2DStudioState, settings: &EditorSettings) {
    let p = theme::palette();
    if state.preview.is_none() && state.status.is_empty() {
        state.render_preview(Some(ui.ctx()));
    }

    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Template:"));
        egui::ComboBox::from_id_salt("studio_art_tpl")
            .selected_text(ART_TEMPLATES[state.template_idx])
            .show_ui(ui, |ui| {
                for (i, name) in ART_TEMPLATES.iter().enumerate() {
                    if ui.selectable_label(state.template_idx == i, *name).clicked() {
                        state.apply_template(i);
                        state.render_preview(Some(ui.ctx()));
                    }
                }
            });

        ui.label(tr("Palette:"));
        egui::ComboBox::from_id_salt("studio_art_pal")
            .selected_text(&state.palette)
            .show_ui(ui, |ui| {
                for pal in ART_PALETTES {
                    if ui.selectable_label(state.palette == *pal, *pal).clicked() {
                        state.palette = (*pal).to_string();
                    }
                }
            });

        ui.label(tr("Size:"));
        egui::ComboBox::from_id_salt("studio_art_size")
            .selected_text(format!("{}x{}", state.width, state.height))
            .show_ui(ui, |ui| {
                for &sz in ART_SIZES {
                    if ui
                        .selectable_label(state.width == sz && state.height == sz, format!("{sz}x{sz}"))
                        .clicked()
                    {
                        state.width = sz;
                        state.height = sz;
                    }
                }
            });

        ui.label("SSAA:");
        egui::ComboBox::from_id_salt("studio_art_ssaa")
            .selected_text(format!("{}x", state.ssaa))
            .show_ui(ui, |ui| {
                for s in [1u32, 2, 4] {
                    if ui.selectable_label(state.ssaa == s, format!("{s}x")).clicked() {
                        state.ssaa = s;
                    }
                }
            });
    });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Name:"));
        ui.add(egui::TextEdit::singleline(&mut state.output_name).desired_width(170.0));
        if draw_primary_button(ui, Some(Icon::Sprite), tr("Render"), Vec2::new(96.0, 30.0), p.primary)
            .clicked()
        {
            state.render_preview(Some(ui.ctx()));
        }
        let art_dir = PathBuf::from(&settings.exports_dir).join("art");
        let stem = sanitize_stem(&state.output_name, "art");
        if draw_tonal_button(ui, Some(Icon::Save), tr("Save PNG"), Vec2::new(100.0, 30.0)).clicked()
        {
            state.save_png_to(&art_dir.join(format!("{stem}.png")));
        }
        if draw_tonal_button(ui, None, tr("Export PNG As..."), Vec2::new(122.0, 30.0)).clicked() {
            if let Some(chosen) =
                save_file_dialog(&art_dir, &format!("{stem}.png"), "PNG Image", &["png"])
            {
                state.save_png_to(&chosen);
            }
        }
        if draw_tonal_button(ui, None, tr("Save .art.ron"), Vec2::new(106.0, 30.0)).clicked() {
            state.save_ron_to(&art_dir.join(format!("{stem}.art.ron")));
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
                ui.label(heading(tr("Preview"), 14.0));
                ui.add_space(6.0);
                let box_sz = preview_side - 24.0;
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(box_sz), egui::Sense::hover());
                paint_checkerboard(ui.painter(), rect);
                if let Some(tex) = &state.preview {
                    let sz = tex.size_vec2();
                    let scale = (rect.width() / sz.x.max(1.0)).min(rect.height() / sz.y.max(1.0));
                    let draw_sz = sz * scale;
                    let draw_rect = Rect::from_center_size(rect.center(), draw_sz);
                    ui.painter().image(
                        tex.id(),
                        draw_rect,
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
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
                ui.label(heading(tr("ArtSpec (RON / JSON)"), 14.0));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("studio_art_spec_scroll")
                    .max_height((avail.y - 40.0).max(280.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.spec_text)
                                .code_editor()
                                .desired_rows(18)
                                .desired_width(f32::INFINITY),
                        );
                    });
            });
    });
}

fn paint_checkerboard(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, CornerRadius::same(10), Color32::from_rgb(28, 31, 38));
    let step = 16.0;
    let cols = (rect.width() / step).ceil() as i32;
    let rows = (rect.height() / step).ceil() as i32;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 0 {
                let x0 = rect.left() + c as f32 * step;
                let y0 = rect.top() + r as f32 * step;
                let cell = Rect::from_min_max(
                    egui::pos2(x0, y0),
                    egui::pos2((x0 + step).min(rect.right()), (y0 + step).min(rect.bottom())),
                );
                painter.rect_filled(cell, 0.0, Color32::from_rgb(38, 42, 50));
            }
        }
    }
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

fn make_layer(shape: SdfNode, fill: FillStyle, shading: ShadingMode) -> ArtLayer {
    ArtLayer {
        name: None,
        parent: None,
        pivot: None,
        visible: true,
        opacity: 1.0,
        blend_mode: BlendMode::Normal,
        clip_to_previous: false,
        shape: SdfShape::from_node(shape),
        fill,
        shading,
        texture: SurfaceTexture::None,
        outline: None,
        shadow: None,
        inner_ao: None,
    }
}

pub fn build_starter_art_spec(idx: usize) -> ArtSpec {
    match idx {
        0 => ArtSpec {
            width: 256,
            height: 256,
            ssaa: 2,
            palette: Some(String::from("fantasy")),
            layers: vec![
                ArtLayer {
                    outline: Some(OutlineSpec {
                        width: 4.0,
                        color: Some(String::from("#142b3b")),
                        darken: 0.4,
                        inner: false,
                    }),
                    shadow: Some(DropShadowSpec {
                        offset: [0.0, 10.0],
                        blur_px: 14.0,
                        color: String::from("#00000055"),
                    }),
                    ..make_layer(
                        SdfNode::Polygon {
                            points: vec![
                                [128.0, 26.0],
                                [206.0, 96.0],
                                [182.0, 212.0],
                                [128.0, 234.0],
                                [74.0, 212.0],
                                [50.0, 96.0],
                            ],
                            round: 8.0,
                        },
                        FillStyle::LinearGradient {
                            from: [70.0, 40.0],
                            to: [190.0, 220.0],
                            stops: vec![
                                ColorStop { offset: 0.0, color: String::from("#9df9ef") },
                                ColorStop { offset: 0.5, color: String::from("#34c6d3") },
                                ColorStop { offset: 1.0, color: String::from("#19647e") },
                            ],
                        },
                        ShadingMode::SoftBevel {
                            bevel_px: 24.0,
                            ambient: 0.45,
                            diffuse: 0.65,
                            specular: 0.7,
                            shininess: 32.0,
                            rim_strength: 0.45,
                            rim_color: Some(String::from("#e0fbfc")),
                            shadow_tint: None,
                            light_dir: None,
                        },
                    )
                },
                ArtLayer {
                    opacity: 0.55,
                    blend_mode: BlendMode::Screen,
                    ..make_layer(
                        SdfNode::Polygon {
                            points: vec![[128.0, 46.0], [176.0, 98.0], [128.0, 152.0], [80.0, 98.0]],
                            round: 4.0,
                        },
                        FillStyle::Solid { color: String::from("#e8ffff") },
                        ShadingMode::Flat,
                    )
                },
            ],
            ..Default::default()
        },
        1 => ArtSpec {
            width: 256,
            height: 256,
            ssaa: 2,
            palette: Some(String::from("fantasy")),
            layers: vec![
                make_layer(
                    SdfNode::RoundedBox {
                        cx: 128.0,
                        cy: 42.0,
                        hw: 20.0,
                        hh: 14.0,
                        r: CornerRadii::Uniform(5.0),
                    },
                    FillStyle::Solid { color: String::from("#c98b52") },
                    ShadingMode::Cel {
                        steps: 2,
                        bevel_px: 8.0,
                        softness: 0.15,
                        shadow_tint: None,
                        highlight_tint: None,
                        rim_strength: 0.2,
                        specular: 0.1,
                        light_dir: None,
                    },
                ),
                ArtLayer {
                    outline: Some(OutlineSpec {
                        width: 4.0,
                        color: Some(String::from("#2b192e")),
                        darken: 0.45,
                        inner: false,
                    }),
                    inner_ao: Some(InnerAoSpec {
                        radius_px: 14.0,
                        strength: 0.35,
                        color: None,
                    }),
                    ..make_layer(
                        SdfNode::SmoothUnion {
                            k: 16.0,
                            children: vec![
                                SdfShape::from_node(SdfNode::Circle { cx: 128.0, cy: 150.0, r: 68.0 }),
                                SdfShape::from_node(SdfNode::RoundedBox {
                                    cx: 128.0,
                                    cy: 76.0,
                                    hw: 22.0,
                                    hh: 26.0,
                                    r: CornerRadii::Uniform(8.0),
                                }),
                            ],
                        },
                        FillStyle::RadialGradient {
                            center: [108.0, 130.0],
                            radius: 75.0,
                            stops: vec![
                                ColorStop { offset: 0.0, color: String::from("#ff9ebb") },
                                ColorStop { offset: 0.5, color: String::from("#e6396b") },
                                ColorStop { offset: 1.0, color: String::from("#7a123a") },
                            ],
                        },
                        ShadingMode::SoftBevel {
                            bevel_px: 20.0,
                            ambient: 0.4,
                            diffuse: 0.65,
                            specular: 0.85,
                            shininess: 40.0,
                            rim_strength: 0.4,
                            rim_color: None,
                            shadow_tint: None,
                            light_dir: None,
                        },
                    )
                },
            ],
            ..Default::default()
        },
        2 => ArtSpec {
            width: 256,
            height: 256,
            ssaa: 2,
            palette: Some(String::from("cyberpunk")),
            layers: vec![
                ArtLayer {
                    outline: Some(OutlineSpec {
                        width: 3.5,
                        color: Some(String::from("#00f5d4")),
                        darken: 0.0,
                        inner: false,
                    }),
                    ..make_layer(
                        SdfNode::RoundedBox {
                            cx: 128.0,
                            cy: 128.0,
                            hw: 86.0,
                            hh: 86.0,
                            r: CornerRadii::Uniform(22.0),
                        },
                        FillStyle::LinearGradient {
                            from: [40.0, 40.0],
                            to: [216.0, 216.0],
                            stops: vec![
                                ColorStop { offset: 0.0, color: String::from("#241b4b") },
                                ColorStop { offset: 1.0, color: String::from("#0e0a24") },
                            ],
                        },
                        ShadingMode::Metallic {
                            bevel_px: 14.0,
                            roughness: 0.28,
                            light_dir: None,
                        },
                    )
                },
                make_layer(
                    SdfNode::Star {
                        cx: 128.0,
                        cy: 128.0,
                        r_outer: 56.0,
                        r_inner: 26.0,
                        points: 6,
                        round: 4.0,
                    },
                    FillStyle::LinearGradient {
                        from: [90.0, 80.0],
                        to: [170.0, 176.0],
                        stops: vec![
                            ColorStop { offset: 0.0, color: String::from("#00f5d4") },
                            ColorStop { offset: 1.0, color: String::from("#f15bb5") },
                        ],
                    },
                    ShadingMode::SoftBevel {
                        bevel_px: 10.0,
                        ambient: 0.5,
                        diffuse: 0.55,
                        specular: 0.65,
                        shininess: 24.0,
                        rim_strength: 0.5,
                        rim_color: None,
                        shadow_tint: None,
                        light_dir: None,
                    },
                ),
            ],
            ..Default::default()
        },
        _ => ArtSpec {
            width: 256,
            height: 256,
            ssaa: 2,
            palette: Some(String::from("cozy")),
            layers: vec![
                ArtLayer {
                    outline: Some(OutlineSpec {
                        width: 4.0,
                        color: Some(String::from("#1f4d2e")),
                        darken: 0.4,
                        inner: false,
                    }),
                    ..make_layer(
                        SdfNode::Ellipse { cx: 128.0, cy: 148.0, rx: 80.0, ry: 62.0 },
                        FillStyle::RadialGradient {
                            center: [108.0, 126.0],
                            radius: 82.0,
                            stops: vec![
                                ColorStop { offset: 0.0, color: String::from("#b7f78b") },
                                ColorStop { offset: 0.65, color: String::from("#48bf68") },
                                ColorStop { offset: 1.0, color: String::from("#267a44") },
                            ],
                        },
                        ShadingMode::Cel {
                            steps: 3,
                            bevel_px: 16.0,
                            softness: 0.12,
                            shadow_tint: None,
                            highlight_tint: None,
                            rim_strength: 0.35,
                            specular: 0.55,
                            light_dir: None,
                        },
                    )
                },
                make_layer(
                    SdfNode::Circle { cx: 100.0, cy: 144.0, r: 9.0 },
                    FillStyle::Solid { color: String::from("#1b2b20") },
                    ShadingMode::Flat,
                ),
                make_layer(
                    SdfNode::Circle { cx: 156.0, cy: 144.0, r: 9.0 },
                    FillStyle::Solid { color: String::from("#1b2b20") },
                    ShadingMode::Flat,
                ),
            ],
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_art_templates_render_cleanly() {
        for idx in 0..ART_TEMPLATES.len() {
            let mut state = Art2DStudioState::default();
            state.apply_template(idx);
            let spec = state.parse_effective_spec().expect("parse template");
            let rendered = render_spec(&spec).expect("render template");
            assert_eq!(rendered.canvas.width(), spec.width);
            assert_eq!(rendered.canvas.height(), spec.height);
        }
    }
}
