use crate::config::{DiscoveredProject, EditorSettings, open_in_file_manager, pick_folder_dialog};
use crate::icon::{Icon, describe_icon_button, icon_button};
use crate::settings_ui::draw_editor_settings_body;
use crate::templates::ProjectTemplate;
use crate::{ACCENT, BORDER, HEADER, MUTED, PRIMARY, SELECTED, SHELL, editor_panel, heading};
use egui::{Color32, RichText, Vec2};
use flopr_core::ViewMode;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HubTab {
    Projects,
    Create,
    Settings,
}

pub struct HubState {
    pub tab: HubTab,
    pub search: String,
    pub open_path_input: String,
    pub new_name: String,
    pub new_parent_dir: String,
    pub new_template: ProjectTemplate,
    pub status_error: Option<String>,
    pub discovered: Vec<DiscoveredProject>,
    dialog: Option<ProjectDialog>,
    previews: ProjectPreviews,
}

#[derive(Default)]
struct ProjectPreviews {
    textures: HashMap<PathBuf, Option<egui::TextureHandle>>,
    pending: VecDeque<PathBuf>,
}

impl ProjectPreviews {
    fn texture(&mut self, path: &Path) -> Option<egui::TextureId> {
        if let Some(texture) = self.textures.get(path) {
            return texture.as_ref().map(egui::TextureHandle::id);
        }
        self.pending.push_back(path.to_path_buf());
        self.textures.insert(path.to_path_buf(), None);
        None
    }
}

enum ProjectDialog {
    Rename {
        project: DiscoveredProject,
        name: String,
        focus_name: bool,
    },
    Recycle(DiscoveredProject),
}

enum ProjectCardAction {
    Open,
    Rename,
    Recycle,
    RemoveRecent,
}

pub enum HubAction {
    None,
    OpenProject(PathBuf),
    RenameProject {
        path: PathBuf,
        name: String,
    },
    RecycleProject(PathBuf),
    CreateProject {
        dir: PathBuf,
        name: String,
        template: ProjectTemplate,
    },
}

impl HubState {
    pub fn new(settings: &EditorSettings) -> Self {
        Self {
            tab: HubTab::Projects,
            search: String::new(),
            open_path_input: String::new(),
            new_name: String::from("MyFloprGame"),
            new_parent_dir: settings.projects_dir.clone(),
            new_template: ProjectTemplate::Platformer2D,
            status_error: None,
            discovered: settings.discover_projects(),
            dialog: None,
            previews: ProjectPreviews::default(),
        }
    }

    pub fn refresh(&mut self, settings: &EditorSettings) {
        self.discovered = settings.discover_projects();
        self.previews
            .textures
            .retain(|path, _| self.discovered.iter().any(|entry| &entry.path == path));
        self.previews
            .pending
            .retain(|path| self.previews.textures.contains_key(path));
        if self.new_parent_dir.trim().is_empty() {
            self.new_parent_dir = settings.projects_dir.clone();
        }
    }
    pub fn close_project_dialog(&mut self) {
        self.dialog = None;
        self.status_error = None;
    }

    pub fn next_preview(&mut self) -> Option<PathBuf> {
        if self.tab == HubTab::Projects && self.dialog.is_none() {
            self.previews.pending.pop_front()
        } else {
            None
        }
    }

    pub fn finish_preview(&mut self, ctx: &egui::Context, path: PathBuf, image: egui::ColorImage) {
        let texture = ctx.load_texture(
            format!("Project preview {}", path.display()),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.previews.textures.insert(path, Some(texture));
    }
}

pub fn draw_hub(
    ui: &mut egui::Ui,
    state: &mut HubState,
    settings: &mut EditorSettings,
    ipc_addr: &str,
) -> HubAction {
    let mut action = HubAction::None;

    ui.painter().rect_filled(ui.max_rect(), 0, SHELL);

    egui::Panel::left("hub_sidebar")
        .exact_size(202.0)
        .show_separator_line(false)
        .frame(editor_panel().inner_margin(13))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (mark, _) = ui.allocate_exact_size(Vec2::new(20.0, 22.0), egui::Sense::hover());
                let origin = mark.left_top().to_vec2();
                for (x, y, width) in [(5.0, 4.0, 14.0), (1.0, 12.0, 11.0)] {
                    let pos = |x, y| egui::pos2(x, y) + origin;
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![
                            pos(x + 3.0, y),
                            pos(x + width, y),
                            pos(x + width - 3.0, y + 6.0),
                            pos(x, y + 6.0),
                        ],
                        ACCENT,
                        egui::Stroke::NONE,
                    ));
                }
                ui.vertical(|ui| {
                    ui.label(heading("FloprEngine", 19.0));
                });
            });

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(10.0);

            for (tab, icon, label) in [
                (HubTab::Projects, Icon::Folder, "Projects"),
                (HubTab::Settings, Icon::Inspector, "Editor Settings"),
            ] {
                let active =
                    state.tab == tab || (state.tab == HubTab::Create && tab == HubTab::Projects);
                let glyph = icon.tinted(if active { ACCENT } else { MUTED });
                let button = egui::Button::selectable(active, (glyph, label, egui::Atom::grow()))
                    .min_size(Vec2::new(ui.available_width(), 32.0));
                if ui.add(button).clicked() {
                    state.tab = tab;
                    state.status_error = None;
                }
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.label(
                    RichText::new(concat!("FloprEngine ", env!("CARGO_PKG_VERSION")))
                        .small()
                        .color(MUTED),
                )
                .on_hover_text(format!("MCP IPC: {ipc_addr}"));
            });
        });

    egui::CentralPanel::default()
        .frame(editor_panel().inner_margin(16))
        .show(ui, |ui| {
            if state.dialog.is_none()
                && let Some(ref err) = state.status_error
            {
                egui::Frame::new()
                    .fill(Color32::from_rgb(56, 24, 32))
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(200, 80, 100)))
                    .corner_radius(4)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.colored_label(Color32::from_rgb(251, 143, 157), err);
                    });
                ui.add_space(8.0);
            }

            match state.tab {
                HubTab::Projects => {
                    action = draw_projects(ui, state, settings);
                }

                HubTab::Create => {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(heading("New Project", 22.0));
                        ui.add_space(12.0);

                        ui.horizontal(|ui| {
                            ui.add_sized([120.0, 24.0], egui::Label::new("Project Name:"));
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_name)
                                    .desired_width(300.0),
                            );
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_sized([120.0, 24.0], egui::Label::new("Location:"));
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_parent_dir)
                                    .desired_width((ui.available_width() - 220.0).max(200.0)),
                            );
                            if ui.button("Browse...").clicked() {
                                if let Some(dir) = pick_folder_dialog(Some(&state.new_parent_dir)) {
                                    state.new_parent_dir = dir.display().to_string();
                                }
                            }
                        });

                        let folder_slug: String = state
                            .new_name
                            .trim()
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                                    c.to_ascii_lowercase()
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        let folder_name = if folder_slug.is_empty() {
                            String::from("my_game")
                        } else {
                            folder_slug
                        };
                        let target_dir =
                            PathBuf::from(state.new_parent_dir.trim()).join(&folder_name);

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("Target path: {}", target_dir.display()))
                                .small()
                                .color(MUTED),
                        );

                        ui.add_space(14.0);
                        ui.label(RichText::new("Template").size(16.0).strong());
                        ui.add_space(6.0);

                        for tmpl in ProjectTemplate::ALL {
                            let is_sel = state.new_template == tmpl;
                            let resp = egui::Frame::new()
                                .fill(if is_sel { SELECTED } else { HEADER })
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    if is_sel { ACCENT } else { BORDER },
                                ))
                                .corner_radius(6)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut state.new_template, tmpl, "");
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(tmpl.label()).strong());
                                            ui.label(
                                                RichText::new(tmpl.description())
                                                    .small()
                                                    .color(MUTED),
                                            );
                                        });
                                    });
                                })
                                .response;
                            if resp.interact(egui::Sense::click()).clicked() {
                                state.new_template = tmpl;
                            }
                            ui.add_space(6.0);
                        }

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new((
                                        Icon::Plus.atom(),
                                        heading("Create & Open", 14.0),
                                    ))
                                    .fill(PRIMARY)
                                    .min_size(Vec2::new(150.0, 34.0)),
                                )
                                .clicked()
                            {
                                action = HubAction::CreateProject {
                                    dir: target_dir,
                                    name: state.new_name.clone(),
                                    template: state.new_template,
                                };
                            }
                            if ui
                                .add(egui::Button::new("Cancel").min_size(Vec2::new(90.0, 34.0)))
                                .clicked()
                            {
                                state.tab = HubTab::Projects;
                            }
                        });
                    });
                }

                HubTab::Settings => {
                    ui.label(heading("Editor Settings", 22.0));
                    ui.add_space(10.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        draw_editor_settings_body(ui, settings);
                    });
                }
            }
        });

    if state.dialog.is_some() {
        draw_project_dialog(ui.ctx(), state)
    } else {
        action
    }
}

fn draw_projects(
    ui: &mut egui::Ui,
    state: &mut HubState,
    settings: &mut EditorSettings,
) -> HubAction {
    let mut action = HubAction::None;
    egui::Sides::new().height(32.0).show(
        ui,
        |ui| {
            ui.label(heading("Projects", 22.0));
        },
        |ui| {
            if ui
                .add(
                    egui::Button::new((Icon::Plus.atom(), heading("New Project", 14.0)))
                        .fill(PRIMARY)
                        .min_size(Vec2::new(125.0, 32.0)),
                )
                .clicked()
            {
                state.tab = HubTab::Create;
                state.status_error = None;
            }
            if ui
                .add(
                    egui::Button::new((Icon::Folder.atom(), "Open Folder…"))
                        .min_size(Vec2::new(114.0, 32.0)),
                )
                .clicked()
                && let Some(dir) = pick_folder_dialog(Some(&settings.projects_dir))
            {
                action = HubAction::OpenProject(dir);
            }
        },
    );
    ui.add_space(5.0);
    let mut reload = false;
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            Icon::Search.show(ui, MUTED);
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .hint_text("Search projects…")
                    .desired_width(ui.available_width()),
            );
        },
        |ui| {
            if icon_button(ui, Icon::Rotate, "Refresh projects", true, false).clicked() {
                reload = true;
            }
            ui.menu_button("Open Path", |ui| {
                ui.set_min_width(265.0);
                ui.label("Project folder");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut state.open_path_input)
                        .hint_text("Paste project path…")
                        .desired_width(265.0),
                );
                let path = state.open_path_input.trim();
                let submit =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if (ui
                    .add_enabled(!path.is_empty(), egui::Button::new("Open"))
                    .clicked()
                    || submit)
                    && !path.is_empty()
                {
                    action = HubAction::OpenProject(PathBuf::from(path));
                    ui.close();
                }
            });
        },
    );

    if reload {
        state.previews = ProjectPreviews::default();
        state.refresh(settings);
    }
    ui.add_space(10.0);
    let query = state.search.trim().to_lowercase();
    let projects: Vec<_> = state
        .discovered
        .iter()
        .filter(|project| {
            query.is_empty()
                || project.name.to_lowercase().contains(&query)
                || project
                    .path
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&query)
        })
        .collect();
    if projects.is_empty() && !query.is_empty() {
        ui.weak("No matching projects");
        ui.add_space(6.0);
    }

    let gap = 12.0;
    let available_width = ui.available_width() - gap;
    let columns = ((available_width + gap) / 248.0).floor().clamp(1.0, 4.0) as usize;
    let card_width =
        ((available_width - gap * (columns - 1) as f32) / columns as f32).clamp(100.0, 370.0);
    let cover_height = (card_width - 2.0) * 9.0 / 16.0;
    let row_height = cover_height + 77.0;
    let mut card_action = None;
    let mut create_requested = false;
    ui.spacing_mut().item_spacing.y = gap;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(
            ui,
            row_height,
            (projects.len() + 1).div_ceil(columns),
            |ui, rows| {
                for row in rows {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for index in
                            row * columns..(row * columns + columns).min(projects.len() + 1)
                        {
                            if let Some(project) = projects.get(index) {
                                if let Some(command) = ui
                                    .push_id(&project.path, |ui| {
                                        draw_project_card(
                                            ui,
                                            project,
                                            &mut state.previews,
                                            card_width,
                                            cover_height,
                                        )
                                    })
                                    .inner
                                {
                                    card_action = Some(((*project).clone(), command));
                                }
                            } else {
                                ui.vertical(|ui| {
                                    create_requested |= draw_create_card(ui, card_width);
                                    ui.set_min_height(row_height);
                                });
                            }
                        }
                    });
                }
            },
        );

    if create_requested {
        state.tab = HubTab::Create;
        state.status_error = None;
    }
    if let Some((project, command)) = card_action {
        match command {
            ProjectCardAction::Open => action = HubAction::OpenProject(project.path),
            ProjectCardAction::Rename => {
                state.status_error = None;
                state.dialog = Some(ProjectDialog::Rename {
                    name: project.name.clone(),
                    project,
                    focus_name: true,
                });
            }
            ProjectCardAction::Recycle => {
                state.status_error = None;
                state.dialog = Some(ProjectDialog::Recycle(project));
            }
            ProjectCardAction::RemoveRecent => {
                settings.remove_recent(&project.path.to_string_lossy());
                state.refresh(settings);
            }
        }
    }
    action
}

fn draw_create_card(ui: &mut egui::Ui, width: f32) -> bool {
    let tile = ui.allocate_response(Vec2::new(width, 99.0), egui::Sense::click());
    if ui.is_rect_visible(tile.rect) {
        let active = tile.hovered() || tile.has_focus();
        let color = if active { ACCENT } else { MUTED };
        let painter = ui.painter();
        let rect = tile.rect.shrink(0.5);
        painter.rect_filled(rect, 7, SHELL);
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        painter.extend(egui::Shape::dashed_line(
            &corners,
            egui::Stroke::new(1.0, if active { ACCENT } else { BORDER }),
            4.0,
            4.0,
        ));
        let icon_rect =
            egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 12.0), Vec2::splat(22.0));
        Icon::Plus.paint(ui, icon_rect, color);
        painter.text(
            rect.center() + Vec2::new(0.0, 15.0),
            egui::Align2::CENTER_CENTER,
            "Create project",
            egui::FontId::proportional(14.0),
            color,
        );
    }
    tile.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Create project")
    });
    tile.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn draw_project_card(
    ui: &mut egui::Ui,
    project: &DiscoveredProject,
    previews: &mut ProjectPreviews,
    width: f32,
    cover_height: f32,
) -> Option<ProjectCardAction> {
    let mut command = None;
    ui.vertical(|ui| {
        egui::Frame::new()
            .fill(HEADER)
            .corner_radius(8)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .show(ui, |ui| {
                ui.set_width(width - 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let cover = ui
                    .allocate_response(Vec2::new(width - 2.0, cover_height), egui::Sense::click());
                if ui.is_rect_visible(cover.rect) {
                    let tint = if cover.hovered() || cover.has_focus() {
                        Color32::from_rgb(46, 37, 66)
                    } else {
                        Color32::from_rgb(36, 30, 52)
                    };
                    let round_top = egui::CornerRadius {
                        nw: 7,
                        ne: 7,
                        ..Default::default()
                    };
                    ui.painter().rect_filled(cover.rect, round_top, tint);
                    if let Some(texture) = previews.texture(&project.path) {
                        let image = egui::Image::new((texture, cover.rect.size()))
                            .fit_to_exact_size(cover.rect.size())
                            .corner_radius(round_top);
                        image.paint_at(ui, cover.rect);
                    } else {
                        let icon = if project.view_mode == ViewMode::Mode2D {
                            Icon::Game
                        } else {
                            Icon::Cube
                        };
                        icon.paint(
                            ui,
                            egui::Rect::from_center_size(cover.rect.center(), Vec2::splat(33.0)),
                            ACCENT,
                        );
                    }
                    if cover.hovered() || cover.has_focus() {
                        ui.painter().rect_stroke(
                            cover.rect,
                            round_top,
                            egui::Stroke::new(1.0, ACCENT),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                cover.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        ui.is_enabled(),
                        format!("Open {}", project.name),
                    )
                });
                if cover
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    command = Some(ProjectCardAction::Open);
                }

                egui::Frame::new().inner_margin(10).show(ui, |ui| {
                    ui.set_min_height(55.0);
                    let (opened, ()) = egui::Sides::new()
                        .height(26.0)
                        .shrink_left()
                        .truncate()
                        .show(
                            ui,
                            |ui| {
                                ui.add(
                                    egui::Button::new(heading(&project.name, 16.0))
                                        .frame(false)
                                        .truncate(),
                                )
                                .clicked()
                            },
                            |ui| {
                                let more = ui
                                    .menu_button(Icon::More.atom(), |ui| {
                                        if ui
                                            .add(egui::Button::new((
                                                Icon::Folder.atom(),
                                                "Show in Explorer",
                                            )))
                                            .clicked()
                                        {
                                            open_in_file_manager(&project.path);
                                            ui.close();
                                        }
                                        if ui.button("Rename…").clicked() {
                                            command = Some(ProjectCardAction::Rename);
                                            ui.close();
                                        }
                                        if project.is_recent
                                            && ui.button("Remove from Recent").clicked()
                                        {
                                            command = Some(ProjectCardAction::RemoveRecent);
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui
                                            .add_enabled(
                                                cfg!(windows),
                                                egui::Button::new((
                                                    Icon::Trash.atom(),
                                                    "Delete Project…",
                                                )),
                                            )
                                            .on_disabled_hover_text(
                                                "Requires the Windows Recycle Bin",
                                            )
                                            .clicked()
                                        {
                                            command = Some(ProjectCardAction::Recycle);
                                            ui.close();
                                        }
                                    })
                                    .response;
                                describe_icon_button(more, "Project actions", false);
                            },
                        );
                    if opened {
                        command = Some(ProjectCardAction::Open);
                    }
                    let mode = if project.view_mode == ViewMode::Mode2D {
                        "2D"
                    } else {
                        "3D"
                    };
                    ui.weak(format!("{mode} · Rust + Rhai"));
                    let path = project.path.to_string_lossy();
                    ui.add(
                        egui::Label::new(RichText::new(path.as_ref()).small().color(MUTED))
                            .truncate(),
                    )
                    .on_hover_text(path.as_ref());
                });
            });
    });
    command
}

fn draw_project_dialog(ctx: &egui::Context, state: &mut HubState) -> HubAction {
    let Some(dialog) = &mut state.dialog else {
        return HubAction::None;
    };
    let mut cancelled = false;
    let mut action = HubAction::None;
    let modal = egui::Modal::new(egui::Id::unique("project_management")).show(ctx, |ui| {
        ui.set_width(390.0);
        match dialog {
            ProjectDialog::Rename {
                project,
                name,
                focus_name,
            } => {
                ui.label(heading("Rename Project", 19.0));
                ui.weak("Project name");
                let response =
                    ui.add(egui::TextEdit::singleline(name).desired_width(ui.available_width()));
                if *focus_name {
                    response.request_focus();
                    *focus_name = false;
                }
                let enter =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    let valid = crate::project_files::valid_project_name(name);
                    let save = ui
                        .add_enabled(valid, egui::Button::new("Rename").fill(PRIMARY))
                        .clicked();
                    if valid && (save || enter) {
                        action = HubAction::RenameProject {
                            path: project.path.clone(),
                            name: name.trim().to_owned(),
                        };
                    }
                    cancelled = ui.button("Cancel").clicked();
                });
            }
            ProjectDialog::Recycle(project) => {
                ui.label(heading("Delete Project?", 19.0));
                ui.label(format!(
                    "Move {} and all its files to the Recycle Bin?",
                    project.name
                ));
                ui.label(RichText::new(project.path.to_string_lossy()).color(MUTED));
                ui.horizontal(|ui| {
                    cancelled = ui.button("Cancel").clicked();
                    if ui
                        .add(
                            egui::Button::new((Icon::Trash.atom(), "Move to Recycle Bin"))
                                .fill(Color32::from_rgb(136, 49, 68)),
                        )
                        .clicked()
                    {
                        action = HubAction::RecycleProject(project.path.clone());
                    }
                });
            }
        }
        if let Some(error) = &state.status_error {
            ui.colored_label(Color32::from_rgb(251, 143, 157), error);
        }
    });
    if cancelled || modal.should_close() {
        state.close_project_dialog();
    }
    action
}
