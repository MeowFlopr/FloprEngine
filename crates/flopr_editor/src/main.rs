#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod config;
mod console;
mod hierarchy;
mod hub;
mod icon;
mod inspector;
mod profiler;
mod project_files;
mod script_editor;
mod settings_ui;
mod sfx_editor;
mod sprite_editor;
mod templates;
mod undo;
mod viewport;

use assets::sanitize_asset_stem;
use config::{EditorSettings, normalize_path, open_in_file_manager};
use console::LogFilter;
use egui::{Color32, RichText, TextureId, Vec2};
use flopr_core::{Camera, EngineWorld, EntityData, LogLevel, SceneData, ViewMode};
use flopr_mcp::{EngineRuntime, IpcRequest, IpcResponse};
use flopr_render::{EditorCameraOverride, OffscreenTarget, RenderOptions, SceneRenderer};
use hub::{HubAction, HubState};
use icon::{Icon, icon_button};
use settings_ui::{
    ExportModalState, ProjectSettingsState, draw_editor_settings_window, draw_export_window,
    draw_project_settings_window,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

pub(crate) const SHELL: Color32 = Color32::from_rgb(14, 17, 24);
pub(crate) const PANEL: Color32 = Color32::from_rgb(22, 26, 36);
pub(crate) const HEADER: Color32 = Color32::from_rgb(28, 33, 45);
pub(crate) const BORDER: Color32 = Color32::from_rgb(41, 47, 61);
pub(crate) const TEXT: Color32 = Color32::from_rgb(233, 236, 245);
pub(crate) const MUTED: Color32 = Color32::from_rgb(157, 166, 187);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(157, 130, 255);
pub(crate) const PRIMARY: Color32 = Color32::from_rgb(102, 68, 221);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(44, 37, 80);

pub(crate) fn heading(text: &str, size: f32) -> RichText {
    RichText::new(text).font(egui::FontId::new(
        size,
        egui::FontFamily::Name("editor heading".into()),
    ))
}

fn configure_editor_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut headings = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Some(windows) = std::env::var_os("WINDIR") {
        let dir = PathBuf::from(windows).join("Fonts");
        if let Ok(data) = fs::read(dir.join("segoeui.ttf")) {
            fonts.font_data.insert(
                "Segoe UI".into(),
                Arc::new(egui::FontData::from_owned(data)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "Segoe UI".into());
        }
        if let Ok(data) = fs::read(dir.join("seguisb.ttf")) {
            fonts.font_data.insert(
                "Segoe UI Semibold".into(),
                Arc::new(egui::FontData::from_owned(data)),
            );
            headings.insert(0, "Segoe UI Semibold".into());
        }
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("editor heading".into()), headings);
    ctx.set_fonts(fonts);
    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.interact_size = Vec2::new(38.0, 25.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.indent = 12.0;
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    let visuals = &mut style.visuals;
    visuals.panel_fill = SHELL;
    visuals.window_fill = PANEL;
    visuals.window_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.faint_bg_color = HEADER;
    visuals.extreme_bg_color = SHELL;
    visuals.text_edit_bg_color = Some(SHELL);
    visuals.code_bg_color = SHELL;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.collapsing_header_frame = true;
    visuals.indent_has_left_vline = false;
    for (widget, fill, outline) in [
        (&mut visuals.widgets.noninteractive, PANEL, BORDER),
        (&mut visuals.widgets.inactive, HEADER, BORDER),
        (
            &mut visuals.widgets.hovered,
            Color32::from_rgb(39, 45, 61),
            MUTED,
        ),
        (&mut visuals.widgets.active, SELECTED, ACCENT),
        (&mut visuals.widgets.open, SELECTED, ACCENT),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = egui::Stroke::new(1.0, outline);
        widget.fg_stroke = egui::Stroke::new(1.0, TEXT);
        widget.corner_radius = 4.into();
        widget.expansion = 0.0;
    }
    ctx.set_global_style(style);
}

pub(crate) fn editor_panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(6)
        .outer_margin(3)
        .inner_margin(9)
}

pub(crate) fn editor_tab(
    ui: &mut egui::Ui,
    active: bool,
    icon: Option<Icon>,
    label: &str,
) -> egui::Response {
    let text = if active {
        heading(label, 14.0)
    } else {
        RichText::new(label).color(MUTED)
    };
    let button = if let Some(icon) = icon {
        let glyph = icon.tinted(if active { ACCENT } else { MUTED });
        egui::Button::new((glyph, text))
    } else {
        egui::Button::new(text)
    };
    let response = ui.add(button.frame_when_inactive(false));
    if active {
        let rect = response.rect.shrink2(Vec2::new(3.0, 0.0));
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 1.0,
            egui::Stroke::new(2.0, ACCENT),
        );
    }
    response
}

struct PendingIpc {
    req: IpcRequest,
    reply: Sender<IpcResponse>,
}

#[derive(PartialEq, Eq)]
pub(crate) enum BottomTab {
    Console,
    Assets,
    Profiler,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewportTab {
    Scene,
    Game,
    Script,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SceneTool {
    Select,
    Move,
    Rotate,
    Scale,
    Pan,
    Tile,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TileBrushMode {
    Paint,
    Rect,
    Fill,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GizmoAxis {
    Free,
    X,
    Y,
}

pub(crate) enum GizmoDrag {
    MoveAxis {
        axis: GizmoAxis,
        world_start: [f32; 2],
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
    Rotate {
        center: [f32; 2],
        start_angle: f32,
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
    Scale {
        axis: GizmoAxis,
        center: [f32; 2],
        start_delta: [f32; 2],
        start_dist: f32,
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamKind {
    Float,
    Int,
    Bool,
    String,
}

impl ParamKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Float => "Float",
            Self::Int => "Int",
            Self::Bool => "Bool",
            Self::String => "String",
        }
    }
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    egui_ctx: egui::Context,
    egui_winit: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
    scene_renderer: SceneRenderer,
    viewport_target: OffscreenTarget,
    viewport_tex_id: TextureId,
}

pub(crate) struct EntityDrag {
    pub(crate) pointer_start: egui::Pos2,
    pub(crate) world_start: [f32; 2],
    pub(crate) entries: Vec<(u64, [f32; 3])>,
    pub(crate) moved: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    Hub,
    Editor,
}

struct PendingProjectOpen {
    path: PathBuf,
    label: String,
    painted_frames: u8,
}

pub(crate) struct EditorApp {
    pub(crate) runtime: EngineRuntime,
    gpu: Option<GpuState>,
    ipc_rx: Receiver<PendingIpc>,
    ipc_addr: String,
    screen: AppScreen,
    settings: EditorSettings,
    hub: HubState,
    startup_intro_elapsed: Option<f32>,
    pending_project_open: Option<PendingProjectOpen>,
    project_fade_elapsed: Option<f32>,
    scene_dirty: bool,
    show_project_settings: bool,
    show_editor_settings: bool,
    show_export_modal: bool,
    show_new_scene_modal: bool,
    new_scene_name: String,
    show_save_as_modal: bool,
    save_as_scene_name: String,
    quit_requested: bool,
    project_settings_state: ProjectSettingsState,
    export_state: ExportModalState,
    pub(crate) egui_textures: HashMap<PathBuf, egui::TextureHandle>,
    pub(crate) sprite_editor: sprite_editor::SpriteEditorState,
    pub(crate) sfx_editor: sfx_editor::SfxEditorState,
    pub(crate) pending_texture_invalidations: Vec<String>,
    last_window_title: String,
    pub(crate) selected_id: Option<u64>,
    pub(crate) selected_ids: BTreeSet<u64>,
    pub(crate) hierarchy_filter: String,
    pub(crate) hierarchy_collapsed: HashSet<u64>,
    pub(crate) hierarchy_drag_id: Option<u64>,
    pub(crate) hierarchy_sort: hierarchy::HierarchySortMode,
    pub(crate) hierarchy_folders_first: bool,
    pub(crate) log_search: String,
    pub(crate) log_filter: LogFilter,
    pub(crate) dock_open: bool,
    pub(crate) viewport_tab: ViewportTab,
    pub(crate) scene_tool: SceneTool,
    play_paused: bool,
    pub(crate) inspector_edit: Option<egui::Id>,
    pub(crate) show_grid: bool,
    pub(crate) show_colliders: bool,
    pub(crate) show_camera_bounds: bool,
    pub(crate) show_ui: bool,
    pub(crate) snap_enabled: bool,
    pub(crate) snap_size: f32,
    pub(crate) active_tile_id: u32,
    pub(crate) tile_brush_mode: TileBrushMode,
    pub(crate) tile_painting: bool,
    pub(crate) tile_rect_start: Option<(i32, i32)>,
    pub(crate) tile_rect_erase: bool,
    pub(crate) marquee_start: Option<egui::Pos2>,
    pub(crate) gizmo_drag: Option<GizmoDrag>,
    pub(crate) use_editor_camera: bool,
    pub(crate) cam_2d_center: [f32; 2],
    pub(crate) cam_2d_zoom: f32,
    pub(crate) cam_3d_target: [f32; 3],
    pub(crate) cam_3d_yaw: f32,
    pub(crate) cam_3d_pitch: f32,
    pub(crate) cam_3d_distance: f32,
    pub(crate) bottom_tab: BottomTab,
    pub(crate) profiler: profiler::ProfilerState,
    #[cfg(not(target_arch = "wasm32"))]
    gilrs: Option<gilrs::Gilrs>,
    #[cfg(not(target_arch = "wasm32"))]
    gamepad_ids: Vec<gilrs::GamepadId>,
    pub(crate) script_editor: script_editor::ScriptEditorState,
    pub(crate) new_param_key: String,
    pub(crate) new_param_kind: ParamKind,
    pub(crate) new_clip_name: String,
    pub(crate) new_asset_name: String,
    pub(crate) new_folder_name: String,
    pub(crate) assets_selected_dir: String,
    pub(crate) assets_collapsed_dirs: HashSet<String>,
    pub(crate) asset_import_status: String,
    pub(crate) hovered_drop_files: bool,
    pub(crate) undo_history: undo::UndoHistory,
    pub(crate) dragging_entity: Option<EntityDrag>,
    last_frame: Instant,
    last_dt: f32,
    accum_dt: f32,
    fps_smooth: f32,
    pub(crate) viewport_size: [u32; 2],
}

impl EditorApp {
    fn new(
        initial_project: Option<PathBuf>,
        ipc_addr: String,
        ipc_rx: Receiver<PendingIpc>,
    ) -> Self {
        let mut settings = EditorSettings::load();
        let hub = HubState::new(&settings);
        let mut runtime = EngineRuntime::new();
        if let Some(err) = runtime.audio.init_error().map(ToString::to_string) {
            runtime.world.log(LogLevel::Warn, "audio", err);
        }
        let mut screen = AppScreen::Hub;
        if let Some(ref proj_path) = initial_project {
            if proj_path.exists() {
                match runtime.open_project(proj_path) {
                    Ok(()) => {
                        let name = runtime
                            .world
                            .project_config
                            .as_ref()
                            .map(|c| c.name.clone())
                            .unwrap_or_else(|| String::from("FloprGame"));
                        settings.record_recent(name, proj_path);
                        screen = AppScreen::Editor;
                    }
                    Err(err) => {
                        runtime.world.log(
                            LogLevel::Error,
                            "editor",
                            format!("Failed to open project: {err}"),
                        );
                    }
                }
            }
        }
        let show_grid = settings.default_show_grid;
        let show_colliders = settings.default_show_colliders;
        let snap_enabled = settings.default_snap;
        let snap_size = settings.default_snap_size;
        let startup_intro_elapsed = settings.startup_animation.then_some(0.0);
        Self {
            runtime,
            gpu: None,
            ipc_rx,
            ipc_addr,
            screen,
            settings,
            hub,
            startup_intro_elapsed,
            pending_project_open: None,
            project_fade_elapsed: None,
            scene_dirty: false,
            show_project_settings: false,
            show_editor_settings: false,
            show_export_modal: false,
            show_new_scene_modal: false,
            new_scene_name: String::from("level_2"),
            show_save_as_modal: false,
            save_as_scene_name: String::from("main_copy"),
            quit_requested: false,
            project_settings_state: ProjectSettingsState::default(),
            export_state: ExportModalState::default(),
            egui_textures: HashMap::new(),
            sprite_editor: sprite_editor::SpriteEditorState::default(),
            sfx_editor: sfx_editor::SfxEditorState::default(),
            pending_texture_invalidations: Vec::new(),
            last_window_title: String::new(),
            selected_id: Some(1),
            selected_ids: BTreeSet::from([1]),
            hierarchy_filter: String::new(),
            hierarchy_collapsed: HashSet::new(),
            hierarchy_drag_id: None,
            hierarchy_sort: hierarchy::HierarchySortMode::CreationOrder,
            hierarchy_folders_first: true,
            log_search: String::new(),
            log_filter: LogFilter::All,
            dock_open: false,
            viewport_tab: ViewportTab::Scene,
            scene_tool: SceneTool::Move,
            play_paused: false,
            inspector_edit: None,
            show_grid,
            show_colliders,
            show_camera_bounds: false,
            show_ui: true,
            snap_enabled,
            snap_size,
            active_tile_id: 0,
            tile_brush_mode: TileBrushMode::Paint,
            tile_painting: false,
            tile_rect_start: None,
            tile_rect_erase: false,
            marquee_start: None,
            gizmo_drag: None,
            use_editor_camera: true,
            cam_2d_center: [0.0, 0.0],
            cam_2d_zoom: 1.0,
            cam_3d_target: [0.0, 0.5, 0.0],
            cam_3d_yaw: 0.65,
            cam_3d_pitch: 0.45,
            cam_3d_distance: 10.0,
            bottom_tab: BottomTab::Console,
            profiler: profiler::ProfilerState::default(),
            #[cfg(not(target_arch = "wasm32"))]
            gilrs: gilrs::Gilrs::new().ok(),
            #[cfg(not(target_arch = "wasm32"))]
            gamepad_ids: Vec::new(),
            script_editor: script_editor::ScriptEditorState::default(),
            new_param_key: String::new(),
            new_param_kind: ParamKind::Float,
            new_clip_name: String::new(),
            new_asset_name: String::from("new_item"),
            new_folder_name: String::from("subfolder"),
            assets_selected_dir: String::new(),
            assets_collapsed_dirs: HashSet::new(),
            asset_import_status: String::new(),
            hovered_drop_files: false,
            undo_history: undo::UndoHistory::new(),
            dragging_entity: None,
            last_frame: Instant::now(),
            last_dt: 1.0 / 60.0,
            accum_dt: 0.0,
            fps_smooth: 60.0,
            viewport_size: [800, 500],
        }
    }

    fn has_modal_open(&self) -> bool {
        self.show_project_settings
            || self.show_editor_settings
            || self.show_export_modal
            || self.show_new_scene_modal
            || self.show_save_as_modal
            || self.sprite_editor.open
            || self.sfx_editor.open
    }

    fn request_open_project(&mut self, path: PathBuf) -> Result<(), String> {
        if self.settings.startup_animation && self.gpu.is_some() {
            let label = EngineWorld::peek_project_config_dir(&path)
                .map(|c| c.name)
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Project")
                        .to_string()
                });
            self.pending_project_open = Some(PendingProjectOpen {
                path,
                label,
                painted_frames: 0,
            });
            Ok(())
        } else {
            self.open_project_into_editor(path)
        }
    }

    fn open_project_into_editor(&mut self, path: PathBuf) -> Result<(), String> {
        self.runtime.stop_play();
        self.runtime.audio.clear_cache();
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.scene_renderer.clear_all_caches();
        }
        self.runtime.open_project(&path)?;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.scene_renderer
                .warmup_world_textures(&gpu.device, &gpu.queue, &self.runtime.world);
        }
        let name = self
            .runtime
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| String::from("FloprGame"));
        self.settings.record_recent(name, &path);
        self.hub.refresh(&self.settings);
        self.undo_history.clear();
        self.egui_textures.clear();
        self.scene_dirty = false;
        self.hierarchy_collapsed.clear();
        self.hierarchy_drag_id = None;
        self.assets_selected_dir.clear();
        self.assets_collapsed_dirs.clear();
        self.script_editor = script_editor::ScriptEditorState::default();
        self.export_state = ExportModalState::default();
        self.project_settings_state = ProjectSettingsState::default();
        let first_id = self.runtime.world.list_entities().first().map(|e| e.id);
        self.select_single(first_id);
        self.viewport_tab = ViewportTab::Scene;
        self.scene_tool = SceneTool::Move;
        self.cam_2d_center = [0.0, 0.0];
        self.cam_2d_zoom = 1.0;
        self.screen = AppScreen::Editor;
        Ok(())
    }

    fn create_and_open_project(
        &mut self,
        dir: PathBuf,
        name: String,
        template: templates::ProjectTemplate,
    ) -> Result<(), String> {
        let created = templates::create_project_from_template(&dir, &name, template)?;
        self.open_project_into_editor(created)
    }

    fn create_and_load_scene(&mut self, raw_name: &str) -> Result<(), String> {
        let Some(root) = self.runtime.world.project_root.clone() else {
            return Err(String::from("No project loaded"));
        };
        let stem = sanitize_asset_stem(raw_name);
        let target = root.join("scenes").join(format!("{stem}.ron"));
        if target.exists() {
            return Err(format!("Scene already exists: scenes/{stem}.ron"));
        }
        let mut cam = EntityData::new_empty(1, "MainCamera");
        cam.tag = String::from("camera");
        cam.camera = Some(Camera::default());
        let scene = SceneData {
            name: stem.clone(),
            view_mode: self.runtime.world.view_mode,
            entities: vec![cam],
            ..Default::default()
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let encoded =
            ron::ser::to_string_pretty(&scene, Default::default()).map_err(|e| e.to_string())?;
        fs::write(&target, encoded).map_err(|e| e.to_string())?;
        self.runtime
            .world
            .load_scene_file(&target)
            .map_err(|e| e.to_string())?;
        self.runtime.scripts.reset_runtime();
        self.runtime
            .scripts
            .reload_if_changed(&mut self.runtime.world);
        self.undo_history.clear();
        self.scene_dirty = false;
        self.select_single(Some(1));
        Ok(())
    }

    pub(crate) fn push_undo(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        self.undo_history.push_before_edit(&self.runtime.world);
        self.scene_dirty = true;
    }

    fn undo(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        if self.undo_history.undo(&mut self.runtime.world) {
            self.runtime.scripts.reset_runtime();
            self.scene_dirty = true;
        }
    }

    fn redo(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        if self.undo_history.redo(&mut self.runtime.world) {
            self.runtime.scripts.reset_runtime();
            self.scene_dirty = true;
        }
    }

    fn save_current_scene(&mut self) {
        match self.runtime.world.save_scene_file(None) {
            Ok(p) => {
                self.scene_dirty = false;
                self.runtime
                    .world
                    .log(LogLevel::Info, "editor", format!("Saved {}", p.display()));
            }
            Err(e) => {
                self.runtime
                    .world
                    .log(LogLevel::Error, "editor", format!("Save failed: {e}"));
            }
        }
    }

    pub(crate) fn select_single(&mut self, id: Option<u64>) {
        self.selected_ids.clear();
        if let Some(eid) = id {
            self.selected_ids.insert(eid);
        }
        self.selected_id = id;
    }

    pub(crate) fn toggle_select(&mut self, id: u64) {
        if self.selected_ids.contains(&id) {
            self.selected_ids.remove(&id);
            if self.selected_id == Some(id) {
                self.selected_id = self.selected_ids.iter().next().copied();
            }
        } else {
            self.selected_ids.insert(id);
            self.selected_id = Some(id);
        }
    }

    pub(crate) fn is_selected(&self, id: u64) -> bool {
        self.selected_id == Some(id) || self.selected_ids.contains(&id)
    }

    pub(crate) fn duplicate_selected(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        let ids: Vec<u64> = if !self.selected_ids.is_empty() {
            self.selected_ids.iter().copied().collect()
        } else if let Some(sel_id) = self.selected_id {
            vec![sel_id]
        } else {
            Vec::new()
        };
        if ids.is_empty() {
            return;
        }
        let selected_set: BTreeSet<u64> = ids.iter().copied().collect();
        let roots: Vec<u64> = ids
            .into_iter()
            .filter(|&id| {
                self.runtime
                    .world
                    .get_entity_data(id)
                    .and_then(|e| e.parent)
                    .is_none_or(|pid| !selected_set.contains(&pid))
            })
            .collect();
        self.push_undo();
        let mut new_selection = BTreeSet::new();
        let mut last_id = None;
        for id in roots {
            if let Ok(new_id) = self.runtime.world.duplicate_entity(id, [16.0, 16.0, 0.0]) {
                new_selection.insert(new_id);
                last_id = Some(new_id);
            }
        }
        if !new_selection.is_empty() {
            self.selected_ids = new_selection;
            self.selected_id = last_id;
        }
    }

    fn init_gpu(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("Flopr")
            .with_min_inner_size(winit::dpi::LogicalSize::new(880.0, 560.0))
            .with_inner_size(winit::dpi::LogicalSize::new(1380.0, 800.0))
            .with_window_icon(icon::build_window_icon());
        let window = Arc::new(event_loop.create_window(attrs).unwrap());

        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(Arc::clone(&window)).unwrap();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .unwrap();

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("flopr_editor_device"),
            ..Default::default()
        }))
        .unwrap();

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &surface_config);

        let egui_ctx = egui::Context::default();
        configure_editor_style(&egui_ctx);
        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let mut egui_renderer = egui_wgpu::Renderer::new(
            &device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );

        let scene_renderer =
            SceneRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let viewport_target = scene_renderer.create_offscreen_target(
            &device,
            self.viewport_size[0],
            self.viewport_size[1],
        );
        let viewport_tex_id = egui_renderer.register_native_texture(
            &device,
            &viewport_target.unorm_view,
            wgpu::FilterMode::Linear,
        );

        self.gpu = Some(GpuState {
            window,
            surface,
            device,
            queue,
            surface_config,
            egui_ctx,
            egui_winit,
            egui_renderer,
            scene_renderer,
            viewport_target,
            viewport_tex_id,
        });
    }

    fn fixed_dt(&self) -> f32 {
        self.runtime
            .world
            .project_config
            .as_ref()
            .map_or(1.0 / 60.0, |config| config.fixed_dt)
    }

    fn process_ipc(&mut self) {
        let was_playing = self.runtime.world.playing;
        while let Ok(pending) = self.ipc_rx.try_recv() {
            let is_project_switch =
                matches!(pending.req.tool.as_str(), "open_project" | "create_project");
            let resp = if let Some(gpu) = self.gpu.as_mut() {
                self.runtime.execute_tool(
                    &pending.req.tool,
                    &pending.req.args,
                    Some((&gpu.device, &gpu.queue, &mut gpu.scene_renderer)),
                )
            } else {
                self.runtime
                    .execute_tool(&pending.req.tool, &pending.req.args, None)
            };
            if pending.req.tool == "generate_pixel_sprite"
                && resp.ok
                && let Some(rel) = pending.req.args.get("path").and_then(|v| v.as_str())
                && let Some(root) = &self.runtime.world.project_root
            {
                self.egui_textures.remove(&root.join(rel));
            }
            if is_project_switch && resp.ok {
                if let Some(root) = self.runtime.world.project_root.clone() {
                    let name = self
                        .runtime
                        .world
                        .project_config
                        .as_ref()
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| String::from("FloprGame"));
                    self.settings.record_recent(name, &root);
                    self.hub.refresh(&self.settings);
                    self.undo_history.clear();
                    self.egui_textures.clear();
                    self.scene_dirty = false;
                    self.hierarchy_collapsed.clear();
                    self.hierarchy_drag_id = None;
                    self.assets_selected_dir.clear();
                    self.assets_collapsed_dirs.clear();
                    self.script_editor = script_editor::ScriptEditorState::default();
                    self.screen = AppScreen::Editor;
                }
            }
            let _ = pending.reply.send(resp);
        }
        if self.runtime.world.playing != was_playing {
            self.play_state_changed();
        }
    }

    fn render_frame(&mut self) {
        self.process_ipc();

        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.1);
        self.last_frame = now;
        self.last_dt = dt;
        let inst_fps = 1.0 / dt;
        self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;

        if let Some(t) = self.startup_intro_elapsed.as_mut() {
            *t += dt;
            if *t >= 0.58 {
                self.startup_intro_elapsed = None;
            }
        }
        if let Some(t) = self.project_fade_elapsed.as_mut() {
            *t += dt;
            if *t >= 0.18 {
                self.project_fade_elapsed = None;
            }
        }

        if let Some(pending) = self.pending_project_open.as_ref()
            && pending.painted_frames >= 1
            && let Some(pending) = self.pending_project_open.take()
        {
            match self.open_project_into_editor(pending.path) {
                Ok(()) => {
                    self.project_fade_elapsed = Some(0.0);
                }
                Err(err) => {
                    self.hub.status_error = Some(err);
                }
            }
        }

        let mut sim_ms = 0.0f32;
        if self.screen == AppScreen::Editor && self.runtime.world.playing && !self.play_paused {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(gilrs) = &mut self.gilrs {
                poll_editor_gamepad(gilrs, &mut self.gamepad_ids, &mut self.runtime.world.input);
            }
            let sim_start = Instant::now();
            let fixed_dt = self.fixed_dt();
            self.accum_dt += dt;
            let mut steps = 0;
            while self.accum_dt >= fixed_dt && steps < 4 {
                self.runtime.step_one_frame(fixed_dt);
                self.accum_dt -= fixed_dt;
                steps += 1;
            }
            sim_ms = sim_start.elapsed().as_secs_f32() * 1000.0;
            if self.runtime.world.quit_requested {
                self.runtime.stop_play();
                self.play_state_changed();
            }
        }

        let desired_title = match self.screen {
            AppScreen::Hub => String::from("Flopr — Project Hub"),
            AppScreen::Editor => {
                let proj = self
                    .runtime
                    .world
                    .project_config
                    .as_ref()
                    .map_or("No Project", |c| c.name.as_str());
                let dirty = if self.scene_dirty { "*" } else { "" };
                format!(
                    "Flopr — {} / {}{}",
                    proj, self.runtime.world.scene_name, dirty
                )
            }
        };

        let Some(mut gpu) = self.gpu.take() else {
            return;
        };

        if desired_title != self.last_window_title {
            gpu.window.set_title(&desired_title);
            self.last_window_title = desired_title;
        }
        gpu.egui_ctx
            .set_zoom_factor(self.settings.ui_scale.clamp(0.85, 1.5));

        if self.screen == AppScreen::Hub
            && let Some(path) = self.hub.next_preview()
            && let Some(image) = project_preview(&mut gpu, &path)
        {
            self.hub.finish_preview(&gpu.egui_ctx, path, image);
        }

        let raw_input = gpu.egui_winit.take_egui_input(&gpu.window);
        let mut full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            self.draw_ui(ui, gpu.viewport_tex_id);
        });

        let vp_w = self.viewport_size[0];
        let vp_h = self.viewport_size[1];
        self.runtime.world.viewport_size = [vp_w, vp_h];
        if self.screen == AppScreen::Editor
            && (gpu.viewport_target.width != vp_w || gpu.viewport_target.height != vp_h)
        {
            gpu.viewport_target =
                gpu.scene_renderer
                    .create_offscreen_target(&gpu.device, vp_w, vp_h);
            gpu.egui_renderer.update_egui_texture_from_wgpu_texture(
                &gpu.device,
                &gpu.viewport_target.unorm_view,
                wgpu::FilterMode::Linear,
                gpu.viewport_tex_id,
            );
        }

        let scene_visible = self.viewport_tab == ViewportTab::Scene;
        let cam_override = if scene_visible && self.use_editor_camera {
            Some(match self.runtime.world.view_mode {
                ViewMode::Mode2D => EditorCameraOverride::Ortho2D {
                    center: self.cam_2d_center,
                    zoom: self.cam_2d_zoom,
                },
                ViewMode::Mode3D => EditorCameraOverride::Orbit3D {
                    target: self.cam_3d_target,
                    yaw: self.cam_3d_yaw,
                    pitch: self.cam_3d_pitch,
                    distance: self.cam_3d_distance,
                },
            })
        } else {
            None
        };

        gpu.egui_winit
            .handle_platform_output(&gpu.window, full_output.platform_output);

        let tris = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        for (id, image_deltas) in full_output.textures_delta.set.drain() {
            for image_delta in &image_deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, id, image_delta);
            }
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                for id in full_output.textures_delta.free.drain() {
                    gpu.egui_renderer.free_texture(&id);
                }
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                self.gpu = Some(gpu);
                return;
            }
            _ => {
                for id in full_output.textures_delta.free.drain() {
                    gpu.egui_renderer.free_texture(&id);
                }
                self.gpu = Some(gpu);
                return;
            }
        };

        let frame_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("editor_frame_encoder"),
            });

        let mut render_ms = 0.0f32;
        if self.screen == AppScreen::Editor && self.viewport_tab != ViewportTab::Script {
            let render_start = Instant::now();
            for rel in self.pending_texture_invalidations.drain(..) {
                gpu.scene_renderer
                    .invalidate_texture(self.runtime.world.project_root.as_deref(), &rel);
            }
            gpu.scene_renderer.render_world(
                &gpu.device,
                &gpu.queue,
                &mut encoder,
                &gpu.viewport_target.view,
                gpu.viewport_target.width,
                gpu.viewport_target.height,
                &self.runtime.world,
                RenderOptions {
                    show_grid: scene_visible && self.show_grid,
                    show_colliders: scene_visible && self.show_colliders,
                    show_camera_bounds: scene_visible && self.show_camera_bounds,
                    show_ui: !scene_visible || self.show_ui,
                    selected_entity_id: if scene_visible && !self.runtime.world.playing {
                        self.selected_id
                    } else {
                        None
                    },
                    selected_entity_ids: if scene_visible && !self.runtime.world.playing {
                        self.selected_ids.iter().copied().collect()
                    } else {
                        Vec::new()
                    },
                    camera_override: cam_override,
                },
            );
            render_ms = render_start.elapsed().as_secs_f32() * 1000.0;
        }
        let particle_count: usize = self
            .runtime
            .world
            .ecs
            .query::<&flopr_core::ParticleEmitter2D>()
            .iter()
            .map(|e| e.particles.len())
            .sum();
        self.profiler.push(profiler::FrameSample {
            frame_ms: dt * 1000.0,
            sim_ms,
            render_ms,
            entities: self.runtime.world.id_to_entity.len(),
            particles: particle_count,
        });

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.surface_config.width, gpu.surface_config.height],
            pixels_per_point: full_output.pixels_per_point,
        };

        let extra_cmds = gpu.egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &tris,
            &screen_desc,
        );

        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.05,
                            g: 0.06,
                            b: 0.08,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let mut static_rpass = rpass.forget_lifetime();
            gpu.egui_renderer
                .render(&mut static_rpass, &tris, &screen_desc);
        }

        let mut cmd_buffers = extra_cmds;
        cmd_buffers.push(encoder.finish());
        gpu.queue.submit(cmd_buffers);
        gpu.queue.present(frame);

        for id in full_output.textures_delta.free.drain() {
            gpu.egui_renderer.free_texture(&id);
        }

        gpu.window.request_redraw();
        self.gpu = Some(gpu);
    }

    fn handle_editor_hotkeys(&mut self, ui: &egui::Ui) {
        if self.screen != AppScreen::Editor
            || self.runtime.world.playing
            || self.has_modal_open()
            || self.viewport_tab == ViewportTab::Script
            || ui.ctx().text_edit_focused()
        {
            return;
        }
        let (do_undo, do_redo, do_save, do_dup, do_del, tool_switch) = ui.input(|input| {
            use egui::Key;
            let (mut undo, mut redo, mut save, mut duplicate, mut delete) =
                (false, false, false, false, false);
            let mut tool_switch: Option<SceneTool> = None;
            for event in &input.events {
                let egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                let key = match key {
                    Key::Z | Key::Y | Key::S | Key::D | Key::Delete => *key,
                    _ => physical_key.unwrap_or(*key),
                };
                let control = modifiers.command || modifiers.ctrl;
                match (key, control, modifiers.shift) {
                    (Key::Z, true, false) => undo = true,
                    (Key::Z, true, true) | (Key::Y, true, _) => redo = true,
                    (Key::S, true, _) => save = true,
                    (Key::D, true, _) => duplicate = true,
                    (Key::Delete, _, _) => delete = true,
                    (Key::Q, false, false) => tool_switch = Some(SceneTool::Select),
                    (Key::W, false, false) => tool_switch = Some(SceneTool::Move),
                    (Key::E, false, false) => tool_switch = Some(SceneTool::Rotate),
                    (Key::R, false, false) => tool_switch = Some(SceneTool::Scale),
                    (Key::H, false, false) => tool_switch = Some(SceneTool::Pan),
                    (Key::T, false, false) => tool_switch = Some(SceneTool::Tile),
                    _ => {}
                }
            }
            (undo, redo, save, duplicate, delete, tool_switch)
        });
        if let Some(tool) = tool_switch {
            self.scene_tool = tool;
        }
        if do_undo {
            self.undo();
        }
        if do_redo {
            self.redo();
        }
        if do_save {
            self.save_current_scene();
        }
        if do_dup {
            self.duplicate_selected();
        }
        if do_del {
            self.delete_selected();
        }
    }

    fn draw_ui(&mut self, ui: &mut egui::Ui, viewport_tex_id: TextureId) {
        ui.painter().rect_filled(ui.max_rect(), 0, SHELL);
        if self.screen == AppScreen::Hub {
            let action = hub::draw_hub(ui, &mut self.hub, &mut self.settings, &self.ipc_addr);
            match action {
                HubAction::None => {}
                HubAction::OpenProject(path) => {
                    if let Err(err) = self.request_open_project(path) {
                        self.hub.status_error = Some(err);
                    }
                }
                HubAction::RenameProject { path, name } => {
                    let is_loaded = self
                        .runtime
                        .world
                        .project_root
                        .as_ref()
                        .is_some_and(|root| normalize_path(root) == path);
                    match project_files::rename_project(&path, &name) {
                        Ok(()) => {
                            if is_loaded
                                && let Some(config) = &mut self.runtime.world.project_config
                            {
                                config.name = name.clone();
                            }
                            self.settings.rename_recent(&path, &name);
                            self.hub.close_project_dialog();
                            self.hub.refresh(&self.settings);
                        }
                        Err(err) => self.hub.status_error = Some(err),
                    }
                }
                HubAction::RecycleProject(path) => {
                    let is_loaded = self
                        .runtime
                        .world
                        .project_root
                        .as_ref()
                        .is_some_and(|root| normalize_path(root) == path);
                    match project_files::recycle_project(&path) {
                        Ok(()) => {
                            if is_loaded {
                                self.runtime.audio.stop_all();
                                self.runtime.world = EngineWorld::new();
                                self.runtime.scripts.invalidate_all();
                                self.runtime.editor_snapshot = None;
                                self.scene_dirty = false;
                                self.select_single(None);
                                self.undo_history.clear();
                            }
                            self.settings.remove_recent(&path.to_string_lossy());
                            self.hub.close_project_dialog();
                            self.hub.refresh(&self.settings);
                        }
                        Err(err) => self.hub.status_error = Some(err),
                    }
                }
                HubAction::CreateProject {
                    dir,
                    name,
                    template,
                } => {
                    if let Err(err) = self.create_and_open_project(dir, name, template) {
                        self.hub.status_error = Some(err);
                    }
                }
            }
            self.draw_startup_and_loading_overlays(ui);
            return;
        }

        self.handle_editor_hotkeys(ui);
        self.draw_toolbar(ui);
        self.draw_status(ui);
        self.draw_bottom_panel(ui);
        self.draw_hierarchy(ui);
        self.draw_inspector(ui);
        self.draw_viewport(ui, viewport_tex_id);
        self.draw_modals(ui.ctx());
        if self.hovered_drop_files {
            let rect = ui.max_rect();
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(18, 22, 34, 175));
            ui.painter().rect_stroke(
                rect.shrink(16.0),
                8.0,
                egui::Stroke::new(2.0, ACCENT),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop PNG / WAV / OGG / TTF / OTF to import into project assets/",
                egui::FontId::proportional(18.0),
                TEXT,
            );
        }
        self.draw_startup_and_loading_overlays(ui);
    }

    fn draw_startup_and_loading_overlays(&mut self, ui: &mut egui::Ui) {
        if self.startup_intro_elapsed.is_none()
            && self.pending_project_open.is_none()
            && self.project_fade_elapsed.is_none()
        {
            return;
        }
        if ui.input(|i| i.pointer.any_pressed() || !i.keys_down.is_empty()) {
            self.startup_intro_elapsed = None;
            self.project_fade_elapsed = None;
        }
        let rect = ui.max_rect();
        let fg = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.make_persistent_id("flopr_editor_overlay"),
        ));

        if let Some(t) = self.startup_intro_elapsed {
            let fade = if t < 0.36 {
                1.0
            } else {
                (1.0 - (t - 0.36) / 0.22).clamp(0.0, 1.0)
            };
            let bg_a = (fade * 244.0).round() as u8;
            fg.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(12, 15, 22, bg_a));
            let logo_progress = (t / 0.32).clamp(0.0, 1.0);
            let logo_size = (rect.width().min(rect.height()) * 0.14).clamp(72.0, 118.0);
            let logo_rect = egui::Rect::from_center_size(
                rect.center() - Vec2::new(0.0, 22.0),
                Vec2::splat(logo_size),
            );
            fg.circle_filled(
                logo_rect.center(),
                logo_size * 0.72,
                Color32::from_rgba_unmultiplied(124, 58, 237, (42.0 * fade) as u8),
            );
            icon::paint_flopr_logo(&fg, logo_rect, logo_progress);
            let text_a = (((t - 0.08) / 0.2).clamp(0.0, 1.0) * fade * 255.0).round() as u8;
            fg.text(
                logo_rect.center_bottom() + Vec2::new(0.0, 18.0),
                egui::Align2::CENTER_TOP,
                "Flopr",
                egui::FontId::new(26.0, egui::FontFamily::Name("editor heading".into())),
                Color32::from_rgba_unmultiplied(233, 236, 245, text_a),
            );
            ui.ctx().request_repaint();
            return;
        }

        if let Some(pending) = self.pending_project_open.as_mut() {
            pending.painted_frames = pending.painted_frames.saturating_add(1);
            fg.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(12, 15, 22, 232));
            let card = egui::Rect::from_center_size(rect.center(), Vec2::new(320.0, 178.0));
            fg.rect_filled(card, 12.0, PANEL);
            fg.rect_stroke(
                card,
                12.0,
                egui::Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
            let logo_rect =
                egui::Rect::from_center_size(card.center_top() + Vec2::new(0.0, 48.0), Vec2::splat(58.0));
            icon::paint_flopr_logo(&fg, logo_rect, 1.0);
            fg.text(
                card.center_top() + Vec2::new(0.0, 92.0),
                egui::Align2::CENTER_TOP,
                format!("Opening {}", pending.label),
                egui::FontId::new(16.0, egui::FontFamily::Name("editor heading".into())),
                TEXT,
            );
            let bar = egui::Rect::from_center_size(
                card.center_top() + Vec2::new(0.0, 134.0),
                Vec2::new(220.0, 5.0),
            );
            fg.rect_filled(bar, 2.5, HEADER);
            let fill = egui::Rect::from_min_size(bar.min, Vec2::new(bar.width() * 0.68, bar.height()));
            fg.rect_filled(fill, 2.5, ACCENT);
            ui.ctx().request_repaint();
        } else if let Some(t) = self.project_fade_elapsed {
            let fade = (1.0 - t / 0.18).clamp(0.0, 1.0);
            fg.rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(12, 15, 22, (fade * 210.0) as u8),
            );
            ui.ctx().request_repaint();
        }
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        if self.show_project_settings {
            let (scenes, _, _, _, _) = self.collect_project_assets();
            draw_project_settings_window(
                ctx,
                &mut self.show_project_settings,
                &mut self.runtime,
                &scenes,
                &mut self.project_settings_state,
            );
        }
        if self.show_editor_settings {
            draw_editor_settings_window(ctx, &mut self.show_editor_settings, &mut self.settings);
        }
        if self.show_export_modal {
            draw_export_window(
                ctx,
                &mut self.show_export_modal,
                &mut self.runtime,
                &mut self.export_state,
            );
        }
        if self.show_new_scene_modal {
            let mut open = self.show_new_scene_modal;
            egui::Window::new("New Scene")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Scene Name:");
                        ui.text_edit_singleline(&mut self.new_scene_name);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("Create").fill(PRIMARY)).clicked() {
                            let name = self.new_scene_name.clone();
                            match self.create_and_load_scene(&name) {
                                Ok(()) => {
                                    self.show_new_scene_modal = false;
                                }
                                Err(err) => {
                                    self.runtime.world.log(LogLevel::Error, "editor", err);
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_new_scene_modal = false;
                        }
                    });
                });
            if !open {
                self.show_new_scene_modal = false;
            }
        }
        if self.show_save_as_modal {
            let mut open = self.show_save_as_modal;
            egui::Window::new("Save Scene As")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Scene Name:");
                        ui.text_edit_singleline(&mut self.save_as_scene_name);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("Save").fill(PRIMARY)).clicked() {
                            if let Some(root) = self.runtime.world.project_root.clone() {
                                let stem = sanitize_asset_stem(&self.save_as_scene_name);
                                let target = root.join("scenes").join(format!("{stem}.ron"));
                                match self.runtime.world.save_scene_file(Some(&target)) {
                                    Ok(saved) => {
                                        self.runtime.world.active_scene_path = Some(saved.clone());
                                        self.runtime.world.scene_name = stem;
                                        self.scene_dirty = false;
                                        self.show_save_as_modal = false;
                                        self.runtime.world.log(
                                            LogLevel::Info,
                                            "editor",
                                            format!("Saved {}", saved.display()),
                                        );
                                    }
                                    Err(err) => {
                                        self.runtime.world.log(
                                            LogLevel::Error,
                                            "editor",
                                            format!("Save failed: {err}"),
                                        );
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_save_as_modal = false;
                        }
                    });
                });
            if !open {
                self.show_save_as_modal = false;
            }
        }
        self.draw_sprite_editor_window(ctx, self.last_dt);
        self.draw_sfx_editor_window(ctx);
    }

    pub(crate) fn select_viewport(&mut self, tab: ViewportTab) {
        if self.viewport_tab != tab {
            self.viewport_tab = tab;
            self.dragging_entity = None;
            self.gizmo_drag = None;
            self.marquee_start = None;
            self.tile_rect_start = None;
            self.runtime.world.input.pressed_keys.clear();
            self.runtime.world.input.mouse_buttons.clear();
        }
    }

    fn play_state_changed(&mut self) {
        self.play_paused = false;
        self.accum_dt = 0.0;
        self.runtime.world.input.pressed_keys.clear();
        self.runtime.world.input.mouse_buttons.clear();
        self.select_viewport(if self.runtime.world.playing {
            ViewportTab::Game
        } else {
            ViewportTab::Scene
        });
    }

    pub(crate) fn delete_entity(&mut self, id: u64) {
        self.push_undo();
        let _ = self.runtime.world.despawn(id);
        self.selected_ids.remove(&id);
        if self.selected_id == Some(id) {
            self.selected_id = self.selected_ids.iter().next().copied();
        }
    }

    pub(crate) fn delete_selected(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        let ids: Vec<u64> = if !self.selected_ids.is_empty() {
            self.selected_ids.iter().copied().collect()
        } else if let Some(id) = self.selected_id {
            vec![id]
        } else {
            Vec::new()
        };
        if ids.is_empty() {
            return;
        }
        self.push_undo();
        for id in ids {
            let _ = self.runtime.world.despawn(id);
        }
        self.select_single(None);
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 7)),
            )
            .show(ui, |ui| {
                let playing = self.runtime.world.playing;
                let center_x = ui.max_rect().center().x;
                let show_wordmark = ui.available_width() >= 1050.0;
                let scene_path = self.runtime.world.project_config.as_ref().map_or_else(
                    || String::from("No project"),
                    |project| {
                        let scene = &self.runtime.world.scene_name;
                        if scene.is_empty() {
                            project.name.clone()
                        } else {
                            let dirty = if self.scene_dirty { " •" } else { "" };
                            format!("{}  /  {scene}{dirty}", project.name)
                        }
                    },
                );
                egui::Sides::new()
                    .height(29.0)
                    .shrink_right()
                    .truncate()
                    .show(
                        ui,
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (mark, _) =
                                ui.allocate_exact_size(Vec2::new(20.0, 20.0), egui::Sense::hover());
                            icon::paint_flopr_logo(ui.painter(), mark, 1.0);

                            if show_wordmark {
                                ui.label(heading("Flopr", 18.0));
                            }
                            ui.separator();
                            self.draw_editor_menus(ui, playing);
                            ui.separator();

                            if icon_button(ui, Icon::Save, "Save Scene · Ctrl+S", !playing, false)
                                .clicked()
                            {
                                self.save_current_scene();
                            }
                            if icon_button(
                                ui,
                                Icon::Undo,
                                "Undo · Ctrl+Z",
                                !playing && self.undo_history.can_undo(),
                                false,
                            )
                            .clicked()
                            {
                                self.undo();
                            }
                            if icon_button(
                                ui,
                                Icon::Redo,
                                "Redo · Ctrl+Shift+Z",
                                !playing && self.undo_history.can_redo(),
                                false,
                            )
                            .clicked()
                            {
                                self.redo();
                            }

                            ui.add_space((center_x - 71.0 - ui.cursor().min.x).max(6.0));
                            self.draw_play_controls(ui, playing);
                        },
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&scene_path).color(MUTED))
                                    .truncate(),
                            )
                            .on_hover_text(&scene_path);
                        },
                    );
            });
    }

    fn draw_editor_menus(&mut self, ui: &mut egui::Ui, playing: bool) {
        ui.add_enabled_ui(!playing, |ui| {
            let idle = &mut ui.visuals_mut().widgets.inactive;
            idle.weak_bg_fill = Color32::TRANSPARENT;
            idle.bg_stroke = egui::Stroke::NONE;
            ui.menu_button("File", |ui| {
                if ui.button("New Scene...").clicked() {
                    self.show_new_scene_modal = true;
                    ui.close();
                }
                ui.menu_button("Open Scene", |ui| {
                    let (scenes, _, _, _, _) = self.collect_project_assets();
                    if scenes.is_empty() {
                        ui.weak("No scenes");
                    }
                    for s in scenes {
                        if ui.button(&s).clicked() {
                            if let Some(root) = self.runtime.world.project_root.clone() {
                                if self.runtime.world.load_scene_file(root.join(&s)).is_ok() {
                                    self.runtime.scripts.reset_runtime();
                                    self.runtime
                                        .scripts
                                        .reload_if_changed(&mut self.runtime.world);
                                    self.undo_history.clear();
                                    self.scene_dirty = false;
                                    let first_id =
                                        self.runtime.world.list_entities().first().map(|e| e.id);
                                    self.select_single(first_id);
                                }
                            }
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("Save Scene (Ctrl+S)").clicked() {
                    self.save_current_scene();
                    ui.close();
                }
                if ui.button("Save Scene As...").clicked() {
                    self.show_save_as_modal = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Project Hub").clicked() {
                    self.hub.tab = hub::HubTab::Projects;
                    self.hub.refresh(&self.settings);
                    self.screen = AppScreen::Hub;
                    ui.close();
                }
                if ui.button("Quit").clicked() {
                    self.quit_requested = true;
                    ui.close();
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(self.undo_history.can_undo(), egui::Button::new("Undo"))
                    .clicked()
                {
                    self.undo();
                    ui.close();
                }
                if ui
                    .add_enabled(self.undo_history.can_redo(), egui::Button::new("Redo"))
                    .clicked()
                {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.selected_id.is_some() || !self.selected_ids.is_empty(),
                        egui::Button::new("Duplicate (Ctrl+D)"),
                    )
                    .clicked()
                {
                    self.duplicate_selected();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.selected_id.is_some() || !self.selected_ids.is_empty(),
                        egui::Button::new("Delete (Del)"),
                    )
                    .clicked()
                {
                    self.delete_selected();
                    ui.close();
                }
            });

            ui.menu_button("Project", |ui| {
                if ui.button("Project Settings...").clicked() {
                    self.show_project_settings = true;
                    ui.close();
                }
                if ui.button("Export Game...").clicked() {
                    self.show_export_modal = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("Open Project Folder").clicked() {
                    if let Some(ref root) = self.runtime.world.project_root {
                        open_in_file_manager(root);
                    }
                    ui.close();
                }
                if ui.button("Reload Project").clicked() {
                    if let Some(root) = self.runtime.world.project_root.clone() {
                        let _ = self.request_open_project(root);
                    }
                    ui.close();
                }
            });

            ui.menu_button("Tools", |ui| {
                if ui.button("Editor Settings...").clicked() {
                    self.show_editor_settings = true;
                    ui.close();
                }
                if ui.button("Sprite Editor").clicked() {
                    self.sprite_editor.open = !self.sprite_editor.open;
                    ui.close();
                }
                if ui.button("SFX Studio").clicked() {
                    self.sfx_editor.open = !self.sfx_editor.open;
                    ui.close();
                }
            });
        });
    }

    fn draw_play_controls(&mut self, ui: &mut egui::Ui, playing: bool) {
        let (icon, label) = match (playing, self.play_paused) {
            (false, _) => (Icon::Play, "Play"),
            (true, true) => (Icon::Play, "Resume"),
            (true, false) => (Icon::Pause, "Pause"),
        };
        let play = ui.add_sized(
            [81.0, 28.0],
            egui::Button::new((icon.atom(), heading(label, 14.0))).fill(PRIMARY),
        );
        if play.clicked() {
            play.surrender_focus();
            if playing {
                self.play_paused = !self.play_paused;
                self.accum_dt = 0.0;
                if self.play_paused {
                    self.runtime.audio.pause_music();
                } else {
                    self.runtime.audio.resume_music();
                }
            } else {
                if self.settings.auto_save_on_play && self.scene_dirty {
                    self.save_current_scene();
                }
                self.runtime.start_play();
                self.play_state_changed();
            }
            self.select_viewport(ViewportTab::Game);
        }

        if icon_button(ui, Icon::Stop, "Stop and return to Scene", playing, false).clicked() {
            self.runtime.stop_play();
            self.play_state_changed();
        }
        let step = icon_button(ui, Icon::Step, "Advance one frame and pause", true, false);
        if step.clicked() {
            step.surrender_focus();
            if !playing {
                self.runtime.start_play();
                self.play_state_changed();
            }
            self.select_viewport(ViewportTab::Game);
            self.play_paused = true;
            self.accum_dt = 0.0;
            self.runtime.step_one_frame(self.fixed_dt());
            self.runtime.audio.pause_music();
        }
    }

    fn draw_status(&self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(SHELL)
                    .inner_margin(egui::Margin::symmetric(11, 4)),
            )
            .show(ui, |ui| {
                egui::Sides::new().height(18.0).show(
                    ui,
                    |ui| {
                        let (mode, color) = match (self.runtime.world.playing, self.play_paused) {
                            (false, _) => ("Editing", MUTED),
                            (true, true) => ("Paused", ACCENT),
                            (true, false) => ("Playing", Color32::from_rgb(113, 214, 164)),
                        };
                        ui.label(RichText::new(mode).small().color(color));
                    },
                    |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} FPS", self.fps_smooth))
                                .small()
                                .color(MUTED),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Tick {}", self.runtime.world.tick))
                                .small()
                                .color(MUTED),
                        );
                        ui.separator();
                        if self.runtime.audio.is_available() {
                            ui.label(
                                RichText::new("Audio: OK")
                                    .small()
                                    .color(Color32::from_rgb(113, 214, 164)),
                            );
                        } else {
                            let tip = self
                                .runtime
                                .audio
                                .init_error()
                                .unwrap_or("Audio output unavailable");
                            ui.label(
                                RichText::new("No Audio")
                                    .small()
                                    .color(Color32::from_rgb(240, 150, 95)),
                            )
                            .on_hover_text(tip);
                        }
                        ui.separator();
                        ui.label(RichText::new("MCP").small().color(MUTED))
                            .on_hover_text(&self.ipc_addr);
                    },
                );
            });
    }

    fn draw_bottom_panel(&mut self, ui: &mut egui::Ui) {
        let dock = egui::Panel::bottom(if self.dock_open {
            "bottom_panel"
        } else {
            "bottom_tabs"
        })
        .show_separator_line(false)
        .frame(editor_panel());
        let dock = if self.dock_open {
            dock.resizable(true)
                .default_size(152.0)
                .size_range(118.0..=(ui.available_height() * 0.56).max(118.0))
        } else {
            dock.exact_size(48.0)
        };
        dock.show(ui, |ui| {
            let open = self.dock_open;
            let issues = self
                .runtime
                .world
                .logs
                .iter()
                .filter(|entry| entry.level != LogLevel::Info)
                .count();
            let console = if !open && issues > 0 {
                format!("Console ({issues})")
            } else {
                String::from("Console")
            };
            let (selected_tab, toggle) = egui::Sides::new().show(
                ui,
                |ui| {
                    let mut selected_tab = None;
                    for (tab, icon, label) in [
                        (BottomTab::Console, Icon::Console, console.as_str()),
                        (BottomTab::Assets, Icon::Folder, "Assets"),
                        (BottomTab::Profiler, Icon::Frame, "Profiler"),
                    ] {
                        if editor_tab(ui, open && self.bottom_tab == tab, Some(icon), label)
                            .clicked()
                        {
                            selected_tab = Some(tab);
                        }
                    }
                    selected_tab
                },
                |ui| {
                    let (disclosure, label) = if open {
                        (Icon::ChevronDown, "Collapse bottom panel")
                    } else {
                        (Icon::ChevronUp, "Expand bottom panel")
                    };
                    let toggle = icon_button(ui, disclosure, label, true, false).clicked();
                    if open
                        && self.bottom_tab == BottomTab::Console
                        && icon_button(ui, Icon::Trash, "Clear console", true, false).clicked()
                    {
                        self.runtime.world.clear_logs();
                    }
                    toggle
                },
            );
            if let Some(tab) = selected_tab {
                self.bottom_tab = tab;
                self.dock_open = true;
            } else if toggle {
                self.dock_open = !self.dock_open;
            }
            if !self.dock_open {
                return;
            }
            ui.separator();

            match self.bottom_tab {
                BottomTab::Console => self.draw_console(ui),
                BottomTab::Assets => self.draw_assets_panel(ui),
                BottomTab::Profiler => self.profiler.draw(ui, self.runtime.world.playing),
            }
        });
    }
}

impl ApplicationHandler for EditorApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            self.init_gpu(event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let consumed = if let Some(gpu) = self.gpu.as_mut() {
            let resp = gpu.egui_winit.on_window_event(&gpu.window, &event);
            resp.consumed
        } else {
            false
        };

        if let WindowEvent::KeyboardInput {
            event:
                KeyEvent {
                    physical_key: PhysicalKey::Code(code),
                    state,
                    text,
                    ..
                },
            ..
        } = &event
        {
            let game_has_input = self.runtime.world.playing
                && self.viewport_tab == ViewportTab::Game
                && !consumed;
            if game_has_input
                && *state == ElementState::Pressed
                && let Some(txt) = text
            {
                for ch in txt.chars() {
                    self.runtime.world.input.push_typed_char(ch);
                }
            }
            if let Some(key_name) = keycode_to_name(*code) {
                let down = *state == ElementState::Pressed;
                if !down || game_has_input {
                    self.runtime.world.input.set_key_down(key_name, down);
                }
            }
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.runtime.world.input.pressed_keys.clear();
                self.runtime.world.input.mouse_buttons.clear();
                self.dragging_entity = None;
                self.gizmo_drag = None;
                self.marquee_start = None;
                self.tile_rect_start = None;
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.surface_config.width = new_size.width;
                        gpu.surface_config.height = new_size.height;
                        gpu.surface.configure(&gpu.device, &gpu.surface_config);
                    }
                }
            }
            WindowEvent::HoveredFile(_) => {
                if self.screen == AppScreen::Editor {
                    self.hovered_drop_files = true;
                }
            }
            WindowEvent::HoveredFileCancelled => {
                self.hovered_drop_files = false;
            }
            WindowEvent::DroppedFile(path) => {
                self.hovered_drop_files = false;
                if self.screen == AppScreen::Editor {
                    self.import_asset_files(&[path]);
                    self.bottom_tab = BottomTab::Assets;
                    self.dock_open = true;
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
                if self.quit_requested {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.process_ipc();
        if self.quit_requested {
            event_loop.exit();
            return;
        }
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn keycode_to_name(code: KeyCode) -> Option<&'static str> {
    match code {
        KeyCode::KeyA => Some("a"),
        KeyCode::KeyB => Some("b"),
        KeyCode::KeyC => Some("c"),
        KeyCode::KeyD => Some("d"),
        KeyCode::KeyE => Some("e"),
        KeyCode::KeyF => Some("f"),
        KeyCode::KeyG => Some("g"),
        KeyCode::KeyH => Some("h"),
        KeyCode::KeyI => Some("i"),
        KeyCode::KeyJ => Some("j"),
        KeyCode::KeyK => Some("k"),
        KeyCode::KeyL => Some("l"),
        KeyCode::KeyM => Some("m"),
        KeyCode::KeyN => Some("n"),
        KeyCode::KeyO => Some("o"),
        KeyCode::KeyP => Some("p"),
        KeyCode::KeyQ => Some("q"),
        KeyCode::KeyR => Some("r"),
        KeyCode::KeyS => Some("s"),
        KeyCode::KeyT => Some("t"),
        KeyCode::KeyU => Some("u"),
        KeyCode::KeyV => Some("v"),
        KeyCode::KeyW => Some("w"),
        KeyCode::KeyX => Some("x"),
        KeyCode::KeyY => Some("y"),
        KeyCode::KeyZ => Some("z"),
        KeyCode::Digit0 => Some("0"),
        KeyCode::Digit1 => Some("1"),
        KeyCode::Digit2 => Some("2"),
        KeyCode::Digit3 => Some("3"),
        KeyCode::Digit4 => Some("4"),
        KeyCode::Digit5 => Some("5"),
        KeyCode::Digit6 => Some("6"),
        KeyCode::Digit7 => Some("7"),
        KeyCode::Digit8 => Some("8"),
        KeyCode::Digit9 => Some("9"),
        KeyCode::Space => Some("space"),
        KeyCode::ArrowUp => Some("up"),
        KeyCode::ArrowDown => Some("down"),
        KeyCode::ArrowLeft => Some("left"),
        KeyCode::ArrowRight => Some("right"),
        KeyCode::ShiftLeft => Some("lshift"),
        KeyCode::ShiftRight => Some("rshift"),
        KeyCode::ControlLeft => Some("lctrl"),
        KeyCode::ControlRight => Some("rctrl"),
        KeyCode::AltLeft => Some("lalt"),
        KeyCode::AltRight => Some("ralt"),
        KeyCode::Enter => Some("enter"),
        KeyCode::Escape => Some("escape"),
        KeyCode::Tab => Some("tab"),
        KeyCode::Backspace => Some("backspace"),
        KeyCode::Delete => Some("delete"),
        KeyCode::Insert => Some("insert"),
        KeyCode::Home => Some("home"),
        KeyCode::End => Some("end"),
        KeyCode::PageUp => Some("page_up"),
        KeyCode::PageDown => Some("page_down"),
        KeyCode::CapsLock => Some("caps_lock"),
        KeyCode::Minus => Some("minus"),
        KeyCode::Equal => Some("equal"),
        KeyCode::BracketLeft => Some("lbracket"),
        KeyCode::BracketRight => Some("rbracket"),
        KeyCode::Backslash => Some("backslash"),
        KeyCode::Semicolon => Some("semicolon"),
        KeyCode::Quote => Some("quote"),
        KeyCode::Comma => Some("comma"),
        KeyCode::Period => Some("period"),
        KeyCode::Slash => Some("slash"),
        KeyCode::Backquote => Some("grave"),
        KeyCode::F1 => Some("f1"),
        KeyCode::F2 => Some("f2"),
        KeyCode::F3 => Some("f3"),
        KeyCode::F4 => Some("f4"),
        KeyCode::F5 => Some("f5"),
        KeyCode::F6 => Some("f6"),
        KeyCode::F7 => Some("f7"),
        KeyCode::F8 => Some("f8"),
        KeyCode::F9 => Some("f9"),
        KeyCode::F10 => Some("f10"),
        KeyCode::F11 => Some("f11"),
        KeyCode::F12 => Some("f12"),
        KeyCode::Numpad0 => Some("num0"),
        KeyCode::Numpad1 => Some("num1"),
        KeyCode::Numpad2 => Some("num2"),
        KeyCode::Numpad3 => Some("num3"),
        KeyCode::Numpad4 => Some("num4"),
        KeyCode::Numpad5 => Some("num5"),
        KeyCode::Numpad6 => Some("num6"),
        KeyCode::Numpad7 => Some("num7"),
        KeyCode::Numpad8 => Some("num8"),
        KeyCode::Numpad9 => Some("num9"),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn editor_pad_index_for(ids: &mut Vec<gilrs::GamepadId>, id: gilrs::GamepadId) -> usize {
    if let Some(idx) = ids.iter().position(|&x| x == id) {
        idx
    } else {
        ids.push(id);
        ids.len() - 1
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_editor_gamepad(
    gilrs: &mut gilrs::Gilrs,
    gamepad_ids: &mut Vec<gilrs::GamepadId>,
    input: &mut flopr_core::InputState,
) {
    while let Some(gilrs::Event { id, event, .. }) = gilrs.next_event() {
        let pad_idx = editor_pad_index_for(gamepad_ids, id);
        match event {
            gilrs::EventType::ButtonPressed(btn, _) => {
                if let Some(name) = editor_gilrs_button_name(btn) {
                    input.set_gamepad_button_for(pad_idx, name, true);
                }
            }
            gilrs::EventType::ButtonReleased(btn, _) => {
                if let Some(name) = editor_gilrs_button_name(btn) {
                    input.set_gamepad_button_for(pad_idx, name, false);
                }
            }
            gilrs::EventType::AxisChanged(axis, val, _) => {
                let name = match axis {
                    gilrs::Axis::LeftStickX => Some("left_x"),
                    gilrs::Axis::LeftStickY => Some("left_y"),
                    gilrs::Axis::RightStickX => Some("right_x"),
                    gilrs::Axis::RightStickY => Some("right_y"),
                    gilrs::Axis::LeftZ => Some("left_trigger"),
                    gilrs::Axis::RightZ => Some("right_trigger"),
                    _ => None,
                };
                if let Some(ax) = name {
                    input.set_gamepad_axis_for(pad_idx, ax, val);
                }
            }
            _ => {}
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn editor_gilrs_button_name(btn: gilrs::Button) -> Option<&'static str> {
    match btn {
        gilrs::Button::South => Some("gamepad_south"),
        gilrs::Button::East => Some("gamepad_east"),
        gilrs::Button::West => Some("gamepad_west"),
        gilrs::Button::North => Some("gamepad_north"),
        gilrs::Button::DPadUp => Some("gamepad_dpad_up"),
        gilrs::Button::DPadDown => Some("gamepad_dpad_down"),
        gilrs::Button::DPadLeft => Some("gamepad_dpad_left"),
        gilrs::Button::DPadRight => Some("gamepad_dpad_right"),
        gilrs::Button::LeftTrigger => Some("gamepad_lb"),
        gilrs::Button::RightTrigger => Some("gamepad_rb"),
        gilrs::Button::Start => Some("gamepad_start"),
        gilrs::Button::Select => Some("gamepad_select"),
        _ => None,
    }
}

fn spawn_ipc_server(addr: String, tx: Sender<PendingIpc>) {
    std::thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(&addr) else {
            return;
        };
        for stream in listener.incoming().flatten() {
            let tx_clone = tx.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                });
                let mut writer = stream;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if let Ok(req) = serde_json::from_str::<IpcRequest>(trimmed) {
                            let (reply_tx, reply_rx) = mpsc::channel();
                            if tx_clone
                                .send(PendingIpc {
                                    req,
                                    reply: reply_tx,
                                })
                                .is_ok()
                            {
                                if let Ok(resp) = reply_rx.recv() {
                                    if let Ok(encoded) = serde_json::to_string(&resp) {
                                        let _ = writeln!(writer, "{encoded}");
                                        let _ = writer.flush();
                                    }
                                }
                            }
                        }
                    }
                    line.clear();
                }
            });
        }
    });
}

fn project_preview(gpu: &mut GpuState, path: &std::path::Path) -> Option<egui::ColorImage> {
    let mut world = EngineWorld::new();
    world.open_project(path).ok()?;
    let [width, height] = [640, 360];
    world.viewport_size = [width, height];
    let png = gpu
        .scene_renderer
        .render_to_png(
            &gpu.device,
            &gpu.queue,
            &world,
            width,
            height,
            RenderOptions::default(),
        )
        .ok()?;
    let rgba = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let first_pixel = *rgba.get_pixel(0, 0);
    if rgba.pixels().all(|pixel| *pixel == first_pixel) {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    ))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut project_path: Option<PathBuf> = None;
    let mut ipc_addr = String::from("127.0.0.1:7744");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--project" if i + 1 < args.len() => {
                project_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--ipc" if i + 1 < args.len() => {
                ipc_addr = args[i + 1].clone();
                i += 2;
            }
            _ => i += 1,
        }
    }

    let (ipc_tx, ipc_rx) = mpsc::channel();
    spawn_ipc_server(ipc_addr.clone(), ipc_tx);

    let mut app = EditorApp::new(project_path, ipc_addr, ipc_rx);
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let _ = event_loop.run_app(&mut app);
}
