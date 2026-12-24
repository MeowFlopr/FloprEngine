use crate::config::{
    AccentPreset, EditorSettings, ExperienceMode, UiThemeStyle, open_in_file_manager,
    pick_folder_dialog,
};
use crate::icon::Icon;
use crate::locale::{Language, tr};
use crate::theme::{
    self, accent_preview_color, draw_pill_switch, draw_tonal_button, heading, lerp_color,
    paint_glass_sheen, spring_scalar, with_alpha,
};
use egui::{Color32, CornerRadius, Rect, RichText, Stroke, StrokeKind, Vec2};
use flopr_core::{ProjectConfig, StartupAnimationStyle, StartupLogoMode, ViewMode};
use flopr_mcp::EngineRuntime;
use std::path::PathBuf;

fn edit_srgb_rgba(ui: &mut egui::Ui, c: &mut [f32; 4]) {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut srgba = Color32::from_rgba_unmultiplied(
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
    }
}

pub struct ProjectSettingsState {
    pub new_action_name: String,
    pub new_action_keys: String,
    pub status: String,
}

impl Default for ProjectSettingsState {
    fn default() -> Self {
        Self {
            new_action_name: String::new(),
            new_action_keys: String::new(),
            status: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportTarget {
    #[default]
    Native,
    Wasm,
    Android,
}

pub struct ExportModalState {
    pub output_dir: String,
    pub pack_assets: bool,
    pub target: ExportTarget,
    pub build_apk: bool,
    pub last_result: Option<String>,
    pub last_exported_path: Option<PathBuf>,
    pub last_error: Option<String>,
}

impl Default for ExportModalState {
    fn default() -> Self {
        Self {
            output_dir: String::new(),
            pack_assets: false,
            target: ExportTarget::Native,
            build_apk: true,
            last_result: None,
            last_exported_path: None,
            last_error: None,
        }
    }
}

fn settings_section_card(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    let p = theme::palette();
    egui::Frame::new()
        .fill(p.content_surface)
        .stroke(Stroke::new(
            1.0,
            if p.is_pro_studio() {
                p.border
            } else {
                with_alpha(p.border, 125)
            },
        ))
        .corner_radius(if p.is_pro_studio() { 8 } else { 16 })
        .inner_margin(15)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(heading(title, 15.5));
            ui.add_space(8.0);
            add_contents(ui);
        });
}

fn draw_theme_style_card(
    ui: &mut egui::Ui,
    style: UiThemeStyle,
    selected: bool,
    accent: Color32,
    size: Vec2,
) -> bool {
    let p = theme::palette();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("theme_card_h"),
        if response.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel_t = spring_scalar(
        ui.ctx(),
        response.id.with("theme_card_s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        24.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(p.header, p.selected, sel_t);
        let stroke = lerp_color(
            if p.is_glass() { p.glass_rim } else { p.border },
            accent,
            sel_t.max(hover_t * 0.5),
        );
        ui.painter().rect(
            rect,
            CornerRadius::same(14),
            fill,
            Stroke::new(if selected { 1.6 } else { 1.0 }, stroke),
            StrokeKind::Inside,
        );

        let preview = Rect::from_min_size(
            rect.min + Vec2::new(10.0, 10.0),
            Vec2::new(rect.width() - 20.0, 48.0),
        );
        match style {
            UiThemeStyle::Material3Expressive => {
                ui.painter()
                    .rect_filled(preview, CornerRadius::same(10), Color32::from_rgb(13, 15, 20));
                let rail = Rect::from_min_size(preview.min + Vec2::new(4.0, 4.0), Vec2::new(24.0, 40.0));
                ui.painter()
                    .rect_filled(rail, CornerRadius::same(8), Color32::from_rgb(24, 28, 36));
                let pill = Rect::from_min_size(rail.min + Vec2::new(3.5, 6.0), Vec2::new(17.0, 8.0));
                ui.painter().rect_filled(pill, CornerRadius::same(4), accent);
                let g_x = rail.right() + 5.0;
                let g_w = (preview.width() - 37.0).max(20.0);
                for idx in 0..2 {
                    let r = Rect::from_min_size(
                        egui::pos2(g_x, preview.top() + 5.0 + idx as f32 * 13.0),
                        Vec2::new(g_w, 11.0),
                    );
                    let cr = if idx == 0 {
                        CornerRadius { nw: 7, ne: 7, sw: 2, se: 2 }
                    } else {
                        CornerRadius { nw: 2, ne: 2, sw: 7, se: 7 }
                    };
                    ui.painter().rect_filled(r, cr, Color32::from_rgb(31, 36, 46));
                }
                let cta = Rect::from_min_size(
                    preview.max - Vec2::new(32.0, 14.0),
                    Vec2::new(26.0, 9.0),
                );
                ui.painter().rect_filled(cta, CornerRadius::same(4), accent);
            }
            UiThemeStyle::LiquidGlass => {
                crate::glass::paint_preview(ui.painter(), preview, accent);
            }
            UiThemeStyle::ProStudio => {
                ui.painter()
                    .rect_filled(preview, CornerRadius::same(5), Color32::from_rgb(9, 10, 12));
                let side = Rect::from_min_size(preview.min + Vec2::new(3.0, 3.0), Vec2::new(24.0, 42.0));
                ui.painter().rect(
                    side,
                    CornerRadius::same(3),
                    Color32::from_rgb(16, 18, 21),
                    Stroke::new(1.0, Color32::from_rgb(42, 46, 56)),
                    StrokeKind::Inside,
                );
                let main = Rect::from_min_size(
                    egui::pos2(side.right() + 3.0, preview.top() + 3.0),
                    Vec2::new((preview.width() - 33.0).max(20.0), 42.0),
                );
                ui.painter().rect(
                    main,
                    CornerRadius::same(3),
                    Color32::from_rgb(22, 24, 29),
                    Stroke::new(1.0, Color32::from_rgb(42, 46, 56)),
                    StrokeKind::Inside,
                );
                let hdr = Rect::from_min_size(main.min, Vec2::new(main.width(), 10.0));
                ui.painter()
                    .rect_filled(hdr, CornerRadius::same(2), Color32::from_rgb(29, 32, 39));
                let accent_bar = Rect::from_min_size(
                    main.min + Vec2::new(4.0, 15.0),
                    Vec2::new(22.0, 3.0),
                );
                ui.painter().rect_filled(accent_bar, CornerRadius::same(1), lerp_color(accent, Color32::from_rgb(104, 156, 224), 0.35));
                for row in 0..2 {
                    let line = Rect::from_min_size(
                        main.min + Vec2::new(4.0, 23.0 + row as f32 * 7.0),
                        Vec2::new((main.width() - 10.0).max(10.0), 2.5),
                    );
                    ui.painter().rect_filled(line, CornerRadius::same(1), Color32::from_rgb(56, 62, 74));
                }
            }
        }
        paint_glass_sheen(ui.painter(), rect, 14);

        ui.painter().text(
            egui::pos2(rect.left() + 12.0, preview.bottom() + 15.0),
            egui::Align2::LEFT_CENTER,
            tr(style.label()),
            egui::FontId::new(14.0, egui::FontFamily::Name("editor heading".into())),
            p.text,
        );
        let desc = ui.painter().layout(
            tr(style.subtitle()).to_owned(),
            egui::FontId::proportional(11.5),
            p.muted,
            (rect.width() - 24.0).max(60.0),
        );
        ui.painter()
            .galley(egui::pos2(rect.left() + 12.0, preview.bottom() + 26.0), desc, p.muted);

        if sel_t > 0.05 {
            let dot_c = egui::pos2(rect.right() - 16.0, preview.bottom() + 15.0);
            ui.painter().circle_filled(dot_c, 6.0 * sel_t, accent);
            ui.painter().circle_filled(dot_c, 2.2 * sel_t, p.on_primary);
        }
    }

    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn draw_editor_settings_body(ui: &mut egui::Ui, settings: &mut EditorSettings) -> bool {
    let mut changed = false;
    let p = theme::palette();

    settings_section_card(ui, tr("Language"), |ui| {
        let lang_items = Language::ALL.map(|l| (l, l.label()));
        let resp = ui.horizontal(|ui| {
            changed |= theme::draw_segmented_group(
                ui,
                "editor_language_pick",
                &mut settings.language,
                &lang_items,
            );
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("flopr_lang_picker_rect"),
                resp.response.rect,
            );
        });
    });
    ui.add_space(10.0);

    settings_section_card(ui, tr("Workspace"), |ui| {
        ui.label(RichText::new(tr("Experience Mode")).small().color(p.muted));
        ui.add_space(4.0);
        let mode_items = ExperienceMode::ALL.map(|m| (m, m.label()));
        changed |= theme::draw_segmented_group(
            ui,
            "editor_experience_mode_pick",
            &mut settings.experience_mode,
            &mode_items,
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(settings.experience_mode.subtitle()))
                .small()
                .color(p.muted),
        );
    });
    ui.add_space(10.0);

    settings_section_card(ui, tr("Appearance & Theme"), |ui| {
        ui.label(RichText::new(tr("Design Style")).small().color(p.muted));
        ui.add_space(4.0);
        let gap = 8.0;
        let card_w = ((ui.available_width() - gap * 2.0) / 3.0).max(122.0);
        let accent_col = Color32::from_rgb(
            settings.resolved_accent()[0],
            settings.resolved_accent()[1],
            settings.resolved_accent()[2],
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
            for style in UiThemeStyle::ALL {
                if draw_theme_style_card(
                    ui,
                    style,
                    settings.ui_theme == style,
                    accent_col,
                    Vec2::new(card_w, 124.0),
                ) {
                    settings.ui_theme = style;
                    changed = true;
                }
            }
        });

        ui.add_space(12.0);
        ui.label(RichText::new(tr("Accent Color")).small().color(p.muted));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            for preset in AccentPreset::PRESETS {
                let is_sel = settings.accent_preset == preset;
                let swatch_col = accent_preview_color(preset, settings.custom_accent);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                let hov = spring_scalar(
                    ui.ctx(),
                    resp.id.with("sw_h"),
                    if resp.hovered() { 1.0 } else { 0.0 },
                    420.0,
                    26.0,
                )
                .clamp(0.0, 1.0);
                let r = 10.5 + hov * 1.5 + if is_sel { 1.0 } else { 0.0 };
                ui.painter().circle_filled(rect.center(), r, swatch_col);
                if is_sel {
                    ui.painter()
                        .circle_stroke(rect.center(), r + 2.5, Stroke::new(1.8, Color32::WHITE));
                }
                if resp
                    .on_hover_text(preset.label())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    settings.accent_preset = preset;
                    changed = true;
                }
            }

            ui.separator();
            let mut srgb = Color32::from_rgb(
                settings.custom_accent[0],
                settings.custom_accent[1],
                settings.custom_accent[2],
            );
            ui.label(RichText::new(tr("Custom:")).small().color(p.muted));
            if ui.color_edit_button_srgba(&mut srgb).changed() {
                settings.custom_accent = [srgb.r(), srgb.g(), srgb.b()];
                settings.accent_preset = AccentPreset::Custom;
                changed = true;
            }
            if settings.accent_preset != AccentPreset::Custom {
                if ui.small_button(tr("Use Custom")).clicked() {
                    settings.accent_preset = AccentPreset::Custom;
                    changed = true;
                }
            }
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(tr("UI Scale:"));
            changed |= ui
                .add(
                    egui::Slider::new(&mut settings.ui_scale, 0.85..=1.5)
                        .step_by(0.05)
                        .suffix("x"),
                )
                .changed();
            for preset_scale in [0.9_f32, 1.0, 1.15] {
                let active = (settings.ui_scale - preset_scale).abs() < 0.01;
                if ui
                    .selectable_label(active, format!("{preset_scale:.2}x"))
                    .clicked()
                {
                    settings.ui_scale = preset_scale;
                    changed = true;
                }
            }
        });

        ui.add_space(8.0);
        changed |= draw_pill_switch(
            ui,
            &mut settings.playful_motion,
            "Spring animations & playful micro-effects",
        )
        .changed();
    });

    ui.add_space(10.0);
    settings_section_card(ui, tr("Projects"), |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Default Folder:"));
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut settings.projects_dir)
                        .desired_width((ui.available_width() - 104.0).max(120.0)),
                )
                .changed();
            if draw_tonal_button(ui, Some(Icon::Folder), "Browse", Vec2::new(90.0, 28.0)).clicked()
                && let Some(dir) = pick_folder_dialog(Some(&settings.projects_dir))
            {
                settings.projects_dir = dir.display().to_string();
                changed = true;
            }
        });
    });

    ui.add_space(10.0);
    settings_section_card(ui, tr("Editor Behavior"), |ui| {
        let row_changed = std::cell::Cell::new(false);
        let mut s_anim = settings.startup_animation;
        let mut s_mcp = settings.mcp_notifications;
        let mut s_autosave = settings.auto_save_on_play;
        let mut s_grid = settings.default_show_grid;
        let mut s_col = settings.default_show_colliders;
        let mut s_snap = settings.default_snap;
        let mut s_snap_sz = settings.default_snap_size;
        {
            let mut rows: Vec<Box<dyn FnOnce(&mut egui::Ui) + '_>> = vec![
                Box::new(|ui| {
                    if draw_pill_switch(ui, &mut s_anim, "Show startup & loading animations").changed() {
                        row_changed.set(true);
                    }
                }),
                Box::new(|ui| {
                    if draw_pill_switch(ui, &mut s_mcp, "Show AI agent project notifications").changed() {
                        row_changed.set(true);
                    }
                }),
                Box::new(|ui| {
                    if draw_pill_switch(ui, &mut s_autosave, "Auto-save scene before Play").changed() {
                        row_changed.set(true);
                    }
                }),
                Box::new(|ui| {
                    if draw_pill_switch(ui, &mut s_grid, "Show scene grid by default").changed() {
                        row_changed.set(true);
                    }
                }),
                Box::new(|ui| {
                    if draw_pill_switch(ui, &mut s_col, "Show 2D colliders by default").changed() {
                        row_changed.set(true);
                    }
                }),
                Box::new(|ui| {
                    ui.horizontal(|ui| {
                        if draw_pill_switch(ui, &mut s_snap, "Snap to grid by default").changed() {
                            row_changed.set(true);
                        }
                        ui.add_space(8.0);
                        if ui
                            .add(
                                egui::DragValue::new(&mut s_snap_sz)
                                    .speed(1.0)
                                    .range(1.0..=256.0)
                                    .prefix(tr("Step ")),
                            )
                            .changed()
                        {
                            row_changed.set(true);
                        }
                    });
                }),
            ];
            theme::containment_group(ui, "editor_behavior_group", &mut rows);
        }
        changed |= row_changed.get();
        settings.startup_animation = s_anim;
        settings.mcp_notifications = s_mcp;
        settings.auto_save_on_play = s_autosave;
        settings.default_show_grid = s_grid;
        settings.default_show_colliders = s_col;
        settings.default_snap = s_snap;
        settings.default_snap_size = s_snap_sz;
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if draw_tonal_button(ui, Some(Icon::Folder), "Open Config Folder", Vec2::new(150.0, 32.0))
            .clicked()
        {
            let path = EditorSettings::settings_path();
            if let Some(parent) = path.parent() {
                open_in_file_manager(parent);
            }
        }
        if draw_tonal_button(ui, Some(Icon::Trash), "Clear Recent Projects", Vec2::new(160.0, 32.0))
            .clicked()
        {
            settings.recent_projects.clear();
            changed = true;
        }
    });

    #[cfg(windows)]
    {
        ui.add_space(10.0);
        settings_section_card(ui, tr("Flopr Updates"), |ui| {
            changed |= crate::updates::draw_settings(ui, &mut settings.check_updates);
        });
    }

    if changed {
        settings.save();
    }
    changed
}

pub fn draw_editor_settings_window(
    ctx: &egui::Context,
    open: &mut bool,
    settings: &mut EditorSettings,
) {
    let mut is_open = *open;
    egui::Window::new(tr("Editor Settings"))
        .id(egui::Id::unique("flopr_editor_settings"))
        .open(&mut is_open)
        .resizable(true)
        .default_width(480.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                draw_editor_settings_body(ui, settings);
            });
        });
    *open = is_open;
}

pub fn draw_project_settings_window(
    ctx: &egui::Context,
    open: &mut bool,
    runtime: &mut EngineRuntime,
    scenes: &[String],
    state: &mut ProjectSettingsState,
) {
    let mut is_open = *open;
    egui::Window::new(tr("Project Settings"))
        .id(egui::Id::unique("flopr_project_settings"))
        .open(&mut is_open)
        .resizable(true)
        .default_width(540.0)
        .default_height(520.0)
        .show(ctx, |ui| {
            if runtime.world.project_config.is_none() {
                ui.weak(tr("No project loaded."));
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut config = runtime
                    .world
                    .project_config
                    .clone()
                    .unwrap_or_else(ProjectConfig::default);

                ui.heading(tr("General"));
                ui.horizontal(|ui| {
                    ui.label(tr("Project Name:"));
                    ui.text_edit_singleline(&mut config.name);
                });
                ui.horizontal(|ui| {
                    ui.label("App Icon:");
                    let mut icon_str = config.icon_path.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut icon_str)
                                .hint_text("optional assets/textures/icon.png"),
                        )
                        .changed()
                    {
                        config.icon_path = (!icon_str.trim().is_empty()).then_some(icon_str);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Start Scene:"));
                    egui::ComboBox::from_id_salt("start_scene_combo")
                        .selected_text(&config.start_scene)
                        .show_ui(ui, |ui| {
                            for s in scenes {
                                ui.selectable_value(&mut config.start_scene, s.clone(), s);
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Default View:"));
                    ui.selectable_value(&mut config.default_view, ViewMode::Mode2D, "2D");
                    ui.selectable_value(&mut config.default_view, ViewMode::Mode3D, "3D");
                    ui.separator();
                    ui.label(tr("Fixed DT:"));
                    ui.add(
                        egui::DragValue::new(&mut config.fixed_dt)
                            .speed(0.0005)
                            .range(0.001..=0.1),
                    );
                    if ui.button("60 Hz").clicked() {
                        config.fixed_dt = 1.0 / 60.0;
                    }
                    if ui.button("120 Hz").clicked() {
                        config.fixed_dt = 1.0 / 120.0;
                    }
                });

                ui.add_space(8.0);
                ui.heading(tr("Window & UI"));
                ui.horizontal(|ui| {
                    ui.label(tr("Window:"));
                    ui.add(
                        egui::DragValue::new(&mut config.window_size[0])
                            .range(320..=7680)
                            .prefix("W:"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut config.window_size[1])
                            .range(240..=4320)
                            .prefix("H:"),
                    );
                    ui.checkbox(&mut config.fullscreen, tr("Fullscreen"));
                    ui.checkbox(&mut config.vsync, "VSync");
                });
                ui.horizontal(|ui| {
                    ui.label(tr("UI Reference:"));
                    ui.add(
                        egui::DragValue::new(&mut config.ui_reference_size[0])
                            .range(0.0..=7680.0)
                            .prefix("W:"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut config.ui_reference_size[1])
                            .range(0.0..=4320.0)
                            .prefix("H:"),
                    );
                    if ui.button(tr("Native")).clicked() {
                        config.ui_reference_size = [0.0, 0.0];
                    }
                    if ui.button("720p").clicked() {
                        config.ui_reference_size = [1280.0, 720.0];
                    }
                    if ui.button("1080p").clicked() {
                        config.ui_reference_size = [1920.0, 1080.0];
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Default Font:"));
                    let mut font_str = config.default_font.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut font_str)
                                .hint_text("bitmap (or 'system' / assets/fonts/...)"),
                        )
                        .changed()
                    {
                        config.default_font =
                            (!font_str.trim().is_empty()).then_some(font_str);
                    }
                    if ui.button("System").clicked() {
                        config.default_font = Some(String::from("system"));
                    }
                    if ui.button("Bitmap").clicked() {
                        config.default_font = None;
                    }
                });

                ui.add_space(8.0);
                ui.heading("Android");
                ui.horizontal(|ui| {
                    ui.label(tr("Package ID:"));
                    ui.text_edit_singleline(&mut config.android.package_id);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Version:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut config.android.version_name)
                            .desired_width(80.0),
                    );
                    ui.label("Code:");
                    ui.add(egui::DragValue::new(&mut config.android.version_code).range(1..=99999));
                    ui.label("SDK:");
                    ui.add(
                        egui::DragValue::new(&mut config.android.min_sdk)
                            .range(21..=36)
                            .prefix("min:"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut config.android.target_sdk)
                            .range(26..=36)
                            .prefix("tgt:"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Orientation:");
                    for opt in ["landscape", "portrait", "sensor"] {
                        let selected = config.android.orientation.eq_ignore_ascii_case(opt);
                        if ui.selectable_label(selected, opt).clicked() {
                            config.android.orientation = String::from(opt);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Icon Path:"));
                    let mut icon_str = config.android.icon_path.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut icon_str)
                                .hint_text("optional assets/icon.png"),
                        )
                        .changed()
                    {
                        config.android.icon_path = (!icon_str.trim().is_empty()).then_some(icon_str);
                    }
                });

                ui.add_space(8.0);
                ui.heading(tr("Startup & Loading"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut config.startup.enabled, tr("Enable Startup Screen"));
                    ui.checkbox(&mut config.startup.skippable, tr("Skippable"));
                    ui.checkbox(
                        &mut config.startup.scene_transition_overlay,
                        "Scene Load Overlay",
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Logo:"));
                    ui.selectable_value(
                        &mut config.startup.logo_mode,
                        StartupLogoMode::EngineLogo,
                        "Flopr Logo",
                    );
                    ui.selectable_value(
                        &mut config.startup.logo_mode,
                        StartupLogoMode::CustomImage,
                        "Custom Image",
                    );
                    ui.selectable_value(
                        &mut config.startup.logo_mode,
                        StartupLogoMode::None,
                        "None",
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Animation:"));
                    ui.selectable_value(
                        &mut config.startup.animation_style,
                        StartupAnimationStyle::MorphingEmblem,
                        tr("Morphing Emblem"),
                    );
                    ui.selectable_value(
                        &mut config.startup.animation_style,
                        StartupAnimationStyle::MinimalSweep,
                        tr("Minimal Sweep"),
                    );
                    ui.selectable_value(
                        &mut config.startup.animation_style,
                        StartupAnimationStyle::CinematicFade,
                        tr("Cinematic Fade"),
                    );
                    ui.selectable_value(
                        &mut config.startup.animation_style,
                        StartupAnimationStyle::None,
                        tr("None"),
                    );
                });
                if config.startup.logo_mode == StartupLogoMode::CustomImage {
                    ui.horizontal(|ui| {
                        ui.label(tr("Logo Path:"));
                        let mut logo_str =
                            config.startup.custom_logo_path.clone().unwrap_or_default();
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut logo_str)
                                    .hint_text("assets/textures/splash_logo.png"),
                            )
                            .changed()
                        {
                            config.startup.custom_logo_path =
                                (!logo_str.trim().is_empty()).then_some(logo_str);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut config.startup.show_title, tr("Show Title"));
                    ui.checkbox(&mut config.startup.show_progress_bar, "Progress Bar");
                    ui.label("Bg:");
                    edit_srgb_rgba(ui, &mut config.startup.background_color);
                    ui.label(tr("Accent:"));
                    edit_srgb_rgba(ui, &mut config.startup.accent_color);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Subtitle:"));
                    let mut sub_str = config.startup.subtitle.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut sub_str)
                                .hint_text("optional (defaults to real stage)"),
                        )
                        .changed()
                    {
                        config.startup.subtitle = (!sub_str.trim().is_empty()).then_some(sub_str);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Min Hold (s):"));
                    ui.add(
                        egui::DragValue::new(&mut config.startup.min_duration)
                            .speed(0.05)
                            .range(0.0..=10.0),
                    )
                    .on_hover_text("0.0 = no artificial delay");
                    ui.label(tr("Fade Out (s):"));
                    ui.add(
                        egui::DragValue::new(&mut config.startup.fade_out_secs)
                            .speed(0.02)
                            .range(0.0..=2.0),
                    );
                });

                ui.add_space(8.0);
                ui.heading(tr("Physics"));
                ui.horizontal(|ui| {
                    ui.label(tr("Gravity:"));
                    ui.add(
                        egui::DragValue::new(&mut config.gravity[0])
                            .speed(5.0)
                            .prefix("x:"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut config.gravity[1])
                            .speed(5.0)
                            .prefix("y:"),
                    );
                    if ui.button("Platformer").clicked() {
                        config.gravity = [0.0, -920.0];
                    }
                    if ui.button("Top-Down").clicked() {
                        config.gravity = [0.0, 0.0];
                    }
                });

                ui.add_space(8.0);
                ui.heading(tr("Input Map"));
                let mut remove_action: Option<String> = None;
                let action_names: Vec<String> = config.input_map.keys().cloned().collect();
                for action in action_names {
                    if let Some(keys) = config.input_map.get_mut(&action) {
                        let mut joined = keys.join(", ");
                        ui.horizontal(|ui| {
                            ui.add_sized([110.0, 20.0], egui::Label::new(&action));
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut joined)
                                        .desired_width((ui.available_width() - 64.0).max(120.0)),
                                )
                                .changed()
                            {
                                *keys = joined
                                    .split(',')
                                    .map(|s| s.trim().to_ascii_lowercase())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                            }
                            if ui.button("X").clicked() {
                                remove_action = Some(action.clone());
                            }
                        });
                    }
                }
                if let Some(rem) = remove_action {
                    config.input_map.remove(&rem);
                }

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_action_name)
                            .hint_text("action_name")
                            .desired_width(110.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_action_keys)
                            .hint_text(tr("keys (e.g. e, space)"))
                            .desired_width(180.0),
                    );
                    if ui.button(tr("Add Action")).clicked() {
                        let act = state.new_action_name.trim().to_string();
                        if !act.is_empty() {
                            let keys: Vec<String> = state
                                .new_action_keys
                                .split(',')
                                .map(|s| s.trim().to_ascii_lowercase())
                                .filter(|s| !s.is_empty())
                                .collect();
                            config.input_map.insert(act, keys);
                            state.new_action_name.clear();
                            state.new_action_keys.clear();
                        }
                    }
                });

                runtime.world.gravity = config.gravity;
                runtime.world.input_map = config.input_map.clone();
                runtime.world.project_config = Some(config);

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(tr("Save project.ron")).strong())
                                .fill(Color32::from_rgb(102, 68, 221))
                                .min_size(Vec2::new(140.0, 28.0)),
                        )
                        .clicked()
                    {
                        match runtime.world.save_project_config() {
                            Ok(()) => state.status = String::from("[OK] Saved project.ron"),
                            Err(e) => state.status = format!("[ERROR] {e}"),
                        }
                    }
                    if !state.status.is_empty() {
                        ui.label(&state.status);
                    }
                });
            });
        });
    *open = is_open;
}

pub fn draw_export_window(
    ctx: &egui::Context,
    open: &mut bool,
    runtime: &mut EngineRuntime,
    state: &mut ExportModalState,
) {
    let mut is_open = *open;
    egui::Window::new(tr("Export Game"))
        .open(&mut is_open)
        .resizable(true)
        .default_width(500.0)
        .show(ctx, |ui| {
            let Some(root) = runtime.world.project_root.clone() else {
                ui.weak(tr("No project loaded."));
                return;
            };
            if state.output_dir.trim().is_empty() {
                state.output_dir = root.join("export").display().to_string();
            }

            ui.label(tr("Builds a standalone Desktop executable, Web (WASM) bundle, or Android APK Gradle project."));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(tr("Output:"));
                ui.add(
                    egui::TextEdit::singleline(&mut state.output_dir)
                        .desired_width((ui.available_width() - 90.0).max(160.0)),
                );
                if ui.button(tr("Browse...")).clicked() {
                    if let Some(dir) = pick_folder_dialog(Some(&state.output_dir)) {
                        state.output_dir = dir.display().to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Target:"));
                ui.selectable_value(&mut state.target, ExportTarget::Native, "Native Desktop");
                ui.selectable_value(&mut state.target, ExportTarget::Wasm, "Web (WASM Bundle)");
                ui.selectable_value(&mut state.target, ExportTarget::Android, "Android (APK)");
            });
            match state.target {
                ExportTarget::Native => {
                    ui.checkbox(
                        &mut state.pack_assets,
                        "Pack project into single game.fpk bundle",
                    );
                }
                ExportTarget::Android => {
                    ui.checkbox(
                        &mut state.build_apk,
                        "Compile native lib & Debug APK automatically (if NDK + Gradle available)",
                    );
                }
                ExportTarget::Wasm => {}
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let btn_label = match state.target {
                    ExportTarget::Native => "Export Standalone Build",
                    ExportTarget::Wasm => "Export Web (WASM) Bundle",
                    ExportTarget::Android => "Export Android Project",
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(btn_label).strong())
                            .fill(Color32::from_rgb(102, 68, 221))
                            .min_size(Vec2::new(190.0, 30.0)),
                    )
                    .clicked()
                {
                    let target = match state.target {
                        ExportTarget::Native => "native",
                        ExportTarget::Wasm => "wasm",
                        ExportTarget::Android => "android",
                    };
                    let res = runtime.execute_tool(
                        "export_game",
                        &serde_json::json!({
                            "output_dir": state.output_dir,
                            "pack_assets": state.pack_assets,
                            "target": target,
                            "build_apk": state.build_apk
                        }),
                        None,
                    );
                    if res.ok {
                        let exported_dir = res.result["exported_dir"]
                            .as_str()
                            .unwrap_or(&state.output_dir)
                            .to_string();
                        let files_copied = res.result["files_copied"].as_u64().unwrap_or(0);
                        let bundled = res.result["player_bundled"].as_bool().unwrap_or(false);
                        let packed = res.result["packed"].as_bool().unwrap_or(false);
                        let out_target = res.result["target"].as_str().unwrap_or("native");
                        state.last_exported_path = Some(PathBuf::from(&exported_dir));
                        if out_target == "native" && !bundled {
                            let reason = res.result["player_message"].as_str()
                                .unwrap_or("Game data only. Player unavailable.");
                            state.last_result = None;
                            state.last_error = Some(format!("{reason} Data saved to {exported_dir}"));
                            return;
                        }
                        state.last_error = None;
                        state.last_result = Some(if out_target == "android" {
                            let bytes = res.result["pack_bytes"].as_u64().unwrap_or(0);
                            let apk_built = res.result["apk_built"].as_bool().unwrap_or(false);
                            let status = res.result["build_status"]
                                .as_str()
                                .unwrap_or("Exported Android project");
                            if apk_built {
                                let apk_path = res.result["apk_file"]
                                    .as_str()
                                    .unwrap_or("app-debug.apk");
                                format!(
                                    "[OK] Built Android APK at {apk_path} ({files_copied} packed files, {bytes} bytes game.fpk)"
                                )
                            } else {
                                format!(
                                    "[OK] Exported Android project at {exported_dir} ({files_copied} packed files, {bytes} bytes game.fpk) - {status}"
                                )
                            }
                        } else if out_target == "wasm" {
                            let bytes = res.result["pack_bytes"].as_u64().unwrap_or(0);
                            if bundled {
                                format!(
                                    "[OK] Exported playable WASM web bundle ({files_copied} packed files, {bytes} bytes game.fpk + index.html + flopr_player.js + wasm) at {exported_dir}"
                                )
                            } else {
                                let note = res.result["player_message"]
                                    .as_str()
                                    .unwrap_or("WASM player runtime unavailable");
                                format!(
                                    "[OK] Exported WASM data bundle ({files_copied} packed files, {bytes} bytes game.fpk) at {exported_dir} - {note}"
                                )
                            }
                        } else if packed {
                            let bytes = res.result["pack_bytes"].as_u64().unwrap_or(0);
                            let exe = res.result["exe_name"].as_str().unwrap_or("flopr_player");
                            format!(
                                "[OK] Packed {files_copied} files into game.fpk ({bytes} bytes) at {exported_dir} ({exe} bundled: {bundled})"
                            )
                        } else {
                            let exe = res.result["exe_name"].as_str().unwrap_or("flopr_player");
                            format!(
                                "[OK] Exported {files_copied} files to {exported_dir} ({exe} bundled: {bundled})"
                            )
                        });
                    } else {
                        state.last_exported_path = None;
                        state.last_result = None;
                        state.last_error = res.error;
                    }
                }

                if let Some(ref out_path) = state.last_exported_path {
                    if ui.button(tr("Open Folder")).clicked() {
                        open_in_file_manager(out_path);
                    }
                }
            });

            if let Some(ref msg) = state.last_result {
                ui.add_space(6.0);
                ui.colored_label(Color32::from_rgb(113, 214, 164), msg);
            }
            if let Some(ref err) = state.last_error {
                ui.add_space(6.0);
                ui.colored_label(Color32::from_rgb(251, 143, 157), err);
            }
        });
    *open = is_open;
}
