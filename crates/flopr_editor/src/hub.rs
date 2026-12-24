use crate::locale::tr;
use crate::config::{DiscoveredProject, EditorSettings, open_in_file_manager, pick_folder_dialog};
use crate::icon::{Icon, describe_icon_button, icon_button};
use crate::settings_ui::draw_editor_settings_body;
use crate::templates::ProjectTemplate;
use crate::theme::{
    self, draw_interactive_logo, draw_primary_button, draw_tonal_button,
    heading, lerp_color, paint_glass_sheen, spring_scalar, trigger_sparkle_burst, with_alpha,
};
use egui::{Color32, CornerRadius, Rect, RichText, Shadow, Stroke, StrokeKind, Vec2};
use flopr_core::ViewMode;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HubTab {
    Projects,
    Create,
    Studio,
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
    pub studio: crate::studio::StudioState,
    dialog: Option<ProjectDialog>,
    previews: ProjectPreviews,
    force_preview_refresh: bool,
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
    OpenSpriteEditor,
    OpenSfxEditor,
    PlayAudioPreview(flopr_sfx::AudioBuffer, f32),
    StopAudioPreview,
    RequestModel3DPreview(crate::studio::Model3DPreviewRequest),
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
            studio: crate::studio::StudioState::default(),
            dialog: None,
            previews: ProjectPreviews::default(),
            force_preview_refresh: false,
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

    pub fn drain_pending_previews(&mut self) -> (Vec<PathBuf>, bool) {
        if self.tab == HubTab::Projects && self.dialog.is_none() {
            let paths = self.previews.pending.drain(..).collect();
            let force = std::mem::take(&mut self.force_preview_refresh);
            (paths, force)
        } else {
            (Vec::new(), false)
        }
    }

    pub fn finish_preview(&mut self, ctx: &egui::Context, path: PathBuf, image: egui::ColorImage) {
        let texture = ctx.load_texture(
            format!("Project preview {}", path.display()),
            image,
            egui::TextureOptions::LINEAR,
        );
        theme::reset_motion(ctx, egui::Id::unique("hub_preview_fade").with(&path), 0.0);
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
    let p = theme::palette();

    let sidebar_frame = if p.is_glass() {
        egui::Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(20)
            .outer_margin(10)
            .inner_margin(14)
            .shadow(Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: Color32::from_black_alpha(110),
            })
    } else {
        egui::Frame::new()
            .fill(p.panel)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 100)))
            .corner_radius(18)
            .outer_margin(10)
            .inner_margin(14)
    };

    let sidebar = egui::Panel::left("hub_sidebar")
        .exact_size(234.0)
        .resizable(false)
        .show_separator_line(false);
    theme::show_dock_panel(sidebar, sidebar_frame, ui, |ui| {
            ui.horizontal(|ui| {
                draw_interactive_logo(ui, 30.0, "hub_logo");
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(heading("Flopr", 19.0));
                    ui.label(RichText::new(tr("2D / 3D Engine")).small().color(p.muted));
                });
            });

            ui.add_space(18.0);
            ui.separator();
            ui.add_space(12.0);

            for (tab, icon, label) in [
                (HubTab::Projects, Icon::Folder, "Projects"),
                (HubTab::Create, Icon::Plus, "New Project"),
                (HubTab::Studio, Icon::Particles, "Studio"),
                (HubTab::Settings, Icon::Inspector, "Editor Settings"),
            ] {
                if draw_hub_nav_item(ui, state.tab == tab, icon, tr(label)).clicked() {
                    state.tab = tab;
                    state.status_error = None;
                }
                ui.add_space(4.0);
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(if p.is_glass() {
                        with_alpha(p.header, 190)
                    } else {
                        p.header
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if p.is_glass() {
                            p.glass_rim
                        } else {
                            with_alpha(p.border, 110)
                        },
                    ))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                .small()
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new(tr(settings.ui_theme.label()))
                                .small()
                                .color(p.accent),
                        )
                        .on_hover_text(format!("MCP IPC: {ipc_addr}"));
                    });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(18))
        .show(ui, |ui| {
            if state.dialog.is_none()
                && let Some(ref err) = state.status_error
            {
                egui::Frame::new()
                    .fill(Color32::from_rgb(56, 24, 32))
                    .stroke(Stroke::new(1.0, p.danger))
                    .corner_radius(12)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.colored_label(Color32::from_rgb(251, 165, 178), err);
                    });
                ui.add_space(10.0);
            }

            let tab_id = egui::Id::unique("hub_active_tab_track");
            let prev_tab = ui
                .ctx()
                .data(|d| d.get_temp::<u8>(tab_id))
                .unwrap_or(0);
            let cur_tab_code = match state.tab {
                HubTab::Projects => 0,
                HubTab::Create => 1,
                HubTab::Studio => 2,
                HubTab::Settings => 3,
            };
            let enter_id = egui::Id::unique("hub_tab_enter");
            if prev_tab != cur_tab_code {
                ui.ctx().data_mut(|d| {
                    d.insert_temp(tab_id, cur_tab_code);
                });
                theme::reset_motion(ui.ctx(), enter_id, 0.0);
            }
            let enter_raw = spring_scalar(
                ui.ctx(),
                enter_id,
                1.0,
                320.0,
                22.0,
            );
            if (1.0 - enter_raw).abs() > 0.01 {
                ui.add_space(((1.0 - enter_raw) * 12.0).max(0.0));
            }

            match state.tab {
                HubTab::Projects => {
                    action = draw_projects(ui, state, settings);
                }
                HubTab::Create => {
                    action = draw_create_project(ui, state);
                }
                HubTab::Studio => {
                    action = crate::studio::draw_studio(ui, &mut state.studio, settings);
                }
                HubTab::Settings => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let max_w = ui.available_width().min(780.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(max_w);
                                ui.label(heading(tr("Editor Settings"), 24.0));
                                ui.label(
                                    RichText::new(tr("Customize theme style, accent palette, motion, and editor defaults."))
                                        .color(p.muted),
                                );
                                ui.add_space(12.0);
                                draw_editor_settings_body(ui, settings);
                            });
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

fn draw_hub_nav_item(
    ui: &mut egui::Ui,
    active: bool,
    icon: Icon,
    label: &str,
) -> egui::Response {
    let p = theme::palette();
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, 38.0), egui::Sense::click());
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("nav_h"),
        if response.hovered() || response.has_focus() {
            1.0
        } else {
            0.0
        },
        400.0,
        26.0,
    )
    .clamp(0.0, 1.0);
    let active_t = spring_scalar(
        ui.ctx(),
        response.id.with("nav_a"),
        if active { 1.0 } else { 0.0 },
        340.0,
        24.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let hover_bg = lerp_color(Color32::TRANSPARENT, p.header, hover_t * 0.8);
        let active_bg = if p.is_glass() {
            with_alpha(lerp_color(p.header, p.selected, 0.85), 225)
        } else {
            p.selected
        };
        let bg = lerp_color(hover_bg, active_bg, active_t);
        if bg.a() > 2 {
            let stroke = if p.is_glass() {
                lerp_color(Color32::TRANSPARENT, p.glass_rim, active_t.max(hover_t * 0.5))
            } else {
                lerp_color(
                    Color32::TRANSPARENT,
                    with_alpha(p.accent, 110),
                    active_t * 0.8,
                )
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(19),
                bg,
                Stroke::new(1.0, stroke),
                StrokeKind::Inside,
            );
            if p.is_glass() && active_t > 0.2 {
                paint_glass_sheen(ui.painter(), rect, 19);
            }
        }

        if active_t > 0.05 {
            let dot_r = 3.0 * active_t;
            ui.painter().circle_filled(
                egui::pos2(rect.right() - 14.0, rect.center().y),
                dot_r,
                p.accent,
            );
        }

        let ic_col = lerp_color(p.muted, p.accent, active_t.max(hover_t * 0.5));
        let txt_col = lerp_color(p.muted, p.text, active_t.max(hover_t * 0.8));
        let ic_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(16.0),
        );
        icon.paint(ui, ic_rect, ic_col);
        ui.painter().text(
            egui::pos2(rect.left() + 38.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::new(14.0, egui::FontFamily::Name("editor heading".into())),
            txt_col,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_create_project(ui: &mut egui::Ui, state: &mut HubState) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let max_w = ui.available_width().min(780.0);
            ui.vertical(|ui| {
                ui.set_max_width(max_w);

                ui.horizontal(|ui| {
                    if draw_tonal_button(ui, Some(Icon::ChevronRight), "Projects", Vec2::new(96.0, 32.0))
                        .clicked()
                    {
                        state.tab = HubTab::Projects;
                        state.status_error = None;
                    }
                    ui.add_space(6.0);
                    ui.label(heading(tr("New Project"), 24.0));
                });
                ui.add_space(14.0);

                let card_frame = egui::Frame::new()
                    .fill(p.panel)
                    .stroke(Stroke::new(
                        1.0,
                        if p.is_glass() {
                            p.glass_rim
                        } else {
                            with_alpha(p.border, 120)
                        },
                    ))
                    .corner_radius(16)
                    .inner_margin(16);

                card_frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(heading(tr("Project Details"), 15.0));
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.add_sized([116.0, 28.0], egui::Label::new(tr("Project Name")));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_name)
                                .desired_width((ui.available_width() - 8.0).max(200.0)),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_sized([116.0, 28.0], egui::Label::new(tr("Location")));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_parent_dir)
                                .desired_width((ui.available_width() - 118.0).max(180.0)),
                        );
                        if draw_tonal_button(ui, Some(Icon::Folder), "Browse", Vec2::new(96.0, 28.0))
                            .clicked()
                        {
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
                    let target_dir = PathBuf::from(state.new_parent_dir.trim()).join(&folder_name);

                    ui.add_space(10.0);
                    egui::Frame::new()
                        .fill(if p.is_glass() {
                            with_alpha(p.shell, 185)
                        } else {
                            p.shell
                        })
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                Icon::Folder.show(ui, p.accent);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(target_dir.display().to_string())
                                            .small()
                                            .color(p.muted),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                });

                ui.add_space(16.0);
                ui.label(heading(tr("Choose Template"), 16.0));
                ui.add_space(8.0);

                let gap = 12.0;
                let cols = if ui.available_width() >= 520.0 { 2 } else { 1 };
                let tile_w = if cols == 2 {
                    ((ui.available_width() - gap) * 0.5).max(220.0)
                } else {
                    ui.available_width().max(220.0)
                };
                let tile_h = 112.0;

                for row in ProjectTemplate::ALL.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &tmpl in row {
                            if draw_template_card(
                                ui,
                                tmpl,
                                state.new_template == tmpl,
                                Vec2::new(tile_w, tile_h),
                            )
                            .clicked()
                            {
                                state.new_template = tmpl;
                            }
                        }
                    });
                    ui.add_space(gap);
                }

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
                let target_dir = PathBuf::from(state.new_parent_dir.trim()).join(&folder_name);

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let create_resp = draw_primary_button(
                        ui,
                        Some(Icon::Plus),
                        "Create & Open",
                        Vec2::new(164.0, 36.0),
                        p.primary,
                    );
                    if create_resp.clicked() {
                        trigger_sparkle_burst(ui.ctx(), create_resp.rect.center(), 12);
                        action = HubAction::CreateProject {
                            dir: target_dir,
                            name: state.new_name.clone(),
                            template: state.new_template,
                        };
                    }
                    if draw_tonal_button(ui, None, "Cancel", Vec2::new(96.0, 36.0)).clicked() {
                        state.tab = HubTab::Projects;
                    }
                });
            });
        });

    action
}

fn draw_template_card(
    ui: &mut egui::Ui,
    tmpl: ProjectTemplate,
    selected: bool,
    size: Vec2,
) -> egui::Response {
    let p = theme::palette();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("tmpl_h"),
        if response.hovered() || response.has_focus() {
            1.0
        } else {
            0.0
        },
        400.0,
        26.0,
    )
    .clamp(0.0, 1.0);
    let sel_t = spring_scalar(
        ui.ctx(),
        response.id.with("tmpl_s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        24.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let base = if p.is_glass() { p.panel } else { p.header };
        let fill = lerp_color(
            lerp_color(base, p.elevated, hover_t * 0.7),
            p.selected,
            sel_t,
        );
        let stroke = lerp_color(
            if p.is_glass() {
                p.glass_rim
            } else {
                with_alpha(p.border, 120)
            },
            p.accent,
            sel_t.max(hover_t * 0.45),
        );
        let r = if p.is_glass() { 18 } else { 16 };
        ui.painter().rect(
            rect,
            CornerRadius::same(r),
            fill,
            Stroke::new(if selected { 1.5 } else { 1.0 }, stroke),
            StrokeKind::Inside,
        );
        if p.is_glass() || sel_t > 0.2 {
            paint_glass_sheen(ui.painter(), rect, r);
        }

        let icon = match tmpl {
            ProjectTemplate::Platformer2D => Icon::Game,
            ProjectTemplate::TopDown2D => Icon::Particles,
            ProjectTemplate::Blank2D => Icon::Scene,
            ProjectTemplate::Sandbox3D => Icon::Cube,
            ProjectTemplate::MotionDesign2D => Icon::Sprite,
            ProjectTemplate::Clip3D => Icon::Camera,
        };
        let badge_rect = Rect::from_min_size(rect.min + Vec2::new(14.0, 14.0), Vec2::splat(36.0));
        let badge_bg = lerp_color(p.elevated, p.primary, sel_t * 0.85);
        ui.painter().rect_filled(badge_rect, CornerRadius::same(11), badge_bg);
        icon.paint(
            ui,
            Rect::from_center_size(badge_rect.center(), Vec2::splat(19.0)),
            lerp_color(p.accent, p.on_primary, sel_t * 0.85),
        );

        let mode_str = if tmpl.view_mode() == ViewMode::Mode3D {
            "3D"
        } else {
            "2D"
        };
        let mode_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 48.0, rect.top() + 14.0),
            Vec2::new(34.0, 20.0),
        );
        ui.painter().rect_filled(
            mode_rect,
            CornerRadius::same(10),
            lerp_color(p.shell, with_alpha(p.primary, 210), sel_t),
        );
        ui.painter().text(
            mode_rect.center(),
            egui::Align2::CENTER_CENTER,
            mode_str,
            egui::FontId::new(11.0, egui::FontFamily::Name("editor heading".into())),
            lerp_color(p.muted, p.on_primary, sel_t),
        );

        let title_pos = egui::pos2(badge_rect.right() + 12.0, badge_rect.center().y - 1.0);
        ui.painter().text(
            title_pos,
            egui::Align2::LEFT_CENTER,
            tr(tmpl.label()),
            egui::FontId::new(15.5, egui::FontFamily::Name("editor heading".into())),
            p.text,
        );

        let desc_w = (rect.width() - 28.0).max(80.0);
        let desc_galley = ui.painter().layout(
            tr(tmpl.description()).to_owned(),
            egui::FontId::proportional(12.5),
            p.muted,
            desc_w,
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 14.0, badge_rect.bottom() + 10.0),
            desc_galley,
            p.muted,
        );

        if sel_t > 0.05 {
            let check_center = egui::pos2(rect.right() - 20.0, rect.bottom() - 18.0);
            ui.painter()
                .circle_filled(check_center, 7.5 * sel_t, p.accent);
            ui.painter()
                .circle_filled(check_center, 3.0 * sel_t, p.on_primary);
        }
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_projects(
    ui: &mut egui::Ui,
    state: &mut HubState,
    settings: &mut EditorSettings,
) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;

    egui::Sides::new().height(36.0).show(
        ui,
        |ui| {
            ui.label(heading(tr("Projects"), 24.0));
            let count = state.discovered.len();
            egui::Frame::new()
                .fill(p.header)
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new(format!("{count}")).small().color(p.accent));
                });
        },
        |ui| {
            if draw_primary_button(
                ui,
                Some(Icon::Plus),
                "New Project",
                Vec2::new(134.0, 34.0),
                p.primary,
            )
            .clicked()
            {
                state.tab = HubTab::Create;
                state.status_error = None;
            }
            if draw_tonal_button(ui, Some(Icon::Folder), "Open Folder...", Vec2::new(126.0, 34.0))
                .clicked()
                && let Some(dir) = pick_folder_dialog(Some(&settings.projects_dir))
            {
                action = HubAction::OpenProject(dir);
            }
        },
    );

    ui.add_space(10.0);
    let mut reload = false;
    let mut clear_search = false;
    let search_non_empty = !state.search.is_empty();
    egui::Frame::new()
        .fill(if p.is_glass() { p.panel } else { p.header })
        .stroke(Stroke::new(
            1.0,
            if p.is_glass() {
                p.glass_rim
            } else {
                with_alpha(p.border, 110)
            },
        ))
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            egui::Sides::new().shrink_left().show(
                ui,
                |ui| {
                    Icon::Search.show(ui, p.muted);
                    ui.add(
                        egui::TextEdit::singleline(&mut state.search)
                            .frame(egui::Frame::NONE)
                            .hint_text(tr("Search projects by name or path..."))
                            .desired_width(ui.available_width()),
                    );
                },
                |ui| {
                    if search_non_empty
                        && icon_button(ui, Icon::Close, "Clear search", true, false).clicked()
                    {
                        clear_search = true;
                    }
                    if icon_button(ui, Icon::Rotate, "Refresh projects", true, false).clicked() {
                        reload = true;
                    }
                    ui.menu_button(tr("Open Path"), |ui| {
                        ui.set_min_width(275.0);
                        ui.label(tr("Project folder"));
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut state.open_path_input)
                                .hint_text(tr("Paste project path..."))
                                .desired_width(275.0),
                        );
                        let path = state.open_path_input.trim();
                        let submit = response.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if (ui
                            .add_enabled(!path.is_empty(), egui::Button::new(tr("Open")))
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
        });

    if clear_search {
        state.search.clear();
    }
    if reload {
        state.previews = ProjectPreviews::default();
        state.force_preview_refresh = true;
        state.refresh(settings);
    }
    ui.add_space(14.0);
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
        ui.weak(tr("No matching projects"));
        ui.add_space(6.0);
    }

    let gap = 14.0;
    let available_width = ui.available_width() - gap;
    let columns = ((available_width + gap) / 256.0).floor().clamp(1.0, 4.0) as usize;
    let card_width =
        ((available_width - gap * (columns - 1) as f32) / columns as f32).clamp(160.0, 380.0);
    let cover_height = (card_width - 2.0) * 9.0 / 16.0;
    let row_height = cover_height + 80.0;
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
                                create_requested |= draw_create_card(
                                    ui,
                                    Vec2::new(card_width, row_height),
                                );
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

fn draw_create_card(ui: &mut egui::Ui, size: Vec2) -> bool {
    let p = theme::palette();
    let tile = ui.allocate_response(size, egui::Sense::click());
    let hover_t = spring_scalar(
        ui.ctx(),
        tile.id.with("create_card_h"),
        if tile.hovered() || tile.has_focus() {
            1.0
        } else {
            0.0
        },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    if ui.is_rect_visible(tile.rect) {
        let color = lerp_color(p.muted, p.accent, hover_t);
        let painter = ui.painter();
        let rect = tile.rect.shrink(1.0);
        let fill = lerp_color(
            with_alpha(p.panel, 145),
            with_alpha(p.selected, 185),
            hover_t,
        );
        let rad = 16.0_f32;
        painter.rect(
            rect,
            CornerRadius::same(16),
            fill,
            Stroke::new(
                1.2,
                lerp_color(with_alpha(p.border, 150), p.accent, hover_t),
            ),
            StrokeKind::Inside,
        );
        let _ = rad;
        let circle_center = rect.center() - Vec2::new(0.0, 14.0);
        let circle_r = 22.0 + hover_t * 3.0;
        painter.circle_filled(
            circle_center,
            circle_r,
            lerp_color(p.header, p.primary, hover_t),
        );
        let icon_rect = egui::Rect::from_center_size(circle_center, Vec2::splat(20.0));
        Icon::Plus.paint(ui, icon_rect, lerp_color(p.accent, p.on_primary, hover_t));
        painter.text(
            rect.center() + Vec2::new(0.0, 22.0),
            egui::Align2::CENTER_CENTER,
            tr("Create New Project"),
            egui::FontId::new(14.5, egui::FontFamily::Name("editor heading".into())),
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
    let p = theme::palette();
    let mut command = None;
    let card_r = if p.is_glass() { 18 } else { 16 };
    let card_frame = egui::Frame::new()
        .fill(if p.is_glass() { p.panel } else { p.header })
        .corner_radius(card_r)
        .stroke(Stroke::new(
            1.0,
            if p.is_glass() {
                p.glass_rim
            } else {
                with_alpha(p.border, 110)
            },
        ));

    ui.vertical(|ui| {
        card_frame.show(ui, |ui| {
            ui.set_width(width - 2.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let cover =
                ui.allocate_response(Vec2::new(width - 2.0, cover_height), egui::Sense::click());
            let hover_t = spring_scalar(
                ui.ctx(),
                cover.id.with("card_hover"),
                if cover.hovered() || cover.has_focus() {
                    1.0
                } else {
                    0.0
                },
                380.0,
                25.0,
            )
            .clamp(0.0, 1.0);

            if ui.is_rect_visible(cover.rect) {
                let tint = lerp_color(p.header, p.elevated, hover_t);
                let round_top = CornerRadius {
                    nw: card_r.saturating_sub(1),
                    ne: card_r.saturating_sub(1),
                    ..Default::default()
                };
                ui.painter().rect_filled(cover.rect, round_top, tint);
                if let Some(texture) = previews.texture(&project.path) {
                    let fade_id = egui::Id::unique("hub_preview_fade").with(&project.path);
                    let alpha_t = spring_scalar(ui.ctx(), fade_id, 1.0, 260.0, 24.0).clamp(0.0, 1.0);
                    let image = egui::Image::new((texture, cover.rect.size()))
                        .fit_to_exact_size(cover.rect.size())
                        .corner_radius(round_top)
                        .tint(Color32::from_white_alpha((alpha_t * 255.0).round() as u8));
                    image.paint_at(ui, cover.rect);
                } else {
                    let icon = if project.view_mode == ViewMode::Mode2D {
                        Icon::Game
                    } else {
                        Icon::Cube
                    };
                    icon.paint(
                        ui,
                        egui::Rect::from_center_size(cover.rect.center(), Vec2::splat(34.0)),
                        lerp_color(p.muted, p.accent, 0.45 + 0.55 * hover_t),
                    );
                }

                let mode_str = if project.view_mode == ViewMode::Mode2D {
                    "2D"
                } else {
                    "3D"
                };
                let pill_rect = Rect::from_min_size(
                    cover.rect.min + Vec2::new(10.0, 10.0),
                    Vec2::new(34.0, 20.0),
                );
                ui.painter().rect(
                    pill_rect,
                    CornerRadius::same(10),
                    with_alpha(p.shell, 205),
                    Stroke::new(1.0, p.glass_rim),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    pill_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    mode_str,
                    egui::FontId::new(11.0, egui::FontFamily::Name("editor heading".into())),
                    p.accent,
                );

                paint_glass_sheen(ui.painter(), cover.rect, card_r);
                if hover_t > 0.02 {
                    ui.painter().rect_stroke(
                        cover.rect,
                        round_top,
                        Stroke::new(1.2, lerp_color(p.border, p.accent, hover_t)),
                        StrokeKind::Inside,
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

            egui::Frame::new().inner_margin(12).show(ui, |ui| {
                ui.set_min_height(52.0);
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
                                    if ui.button(tr("Rename...")).clicked() {
                                        command = Some(ProjectCardAction::Rename);
                                        ui.close();
                                    }
                                    if project.is_recent && ui.button(tr("Remove from Recent")).clicked()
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
                                                "Delete Project...",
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
                let path = project.path.to_string_lossy();
                ui.add(
                    egui::Label::new(RichText::new(path.as_ref()).small().color(p.muted))
                        .truncate(),
                )
                .on_hover_text(path.as_ref());
            });
        });
    });
    command
}

fn draw_project_dialog(ctx: &egui::Context, state: &mut HubState) -> HubAction {
    let p = theme::palette();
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
                ui.label(heading(tr("Rename Project"), 19.0));
                ui.weak(tr("Project name"));
                let response =
                    ui.add(egui::TextEdit::singleline(name).desired_width(ui.available_width()));
                if *focus_name {
                    response.request_focus();
                    *focus_name = false;
                }
                let enter =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let valid = crate::project_files::valid_project_name(name);
                    let save = ui
                        .add_enabled(valid, egui::Button::new(tr("Rename")).fill(p.primary))
                        .clicked();
                    if valid && (save || enter) {
                        action = HubAction::RenameProject {
                            path: project.path.clone(),
                            name: name.trim().to_owned(),
                        };
                    }
                    cancelled = ui.button(tr("Cancel")).clicked();
                });
            }
            ProjectDialog::Recycle(project) => {
                ui.label(heading(tr("Delete Project?"), 19.0));
                ui.label(tr("Move {project} and all its files to the Recycle Bin?").replace("{project}", &project.name));
                ui.label(RichText::new(project.path.to_string_lossy()).color(p.muted));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    cancelled = ui.button(tr("Cancel")).clicked();
                    if ui
                        .add(
                            egui::Button::new((Icon::Trash.atom(), tr("Move to Recycle Bin")))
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
