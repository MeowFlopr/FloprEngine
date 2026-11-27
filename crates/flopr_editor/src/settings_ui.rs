use crate::config::{EditorSettings, open_in_file_manager, pick_folder_dialog};
use egui::{Color32, RichText, Vec2};
use flopr_core::{ProjectConfig, StartupLogoMode, ViewMode};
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

pub fn draw_editor_settings_body(ui: &mut egui::Ui, settings: &mut EditorSettings) -> bool {
    let mut changed = false;

    ui.heading("Interface");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("UI Scale:");
        changed |= ui
            .add(
                egui::Slider::new(&mut settings.ui_scale, 0.85..=1.5)
                    .step_by(0.05)
                    .suffix("x"),
            )
            .changed();
        if ui.button("Reset").clicked() {
            settings.ui_scale = 1.0;
            changed = true;
        }
    });

    ui.add_space(8.0);
    ui.heading("Projects");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Default Folder:");
        changed |= ui
            .add(
                egui::TextEdit::singleline(&mut settings.projects_dir)
                    .desired_width((ui.available_width() - 90.0).max(120.0)),
            )
            .changed();
        if ui.button("Browse...").clicked() {
            if let Some(dir) = pick_folder_dialog(Some(&settings.projects_dir)) {
                settings.projects_dir = dir.display().to_string();
                changed = true;
            }
        }
    });

    ui.add_space(8.0);
    ui.heading("Editor Behavior");
    ui.add_space(4.0);
    changed |= ui
        .checkbox(
            &mut settings.startup_animation,
            "Show startup & loading animations",
        )
        .changed();
    changed |= ui
        .checkbox(&mut settings.auto_save_on_play, "Auto-save scene before Play")
        .changed();
    changed |= ui
        .checkbox(&mut settings.default_show_grid, "Show scene grid by default")
        .changed();
    changed |= ui
        .checkbox(
            &mut settings.default_show_colliders,
            "Show 2D colliders by default",
        )
        .changed();
    ui.horizontal(|ui| {
        changed |= ui
            .checkbox(&mut settings.default_snap, "Snap to grid by default")
            .changed();
        changed |= ui
            .add(
                egui::DragValue::new(&mut settings.default_snap_size)
                    .speed(1.0)
                    .range(1.0..=256.0)
                    .prefix("Step "),
            )
            .changed();
    });

    ui.add_space(10.0);
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("Open Config Folder").clicked() {
            let p = EditorSettings::settings_path();
            if let Some(parent) = p.parent() {
                open_in_file_manager(parent);
            }
        }
        if ui.button("Clear Recent Projects").clicked() {
            settings.recent_projects.clear();
            changed = true;
        }
    });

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
    egui::Window::new("Editor Settings")
        .open(&mut is_open)
        .resizable(true)
        .default_width(480.0)
        .show(ctx, |ui| {
            draw_editor_settings_body(ui, settings);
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
    egui::Window::new("Project Settings")
        .open(&mut is_open)
        .resizable(true)
        .default_width(540.0)
        .default_height(520.0)
        .show(ctx, |ui| {
            if runtime.world.project_config.is_none() {
                ui.weak("No project loaded.");
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut config = runtime
                    .world
                    .project_config
                    .clone()
                    .unwrap_or_else(ProjectConfig::default);

                ui.heading("General");
                ui.horizontal(|ui| {
                    ui.label("Project Name:");
                    ui.text_edit_singleline(&mut config.name);
                });
                ui.horizontal(|ui| {
                    ui.label("Start Scene:");
                    egui::ComboBox::from_id_salt("start_scene_combo")
                        .selected_text(&config.start_scene)
                        .show_ui(ui, |ui| {
                            for s in scenes {
                                ui.selectable_value(&mut config.start_scene, s.clone(), s);
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Default View:");
                    ui.selectable_value(&mut config.default_view, ViewMode::Mode2D, "2D");
                    ui.selectable_value(&mut config.default_view, ViewMode::Mode3D, "3D");
                    ui.separator();
                    ui.label("Fixed DT:");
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
                ui.heading("Window & UI");
                ui.horizontal(|ui| {
                    ui.label("Window:");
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
                    ui.checkbox(&mut config.fullscreen, "Fullscreen");
                    ui.checkbox(&mut config.vsync, "VSync");
                });
                ui.horizontal(|ui| {
                    ui.label("UI Reference:");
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
                    if ui.button("Native").clicked() {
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
                    ui.label("Default Font:");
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
                    ui.label("Package ID:");
                    ui.text_edit_singleline(&mut config.android.package_id);
                });
                ui.horizontal(|ui| {
                    ui.label("Version:");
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
                    ui.label("Icon Path:");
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
                ui.heading("Startup & Loading");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut config.startup.enabled, "Enable Startup Screen");
                    ui.checkbox(&mut config.startup.skippable, "Skippable");
                    ui.checkbox(
                        &mut config.startup.scene_transition_overlay,
                        "Scene Load Overlay",
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Logo:");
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
                if config.startup.logo_mode == StartupLogoMode::CustomImage {
                    ui.horizontal(|ui| {
                        ui.label("Logo Path:");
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
                    ui.checkbox(&mut config.startup.show_title, "Show Title");
                    ui.checkbox(&mut config.startup.show_progress_bar, "Progress Bar");
                    ui.label("Bg:");
                    edit_srgb_rgba(ui, &mut config.startup.background_color);
                    ui.label("Accent:");
                    edit_srgb_rgba(ui, &mut config.startup.accent_color);
                });
                ui.horizontal(|ui| {
                    ui.label("Subtitle:");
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
                    ui.label("Min Hold (s):");
                    ui.add(
                        egui::DragValue::new(&mut config.startup.min_duration)
                            .speed(0.05)
                            .range(0.0..=10.0),
                    )
                    .on_hover_text("0.0 = no artificial delay");
                    ui.label("Fade Out (s):");
                    ui.add(
                        egui::DragValue::new(&mut config.startup.fade_out_secs)
                            .speed(0.02)
                            .range(0.0..=2.0),
                    );
                });

                ui.add_space(8.0);
                ui.heading("Physics");
                ui.horizontal(|ui| {
                    ui.label("Gravity:");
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
                ui.heading("Input Map");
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
                            .hint_text("keys (e.g. e, space)")
                            .desired_width(180.0),
                    );
                    if ui.button("Add Action").clicked() {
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
                            egui::Button::new(RichText::new("Save project.ron").strong())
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
    egui::Window::new("Export Game")
        .open(&mut is_open)
        .resizable(true)
        .default_width(500.0)
        .show(ctx, |ui| {
            let Some(root) = runtime.world.project_root.clone() else {
                ui.weak("No project loaded.");
                return;
            };
            if state.output_dir.trim().is_empty() {
                state.output_dir = root.join("export").display().to_string();
            }

            ui.label("Builds a standalone Desktop executable, Web (WASM) bundle, or Android APK Gradle project.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Output:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.output_dir)
                        .desired_width((ui.available_width() - 90.0).max(160.0)),
                );
                if ui.button("Browse...").clicked() {
                    if let Some(dir) = pick_folder_dialog(Some(&state.output_dir)) {
                        state.output_dir = dir.display().to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Target:");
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
                            format!(
                                "[OK] Exported WASM web bundle ({files_copied} packed files, {bytes} bytes game.fpk + index.html + wasm_loader.js) at {exported_dir}"
                            )
                        } else if packed {
                            let bytes = res.result["pack_bytes"].as_u64().unwrap_or(0);
                            format!(
                                "[OK] Packed {files_copied} files into game.fpk ({bytes} bytes) at {exported_dir} (flopr_player bundled: {bundled})"
                            )
                        } else {
                            format!(
                                "[OK] Exported {files_copied} files to {exported_dir} (flopr_player bundled: {bundled})"
                            )
                        });
                    } else {
                        state.last_result = None;
                        state.last_error = res.error;
                    }
                }

                if let Some(ref out_path) = state.last_exported_path {
                    if ui.button("Open Folder").clicked() {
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
