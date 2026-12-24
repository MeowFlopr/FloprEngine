pub mod art2d;
pub mod model3d;
pub mod music;

pub use model3d::Model3DPreviewRequest;

use crate::config::{EditorSettings, open_in_file_manager, pick_folder_dialog, save_file_dialog};
use crate::hub::HubAction;
use crate::icon::Icon;
use crate::locale::tr;
use crate::theme::{self, draw_primary_button, draw_tonal_button, heading, with_alpha};
use egui::{Color32, CornerRadius, RichText, Stroke, StrokeKind, Vec2};
use flopr_sfx::{AudioBuffer, PresetKind, RenderedSfx, SfxSpec, SfxStyle, render_spec};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioTool {
    #[default]
    Overview,
    Pixel2D,
    Art2D,
    Model3D,
    Sfx,
    Music,
}

pub struct StudioState {
    pub tool: StudioTool,
    pub art2d: art2d::Art2DStudioState,
    pub model3d: model3d::Model3DStudioState,
    pub music: music::MusicStudioState,
    pub pending_model_preview: Option<Model3DPreviewRequest>,
    pub quick_sfx_preset: PresetKind,
    pub quick_sfx_style: SfxStyle,
    pub quick_sfx_seed: u64,
    pub quick_sfx_name: String,
    pub quick_sfx_rendered: Option<RenderedSfx>,
    pub quick_sfx_status: String,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            tool: StudioTool::Overview,
            art2d: art2d::Art2DStudioState::default(),
            model3d: model3d::Model3DStudioState::default(),
            music: music::MusicStudioState::default(),
            pending_model_preview: None,
            quick_sfx_preset: PresetKind::Laser,
            quick_sfx_style: SfxStyle::Modern,
            quick_sfx_seed: 1337,
            quick_sfx_name: String::from("laser"),
            quick_sfx_rendered: None,
            quick_sfx_status: String::new(),
        }
    }
}

pub fn draw_studio(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    settings: &mut EditorSettings,
) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;

    egui::ScrollArea::vertical()
        .id_salt("hub_studio_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(heading(tr("Asset Studio"), 24.0));
            ui.label(
                RichText::new(tr(
                    "Generate 2D art, 3D models, SFX, and music without creating a game project.",
                ))
                .color(p.muted),
            );
            ui.add_space(10.0);

            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Export Folder:"));
                ui.add(
                    egui::TextEdit::singleline(&mut settings.exports_dir).desired_width(300.0),
                );
                if draw_tonal_button(ui, Some(Icon::Folder), tr("Browse"), Vec2::new(92.0, 28.0))
                    .clicked()
                    && let Some(dir) = pick_folder_dialog(Some(&settings.exports_dir))
                {
                    settings.exports_dir = dir.display().to_string();
                    settings.save();
                }
                if draw_tonal_button(ui, None, tr("Open Folder"), Vec2::new(104.0, 28.0)).clicked()
                {
                    let dir = PathBuf::from(&settings.exports_dir);
                    if !dir.exists() {
                        let _ = fs::create_dir_all(&dir);
                    }
                    open_in_file_manager(&dir);
                }
            });

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                for (tool, icon, label) in [
                    (StudioTool::Overview, Icon::Particles, "All Generators"),
                    (StudioTool::Pixel2D, Icon::Tile, "Pixel 2D"),
                    (StudioTool::Art2D, Icon::Sprite, "Vector/SDF 2D"),
                    (StudioTool::Model3D, Icon::Cube, "3D Model"),
                    (StudioTool::Sfx, Icon::Play, "SFX"),
                    (StudioTool::Music, Icon::Particles, "Music"),
                ] {
                    let active = state.tool == tool;
                    let clicked = if active {
                        draw_primary_button(
                            ui,
                            Some(icon),
                            tr(label),
                            Vec2::new(112.0, 32.0),
                            p.primary,
                        )
                        .clicked()
                    } else {
                        draw_tonal_button(ui, Some(icon), tr(label), Vec2::new(112.0, 32.0))
                            .clicked()
                    };
                    if clicked {
                        state.tool = tool;
                    }
                }
            });

            ui.add_space(12.0);
            match state.tool {
                StudioTool::Overview => {
                    action = draw_overview(ui, state, settings);
                }
                StudioTool::Pixel2D => {
                    action = draw_pixel_panel(ui, settings);
                }
                StudioTool::Art2D => {
                    art2d::draw(ui, &mut state.art2d, settings);
                }
                StudioTool::Model3D => {
                    if let Some(req) = model3d::draw(ui, &mut state.model3d, settings) {
                        action = HubAction::RequestModel3DPreview(req);
                    }
                }
                StudioTool::Sfx => {
                    action = draw_quick_sfx(ui, state, settings);
                }
                StudioTool::Music => {
                    action = music::draw(ui, &mut state.music, settings);
                }
            }
        });

    action
}

fn preview_layout(ui: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui, f32)) {
    let width = ui.available_width();
    if width >= 720.0 {
        ui.horizontal_top(|ui| draw(ui, (width * 0.42).min(420.0)));
    } else {
        ui.vertical(|ui| draw(ui, width.min(420.0)));
    }
}

fn preview_panel(ui: &mut egui::Ui, width: Option<f32>, draw: impl FnOnce(&mut egui::Ui)) {
    let p = theme::palette();
    ui.vertical(|ui| {
        ui.set_width(width.unwrap_or_else(|| ui.available_width()));
        egui::Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
            .corner_radius(14)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                draw(ui);
            });
    });
}

fn draw_overview(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    _settings: &EditorSettings,
) -> HubAction {
    let mut action = HubAction::None;
    let cards = [
        (
            StudioTool::Pixel2D,
            Icon::Tile,
            "Pixel Sprite 2D",
            "Draw indexed pixel art & spritesheets and export PNG without a project.",
            ".png",
            false,
        ),
        (
            StudioTool::Art2D,
            Icon::Sprite,
            "Vector / SDF 2D Art",
            "Author smooth-union SDF illustrations, gradients, cel/bevel shading, and SSAA PNGs.",
            ".png / .art.ron",
            false,
        ),
        (
            StudioTool::Model3D,
            Icon::Cube,
            "3D Model (.glb)",
            "Write or tweak .model3d.rhai procedural 3D scripts with interactive studio preview.",
            ".glb / .rhai",
            false,
        ),
        (
            StudioTool::Sfx,
            Icon::Play,
            "SFX Synthesizer",
            "Generate layered sound effects, variations, and waveforms to WAV or .sfx.ron.",
            ".wav / .sfx.ron",
            true,
        ),
        (
            StudioTool::Music,
            Icon::Particles,
            "Music Tracker",
            "Compose seamless looping chiptune, ambient, boss, or cozy tracks to WAV.",
            ".wav / .music.ron",
            false,
        ),
    ];

    let p = theme::palette();
    let gap = 12.0;
    let columns = ((ui.available_width() + gap) / 360.0).floor().clamp(1.0, 3.0) as usize;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for row in cards.chunks(columns) {
            ui.columns(columns, |cells| {
                for (ui, &(tool, icon, title, desc, badge, has_full_window)) in
                    cells.iter_mut().zip(row)
                {
                    egui::Frame::new()
                        .fill(p.panel)
                        .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
                        .corner_radius(16)
                        .inner_margin(14)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.horizontal_wrapped(|ui| {
                                icon.show(ui, p.accent);
                                ui.label(heading(tr(title), 16.0));
                                ui.label(RichText::new(badge).small().color(p.accent));
                            });
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(RichText::new(tr(desc)).color(p.muted)).wrap());
                            ui.add_space(10.0);
                            ui.horizontal_wrapped(|ui| {
                                if draw_primary_button(
                                    ui,
                                    None,
                                    tr("Open"),
                                    Vec2::new(90.0, 28.0),
                                    p.primary,
                                )
                                .clicked()
                                {
                                    state.tool = tool;
                                }
                                if tool == StudioTool::Pixel2D
                                    && draw_tonal_button(
                                        ui,
                                        None,
                                        tr("Open Sprite Editor"),
                                        Vec2::new(142.0, 28.0),
                                    )
                                    .clicked()
                                {
                                    action = HubAction::OpenSpriteEditor;
                                }
                                if has_full_window
                                    && draw_tonal_button(
                                        ui,
                                        None,
                                        tr("Open Full SFX Studio"),
                                        Vec2::new(152.0, 28.0),
                                    )
                                    .clicked()
                                {
                                    action = HubAction::OpenSfxEditor;
                                }
                            });
                        });
                }
            });
        }
    });

    action
}

#[test]
fn studio_overview_keeps_all_actions_inside_the_viewport() {
    use crate::locale::{Language, set_language};

    for language in Language::ALL {
        set_language(language);
        for width in [460.0, 600.0, 707.0, 708.0, 1040.0, 1068.0, 1318.0, 1500.0] {
            let ctx = egui::Context::default();
            theme::configure_editor_style(&ctx);
            let full_hub = width == 1318.0;
            let height = if full_hub {
                778.0
            } else if width >= 1040.0 {
                700.0
            } else {
                1500.0
            };
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let mut settings = EditorSettings::default();
                if full_hub {
                    use crate::hub::{HubState, HubTab, draw_hub};
                    settings.projects_dir = String::new();
                    let mut hub = HubState::new(&settings);
                    hub.tab = HubTab::Studio;
                    draw_hub(ui, &mut hub, &mut settings, "");
                } else {
                    draw_studio(ui, &mut StudioState::default(), &mut settings);
                }
            });
            output.textures_delta.clear();
            let mut labels = Vec::new();
            for clipped in &output.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                    assert!(
                        screen
                            .intersect(clipped.clip_rect)
                            .expand(1.0)
                            .contains_rect(rect),
                        "{language:?} at {width}: {label:?} is clipped at {rect:?}"
                    );
                    labels.push(label);
                }
            }
            for (label, count) in [
                ("Open", 5),
                ("Open Sprite Editor", 1),
                ("Open Full SFX Studio", 1),
            ] {
                assert_eq!(
                    labels.iter().filter(|&&s| s == tr(label)).count(),
                    count,
                    "{language:?} at {width}: {label}"
                );
            }
        }
    }
    set_language(Language::English);
}

#[test]
fn studio_preview_and_script_fit_side_by_side_or_stack() {
    for width in [460.0, 600.0, 720.0, 1040.0, 1110.0] {
        for model in [false, true] {
            let ctx = egui::Context::default();
            theme::configure_editor_style(&ctx);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 1600.0),
                )),
                ..Default::default()
            };
            let mut state = StudioState::default();
            state.art2d.status = "Ready".into();
            state.model3d.status = "Ready".into();
            let settings = EditorSettings::default();
            let mut bounds = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                if model {
                    model3d::draw(ui, &mut state.model3d, &settings);
                } else {
                    art2d::draw(ui, &mut state.art2d, &settings);
                }
                bounds = ui.min_rect();
            });
            output.textures_delta.clear();
            assert!(
                bounds.right() <= width + 1.0,
                "3D={model}, {width}: {bounds:?}"
            );
            let heading_pos = |title: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == title => Some(t.pos),
                        _ => None,
                    })
                    .unwrap()
            };
            let (preview, editor) = if model {
                ("3D Viewport", "Rhai 3D Script (.model3d.rhai)")
            } else {
                ("Preview", "ArtSpec (RON / JSON)")
            };
            let delta = heading_pos(editor) - heading_pos(preview);
            if width < 720.0 {
                assert!(delta.y > 300.0);
            } else {
                assert!(delta.x > 280.0 && delta.y.abs() < 12.0);
            }
        }
    }
}

fn draw_pixel_panel(ui: &mut egui::Ui, settings: &EditorSettings) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(heading(tr("Pixel Sprite 2D"), 17.0));
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    "The pixel sprite & animation editor saves standalone PNGs directly into your Export Folder or any chosen path.",
                ))
                .color(p.muted),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "{}: {}",
                    tr("Default Sprite Folder"),
                    PathBuf::from(&settings.exports_dir).join("sprites").display()
                ))
                .small()
                .color(p.muted),
            );
            ui.add_space(10.0);
            if draw_primary_button(
                ui,
                Some(Icon::Tile),
                tr("Open Sprite Editor"),
                Vec2::new(178.0, 34.0),
                p.primary,
            )
            .clicked()
            {
                action = HubAction::OpenSpriteEditor;
            }
        });
    action
}

fn draw_quick_sfx(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    settings: &EditorSettings,
) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;
    if state.quick_sfx_rendered.is_none() && state.quick_sfx_status.is_empty() {
        render_quick_sfx(state);
    }

    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
        .corner_radius(14)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(heading(tr("Quick SFX Generator"), 16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if draw_tonal_button(
                        ui,
                        None,
                        tr("Open Full SFX Studio"),
                        Vec2::new(164.0, 30.0),
                    )
                    .clicked()
                    {
                        action = HubAction::OpenSfxEditor;
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Preset:"));
                egui::ComboBox::from_id_salt("studio_sfx_preset")
                    .selected_text(state.quick_sfx_preset.name())
                    .show_ui(ui, |ui| {
                        for &pk in PresetKind::ALL {
                            if ui
                                .selectable_label(state.quick_sfx_preset == pk, pk.name())
                                .clicked()
                            {
                                state.quick_sfx_preset = pk;
                                state.quick_sfx_name = pk.name().to_string();
                                render_quick_sfx(state);
                            }
                        }
                    });
                ui.label(tr("Style:"));
                for (st, label) in [(SfxStyle::Modern, "Modern"), (SfxStyle::Retro, "Retro")] {
                    if ui
                        .selectable_label(state.quick_sfx_style == st, tr(label))
                        .clicked()
                    {
                        state.quick_sfx_style = st;
                        render_quick_sfx(state);
                    }
                }
                ui.label("Seed:");
                if ui
                    .add(egui::DragValue::new(&mut state.quick_sfx_seed).speed(1))
                    .changed()
                {
                    render_quick_sfx(state);
                }
                if ui.button(tr("Randomize")).clicked() {
                    state.quick_sfx_seed = state
                        .quick_sfx_seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1)
                        ^ 0x9E37;
                    render_quick_sfx(state);
                    if let Some(r) = &state.quick_sfx_rendered {
                        action = HubAction::PlayAudioPreview(r.buffer.clone(), 0.85);
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Name:"));
                ui.add(egui::TextEdit::singleline(&mut state.quick_sfx_name).desired_width(160.0));
                if draw_primary_button(
                    ui,
                    Some(Icon::Play),
                    tr("Play"),
                    Vec2::new(88.0, 30.0),
                    p.primary,
                )
                .clicked()
                {
                    render_quick_sfx(state);
                    if let Some(r) = &state.quick_sfx_rendered {
                        action = HubAction::PlayAudioPreview(r.buffer.clone(), 0.85);
                    }
                }
                let sfx_dir = PathBuf::from(&settings.exports_dir).join("sfx");
                let stem = {
                    let s = state.quick_sfx_name.trim();
                    if s.is_empty() {
                        String::from("sfx")
                    } else {
                        s.to_string()
                    }
                };
                if draw_tonal_button(ui, Some(Icon::Save), tr("Save WAV"), Vec2::new(98.0, 30.0))
                    .clicked()
                {
                    if state.quick_sfx_rendered.is_none() {
                        render_quick_sfx(state);
                    }
                    if let Some(r) = &state.quick_sfx_rendered {
                        let out = sfx_dir.join(format!("{stem}.wav"));
                        if let Some(par) = out.parent() {
                            let _ = fs::create_dir_all(par);
                        }
                        state.quick_sfx_status = match r.buffer.save_wav(&out) {
                            Ok(()) => format!("Saved {}", out.display()),
                            Err(e) => format!("[ERR] {e}"),
                        };
                    }
                }
                if draw_tonal_button(ui, None, tr("Export WAV As..."), Vec2::new(124.0, 30.0))
                    .clicked()
                    && let Some(chosen) =
                        save_file_dialog(&sfx_dir, &format!("{stem}.wav"), "WAV Audio", &["wav"])
                    && let Some(r) = &state.quick_sfx_rendered
                {
                    state.quick_sfx_status = match r.buffer.save_wav(&chosen) {
                        Ok(()) => format!("Saved {}", chosen.display()),
                        Err(e) => format!("[ERR] {e}"),
                    };
                }
            });

            ui.add_space(10.0);
            if let Some(r) = &state.quick_sfx_rendered {
                paint_waveform(ui, &r.buffer, 84.0);
            }
            if !state.quick_sfx_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&state.quick_sfx_status).small().color(p.muted));
            }
        });

    action
}

fn render_quick_sfx(state: &mut StudioState) {
    let spec = SfxSpec::from_preset_styled(
        state.quick_sfx_preset,
        state.quick_sfx_style,
        state.quick_sfx_seed,
    );
    match render_spec(&spec) {
        Ok(r) => {
            state.quick_sfx_status = format!(
                "{:.3}s | peak {:.2} | rms {:.2}",
                r.buffer.duration(),
                r.peak,
                r.rms
            );
            state.quick_sfx_rendered = Some(r);
        }
        Err(err) => {
            state.quick_sfx_status = format!("[ERR] {err}");
        }
    }
}

pub fn paint_waveform(ui: &mut egui::Ui, buffer: &AudioBuffer, height: f32) {
    let p = theme::palette();
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(10),
        Color32::from_rgb(18, 21, 27),
        Stroke::new(1.0, with_alpha(p.border, 100)),
        StrokeKind::Inside,
    );
    let mid_y = rect.center().y;
    painter.line_segment(
        [egui::pos2(rect.left() + 6.0, mid_y), egui::pos2(rect.right() - 6.0, mid_y)],
        Stroke::new(1.0, with_alpha(p.muted, 70)),
    );
    let total_frames = buffer.left.len().min(buffer.right.len());
    if total_frames == 0 {
        return;
    }
    let cols = ((rect.width() - 12.0).max(1.0) / 2.0) as usize;
    let half_h = (rect.height() - 12.0) * 0.5;
    for col in 0..cols {
        let i0 = col * total_frames / cols;
        let i1 = ((col + 1) * total_frames / cols).max(i0 + 1).min(total_frames);
        let mut lo = 0.0_f32;
        let mut hi = 0.0_f32;
        for f in i0..i1 {
            let mono = (buffer.left[f] + buffer.right[f]) * 0.5;
            lo = lo.min(mono);
            hi = hi.max(mono);
        }
        let x = rect.left() + 6.0 + col as f32 * 2.0;
        let y_top = mid_y - hi.clamp(-1.0, 1.0) * half_h;
        let y_bot = mid_y - lo.clamp(-1.0, 1.0) * half_h;
        painter.line_segment(
            [egui::pos2(x, y_top), egui::pos2(x, y_bot.max(y_top + 1.0))],
            Stroke::new(1.5, p.accent),
        );
    }
}
