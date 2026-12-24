//! `egui` / `winit` desktop IDE hosting 2D/3D viewports, inspectors, asset editors, undo history, and embedded MCP live sync.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod add_object;
mod ai_activity;
mod assets;
mod command_palette;
mod config;
mod console;
mod cursor_capture;
mod editor3d;
mod glass;
mod glass_gpu;
mod hierarchy;
mod hub;
mod icon;
mod inspector;
mod loading;
mod loading_ui;
mod locale;
mod profiler;
mod project_files;
mod project_plugins;
mod script_editor;
mod selection;
mod settings_ui;
mod sfx_editor;
mod sprite_editor;
mod studio;
mod templates;
mod theme;
mod timeline;
mod theme_widgets;
mod undo;
#[cfg(windows)]
mod updates;
mod viewport;

use crate::locale::{Language, tr};
use ai_activity::{AiActivityState, AiOfferAction, AiOfferSource, ExternalSyncAction};
use assets::sanitize_asset_stem;
use config::{EditorSettings, UiThemeStyle, normalize_path, open_in_file_manager, path_dedup_key};
use console::LogFilter;
use egui::{Color32, RichText, TextureId, Vec2};
use flopr_core::{Camera, EngineWorld, EntityData, LogLevel, SceneData, ViewMode};
use flopr_mcp::{EngineRuntime, IpcRequest, IpcResponse};
use flopr_render::{
    EditorCameraOverride, OffscreenTarget, RenderOptions, SceneRenderer, VideoCaptureTarget,
};
use hub::{HubAction, HubState};
use icon::{Icon, icon_button};
use loading::{HubPreviewPipeline, ProjectOpenStage, ProjectOpenTask, find_first_sequence_path};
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
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

pub(crate) use theme::{
    ACCENT, BORDER, DANGER, HEADER, MUTED, PRIMARY, SELECTED, SHELL, SUCCESS, TEXT, heading,
};

fn configure_editor_style(ctx: &egui::Context) {
    theme::configure_editor_style(ctx);
}

pub(crate) fn editor_panel() -> egui::Frame {
    theme::dock_panel_frame()
}

pub(crate) fn editor_tab(
    ui: &mut egui::Ui,
    active: bool,
    icon: Option<Icon>,
    label: &str,
) -> egui::Response {
    theme::draw_tactile_tab(ui, active, icon, label)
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
    Timeline,
    AiActivity,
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
    viewport_generation: u64,
    preview_capture: Option<VideoCaptureTarget>,
    studio_capture: Option<VideoCaptureTarget>,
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

pub(crate) struct EditorApp {
    pub(crate) runtime: EngineRuntime,
    gpu: Option<GpuState>,
    ipc_rx: Receiver<PendingIpc>,
    ipc_addr: String,
    screen: AppScreen,
    settings: EditorSettings,
    #[cfg(windows)]
    updates: updates::Updates,
    hub: HubState,
    hub_previews: HubPreviewPipeline,
    window_revealed: bool,
    startup_intro_elapsed: Option<f32>,
    intro_revealed_content: bool,
    displayed_language: Language,
    lang_transition: Option<theme::LangTransition>,
    pending_project_open: Option<ProjectOpenTask>,
    project_fade_elapsed: Option<f32>,
    scene_dirty: bool,
    show_project_settings: bool,
    plugin_browser: Option<project_plugins::PluginBrowser>,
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
    pub(crate) editor_3d: editor3d::Editor3DState,
    pub(crate) bottom_tab: BottomTab,
    pub(crate) profiler: profiler::ProfilerState,
    pub(crate) ai_activity: AiActivityState,
    pub(crate) add_object: add_object::AddObjectState,
    pub(crate) command_palette: command_palette::CommandPaletteState,
    last_experience_mode: Option<config::ExperienceMode>,
    last_theme_sig: Option<(UiThemeStyle, [u8; 3], bool)>,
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
    pub(crate) timeline: timeline::TimelineEditorState,
    pub(crate) pending_video_export: Option<flopr_video::VideoExportConfig>,
    last_frame: Instant,
    last_dt: f32,
    accum_dt: f32,
    fps_smooth: f32,
    pub(crate) viewport_size: [u32; 2],
    pub(crate) cursor_capture: cursor_capture::EditorCursorCapture,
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
        if screen == AppScreen::Editor {
            let proj_name = runtime
                .world
                .project_config
                .as_ref()
                .map(|c| c.name.as_str());
            let _ = flopr_mcp::registry::update_editor_project(
                std::process::id(),
                &ipc_addr,
                runtime.world.project_root.as_deref(),
                proj_name,
            );
        }
        let show_grid = settings.default_show_grid;
        let show_colliders = settings.default_show_colliders;
        let snap_enabled = settings.default_snap;
        let snap_size = settings.default_snap_size;
        let startup_intro_elapsed = settings.startup_animation.then_some(0.0);
        let displayed_language = settings.language;
        #[cfg(windows)]
        let updates = updates::Updates::new(settings.check_updates);
        Self {
            runtime,
            gpu: None,
            ipc_rx,
            ipc_addr,
            screen,
            settings,
            #[cfg(windows)]
            updates,
            hub,
            hub_previews: HubPreviewPipeline::new(),
            window_revealed: false,
            startup_intro_elapsed,
            intro_revealed_content: false,
            displayed_language,
            lang_transition: None,
            pending_project_open: None,
            project_fade_elapsed: None,
            scene_dirty: false,
            show_project_settings: false,
            plugin_browser: None,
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
            editor_3d: editor3d::Editor3DState::default(),
            bottom_tab: BottomTab::Console,
            profiler: profiler::ProfilerState::default(),
            ai_activity: AiActivityState::default(),
            add_object: add_object::AddObjectState::default(),
            command_palette: command_palette::CommandPaletteState::default(),
            last_experience_mode: None,
            last_theme_sig: None,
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
            timeline: timeline::TimelineEditorState::default(),
            pending_video_export: None,
            last_frame: Instant::now(),
            last_dt: 1.0 / 60.0,
            accum_dt: 0.0,
            fps_smooth: 60.0,
            viewport_size: [800, 500],
            cursor_capture: cursor_capture::EditorCursorCapture::default(),
        }
    }

    fn has_modal_open(&self) -> bool {
        self.show_project_settings
            || self.plugin_browser.is_some()
            || self.show_editor_settings
            || self.show_export_modal
            || self.show_new_scene_modal
            || self.show_save_as_modal
            || self.sprite_editor.open
            || self.sfx_editor.open
            || self.add_object.open
            || self.command_palette.open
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
            self.hub_previews.cancel_gpu_work();
            if let Some(gpu) = &self.gpu {
                theme::reset_motion(
                    &gpu.egui_ctx,
                    egui::Id::unique("flopr_open_progress"),
                    0.08,
                );
            }
            self.pending_project_open = Some(ProjectOpenTask::start(path, label));
            Ok(())
        } else {
            self.open_project_into_editor(path)
        }
    }

    fn open_project_into_editor(&mut self, path: PathBuf) -> Result<(), String> {
        self.hub_previews.cancel_gpu_work();
        self.timeline.exit_preview(&mut self.runtime.world);
        self.runtime.stop_play();
        self.runtime.audio.clear_cache();
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.scene_renderer.clear_all_caches();
            gpu.preview_capture = None;
        }
        self.runtime.open_project(&path)?;
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.scene_renderer
                .warmup_world_textures(&gpu.device, &gpu.queue, &self.runtime.world);
        }
        let first_seq = find_first_sequence_path(&path);
        self.finish_entering_loaded_project(&path, first_seq);
        Ok(())
    }

    fn sync_instance_registry(&self) {
        let (root, name) = if self.screen == AppScreen::Editor {
            (
                self.runtime.world.project_root.as_deref(),
                self.runtime
                    .world
                    .project_config
                    .as_ref()
                    .map(|c| c.name.as_str()),
            )
        } else {
            (None, None)
        };
        let _ = flopr_mcp::registry::update_editor_project(
            std::process::id(),
            &self.ipc_addr,
            root,
            name,
        );
    }

    fn finish_entering_loaded_project(
        &mut self,
        root: &std::path::Path,
        first_sequence: Option<PathBuf>,
    ) {
        let name = self
            .runtime
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| String::from("FloprGame"));
        self.settings.record_recent(name, root);
        self.hub.refresh(&self.settings);
        self.ai_activity.mark_project_opened(root);
        let proj_name = self
            .runtime
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.as_str());
        let _ = flopr_mcp::registry::update_editor_project(
            std::process::id(),
            &self.ipc_addr,
            Some(root),
            proj_name,
        );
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
        self.plugin_browser = None;
        self.hierarchy_filter.clear();
        self.timeline = timeline::TimelineEditorState::default();
        if let Some(first_seq) = first_sequence {
            self.timeline
                .load_sequence_from_path(&mut self.runtime.world, first_seq);
        }
        let first_id = self.runtime.world.list_entities().first().map(|e| e.id);
        self.select_single(first_id);
        self.viewport_tab = ViewportTab::Scene;
        self.scene_tool = SceneTool::Move;
        self.cam_2d_center = [0.0, 0.0];
        self.cam_2d_zoom = 1.0;
        self.screen = AppScreen::Editor;
    }

    fn step_pending_project_open(&mut self, dt: f32) {
        let Some(mut task) = self.pending_project_open.take() else {
            return;
        };
        let prev_stage = std::mem::replace(
            &mut task.stage,
            ProjectOpenStage::Finalize {
                first_sequence: None,
            },
        );
        match prev_stage {
            ProjectOpenStage::LoadingWorld(rx) => match rx.try_recv() {
                Ok(Ok(payload)) => {
                    self.hub_previews.cancel_gpu_work();
                    self.timeline.exit_preview(&mut self.runtime.world);
                    self.runtime.stop_play();
                    self.runtime.audio.clear_cache();
                    if let Some(gpu) = self.gpu.as_mut() {
                        gpu.scene_renderer.clear_all_caches();
                        gpu.preview_capture = None;
                    }
                    self.runtime.world = *payload.world;
                    self.runtime.editor_snapshot = None;
                    task.stage = ProjectOpenStage::CompileScripts {
                        first_sequence: payload.first_sequence,
                    };
                    task.progress = 0.48;
                    self.pending_project_open = Some(task);
                }
                Ok(Err(err)) => {
                    if self.screen == AppScreen::Hub {
                        self.hub.status_error = Some(err);
                    } else {
                        self.runtime.world.log(LogLevel::Error, "editor", err);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let err = String::from("Project loader stopped unexpectedly");
                    if self.screen == AppScreen::Hub {
                        self.hub.status_error = Some(err);
                    } else {
                        self.runtime.world.log(LogLevel::Error, "editor", err);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    task.progress = (task.progress + dt * 0.40).min(0.38);
                    task.stage = ProjectOpenStage::LoadingWorld(rx);
                    self.pending_project_open = Some(task);
                }
            },
            ProjectOpenStage::CompileScripts { first_sequence } => {
                self.runtime.scripts.invalidate_all();
                self.runtime
                    .scripts
                    .reload_if_changed(&mut self.runtime.world);
                task.stage = ProjectOpenStage::Warmup2D { first_sequence };
                task.progress = 0.68;
                self.pending_project_open = Some(task);
            }
            ProjectOpenStage::Warmup2D { first_sequence } => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.scene_renderer.warmup_world_2d_and_ui(
                        &gpu.device,
                        &gpu.queue,
                        &self.runtime.world,
                    );
                }
                let has_3d = self.runtime.world.view_mode == ViewMode::Mode3D
                    || self
                        .runtime
                        .world
                        .ecs
                        .query::<&flopr_core::Mesh3D>()
                        .iter()
                        .next()
                        .is_some();
                if has_3d {
                    task.stage = ProjectOpenStage::Warmup3D { first_sequence };
                    task.progress = 0.84;
                } else {
                    task.stage = ProjectOpenStage::Finalize { first_sequence };
                    task.progress = 0.96;
                }
                self.pending_project_open = Some(task);
            }
            ProjectOpenStage::Warmup3D { first_sequence } => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.scene_renderer.warmup_world_3d(
                        &gpu.device,
                        &gpu.queue,
                        &self.runtime.world,
                    );
                }
                task.stage = ProjectOpenStage::Finalize { first_sequence };
                task.progress = 0.96;
                self.pending_project_open = Some(task);
            }
            ProjectOpenStage::Finalize { first_sequence } => {
                let path = task.path;
                self.finish_entering_loaded_project(&path, first_sequence);
                self.project_fade_elapsed = Some(0.0);
            }
        }
    }

    fn enter_loaded_mcp_project(&mut self) {
        let Some(root) = self.runtime.world.project_root.clone() else {
            return;
        };
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.scene_renderer
                .warmup_world_textures(&gpu.device, &gpu.queue, &self.runtime.world);
            gpu.preview_capture = None;
        }
        let first_seq = find_first_sequence_path(&root);
        self.finish_entering_loaded_project(&root, first_seq);
        if self.settings.startup_animation {
            self.project_fade_elapsed = Some(0.0);
        }
    }

    fn reload_active_scene_from_disk(&mut self) {
        let target = self.runtime.world.active_scene_path.clone().or_else(|| {
            let root = self.runtime.world.project_root.as_ref()?;
            let cfg = self.runtime.world.project_config.as_ref()?;
            Some(root.join(&cfg.start_scene))
        });
        let Some(scene_path) = target else {
            return;
        };
        if self.runtime.world.load_scene_file(&scene_path).is_ok() {
            self.runtime.scripts.reset_runtime();
            self.runtime
                .scripts
                .reload_if_changed(&mut self.runtime.world);
            self.undo_history.clear();
            self.scene_dirty = false;
            self.ai_activity.pending_external_reload = false;
            if let Some(sel) = self.selected_id
                && self.runtime.world.get_entity_data(sel).is_none()
            {
                let first_id = self.runtime.world.list_entities().first().map(|e| e.id);
                self.select_single(first_id);
            }
        }
    }

    fn apply_external_mcp_sync(&mut self, actions: Vec<ExternalSyncAction>) {
        for action in actions {
            match action {
                ExternalSyncAction::ReloadProjectConfig => {
                    if let Some(root) = self.runtime.world.project_root.clone()
                        && let Ok(cfg) = EngineWorld::peek_project_config_dir(&root)
                    {
                        self.runtime.world.gravity = cfg.gravity;
                        self.runtime.world.input_map = cfg.input_map.clone();
                        self.runtime.world.fullscreen = cfg.fullscreen;
                        self.runtime.world.vsync = cfg.vsync;
                        self.runtime.world.project_config = Some(cfg);
                    }
                }
                ExternalSyncAction::ReloadScripts => {
                    self.runtime.scripts.invalidate_all();
                    self.runtime
                        .scripts
                        .reload_if_changed(&mut self.runtime.world);
                }
                ExternalSyncAction::InvalidateTexture(rel) => {
                    if let Some(root) = &self.runtime.world.project_root {
                        self.egui_textures.remove(&root.join(&rel));
                    }
                    if !self.pending_texture_invalidations.contains(&rel) {
                        self.pending_texture_invalidations.push(rel);
                    }
                }
                ExternalSyncAction::ClearAudioCache => {
                    self.runtime.audio.clear_cache();
                }
                ExternalSyncAction::ReloadScene => {
                    if !self.runtime.world.playing && !self.scene_dirty {
                        self.reload_active_scene_from_disk();
                    } else {
                        self.ai_activity.pending_external_reload = true;
                    }
                }
            }
        }
    }

    fn create_and_open_project(
        &mut self,
        dir: PathBuf,
        name: String,
        template: templates::ProjectTemplate,
    ) -> Result<(), String> {
        let created = templates::create_project_from_template(&dir, &name, template)?;
        self.request_open_project(created)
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
            self.retain_live_selection();
            self.scene_dirty = true;
        }
    }

    fn redo(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        if self.undo_history.redo(&mut self.runtime.world) {
            self.runtime.scripts.reset_runtime();
            self.retain_live_selection();
            self.scene_dirty = true;
        }
    }

    fn save_current_scene(&mut self) {
        self.timeline.exit_preview(&mut self.runtime.world);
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
        let roots = self.selected_roots();
        if roots.is_empty() {
            return;
        }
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
            .with_decorations(false)
            .with_min_inner_size(winit::dpi::LogicalSize::new(880.0, 560.0))
            .with_inner_size(winit::dpi::LogicalSize::new(1380.0, 800.0))
            .with_window_icon(icon::build_window_icon())
            .with_visible(false);
        let window = Arc::new(event_loop.create_window(attrs).unwrap());
        theme::configure_frameless_window_win32(&window);
        if let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) {
            let m_pos = monitor.position();
            let m_size = monitor.size();
            let w_size = window.outer_size();
            let x = m_pos.x + ((m_size.width as i32 - w_size.width as i32) / 2).max(0);
            let y = m_pos.y + ((m_size.height as i32 - w_size.height as i32) / 2).max(0);
            window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        }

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

        let mut scene_renderer =
            SceneRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        if self.screen == AppScreen::Editor {
            scene_renderer.warmup_world_textures(&device, &queue, &self.runtime.world);
        }
        let viewport_target = scene_renderer.create_offscreen_target(
            &device,
            self.viewport_size[0],
            self.viewport_size[1],
        );
        // INVARIANT: Register `unorm_view` (Rgba8Unorm), never `.view` (Rgba8UnormSrgb), so `egui-wgpu`
        // does not apply a second gamma curve on top of the already sRGB-encoded offscreen target.
        let viewport_tex_id = egui_renderer.register_native_texture(
            &device,
            &viewport_target.unorm_view,
            wgpu::FilterMode::Linear,
        );
        glass_gpu::register_resources(&mut egui_renderer, &device, surface_format);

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
            viewport_generation: 1,
            preview_capture: None,
            studio_capture: None,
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
            let started = Instant::now();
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
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let proj_root = self.runtime.world.project_root.clone();
            let proj_name = self
                .runtime
                .world
                .project_config
                .as_ref()
                .map(|c| c.name.clone());
            let scene_name = (!self.runtime.world.scene_name.is_empty())
                .then(|| self.runtime.world.scene_name.clone());
            self.ai_activity.record_live_tool(
                &pending.req.tool,
                &pending.req.args,
                &resp,
                elapsed_ms,
                proj_root.as_deref(),
                proj_name.as_deref(),
                scene_name.as_deref(),
            );
            if matches!(
                pending.req.tool.as_str(),
                "generate_pixel_sprite" | "generate_art"
            ) && resp.ok
                && let Some(rel) = pending.req.args.get("path").and_then(|v| v.as_str())
                && let Some(root) = &self.runtime.world.project_root
            {
                self.egui_textures.remove(&root.join(rel));
                let rel_owned = rel.to_string();
                if !self.pending_texture_invalidations.contains(&rel_owned) {
                    self.pending_texture_invalidations.push(rel_owned);
                }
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
                    self.plugin_browser = None;
                    self.hierarchy_filter.clear();
        self.timeline = timeline::TimelineEditorState::default();
        if let Some(seq_dir) = self.runtime.world.project_root.as_ref().map(|r| r.join("sequences"))
            && let Ok(entries) = std::fs::read_dir(seq_dir)
        {
            let mut seq_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("ron"))
                .collect();
            seq_files.sort();
            if let Some(first_seq) = seq_files.into_iter().next() {
                self.timeline
                    .load_sequence_from_path(&mut self.runtime.world, first_seq);
            }
        }
                    if self.screen == AppScreen::Editor {
                        let first_id = self.runtime.world.list_entities().first().map(|e| e.id);
                        self.select_single(first_id);
                        let key = path_dedup_key(&root);
                        let known = self
                            .settings
                            .discover_projects()
                            .iter()
                            .any(|p| path_dedup_key(&p.path) == key);
                        if !known {
                            self.ai_activity.queue_add_recent_toast(root, name);
                        }
                        self.sync_instance_registry();
                    }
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
        let sync_actions = self.ai_activity.poll_external_sessions(
            self.runtime.world.project_root.as_deref(),
            self.screen == AppScreen::Editor,
            false,
        );
        if !sync_actions.is_empty() {
            self.apply_external_mcp_sync(sync_actions);
        }

        let dt = if !self.window_revealed {
            0.0
        } else {
            let now = Instant::now();
            let d = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.1);
            self.last_frame = now;
            self.last_dt = d;
            let inst_fps = 1.0 / d;
            self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;
            d
        };

        if let Some(t) = self.startup_intro_elapsed.as_mut() {
            *t += dt;
            if *t >= loading_ui::STARTUP_REVEAL_AT
                && !self.intro_revealed_content
                && let Some(gpu) = &self.gpu
            {
                self.intro_revealed_content = true;
                theme::reset_motion(&gpu.egui_ctx, egui::Id::unique("hub_tab_enter"), 0.0);
            }
            if *t >= loading_ui::STARTUP_INTRO_DURATION {
                self.startup_intro_elapsed = None;
            }
        }
        if let Some(t) = self.project_fade_elapsed.as_mut() {
            *t += dt;
            if *t >= 0.18 {
                self.project_fade_elapsed = None;
            }
        }

        let target_lang = self.settings.language;
        if let Some(mut tr) = self.lang_transition {
            if tr.target != target_lang {
                if !tr.swapped && target_lang == self.displayed_language {
                    self.lang_transition = None;
                } else {
                    tr.target = target_lang;
                    if tr.swapped {
                        tr.elapsed = 0.0;
                        tr.swapped = false;
                    }
                    self.lang_transition = Some(tr);
                }
            }
        } else if target_lang != self.displayed_language {
            if self.settings.playful_motion {
                self.lang_transition = Some(theme::LangTransition {
                    target: target_lang,
                    elapsed: 0.0,
                    swapped: false,
                });
            } else {
                self.displayed_language = target_lang;
            }
        }
        if let Some(tr) = self.lang_transition.as_mut() {
            tr.elapsed += dt;
            if tr.elapsed >= theme::LANG_SWAP_AT && !tr.swapped {
                self.displayed_language = tr.target;
                tr.swapped = true;
            }
            if tr.elapsed >= theme::LANG_TOTAL_DUR {
                self.lang_transition = None;
            }
        }

        self.step_pending_project_open(dt);

        if self.screen == AppScreen::Editor && !self.runtime.world.playing {
            self.timeline.tick_playback(&mut self.runtime.world, dt);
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
        if self.screen == AppScreen::Editor && self.runtime.world.playing {
            let win_cmds = self.runtime.world.take_window_commands();
            self.cursor_capture.apply_window_commands(win_cmds);
        }

        locale::set_language(self.displayed_language);
        let desired_title = match self.screen {
            AppScreen::Hub => format!("Flopr — {}", tr("Project Hub")),
            AppScreen::Editor => {
                let proj = self
                    .runtime
                    .world
                    .project_config
                    .as_ref()
                    .map_or(tr("No Project"), |c| c.name.as_str());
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

        if let Some(cfg) = self.pending_video_export.take() {
            self.timeline.exit_preview(&mut self.runtime.world);
            match flopr_video::export_sequence_video_with_renderer(
                &gpu.device,
                &gpu.queue,
                &mut gpu.scene_renderer,
                &mut self.runtime.world,
                &self.timeline.sequence,
                &cfg,
                |_, _| {},
            ) {
                Ok(rep) => {
                    let msg = format!(
                        "Exported {} frames ({}x{} {}) in {}ms -> {}",
                        rep.frames,
                        rep.width,
                        rep.height,
                        rep.format.as_str(),
                        rep.elapsed_ms,
                        rep.output_path.display()
                    );
                    self.timeline.export_modal.last_report = Some(msg.clone());
                    self.runtime.world.log(LogLevel::Info, "video", msg);
                }
                Err(err) => {
                    let msg = err.to_string();
                    self.timeline.export_modal.last_error = Some(msg.clone());
                    self.runtime.world.log(LogLevel::Error, "video", msg);
                }
            }
        }

        if desired_title != self.last_window_title {
            gpu.window.set_title(&desired_title);
            self.last_window_title = desired_title;
        }
        let theme_sig = (
            self.settings.ui_theme,
            self.settings.resolved_accent(),
            self.settings.playful_motion,
        );
        if self.last_theme_sig != Some(theme_sig) {
            theme::sync_editor_style(&gpu.egui_ctx, &self.settings);
            self.last_theme_sig = Some(theme_sig);
        }
        gpu.egui_ctx
            .set_zoom_factor(self.settings.ui_scale.clamp(0.85, 1.5));

        if self.screen == AppScreen::Hub && self.pending_project_open.is_none() {
            if let Some(req) = self.hub.studio.pending_model_preview.take()
                && let Some(image) = render_studio_model_preview(&mut gpu, &req)
            {
                self.hub.studio.model3d.finish_preview(&gpu.egui_ctx, image);
            }
            self.hub_previews.tick(
                &gpu.device,
                &gpu.queue,
                &mut gpu.scene_renderer,
                &mut gpu.preview_capture,
                &gpu.egui_ctx,
                &mut self.hub,
            );
            if self.hub_previews.is_busy() {
                gpu.egui_ctx.request_repaint();
            }
        }

        let raw_input = gpu.egui_winit.take_egui_input(&gpu.window);
        let mut close_clicked = false;
        let mut full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            close_clicked = self.draw_ui(ui, gpu.viewport_tex_id, &gpu.window, &self.last_window_title.clone());
            #[cfg(windows)]
            self.updates.draw(ui.ctx());
        });
        if close_clicked {
            self.quit_requested = true;
        }

        let vp_w = self.viewport_size[0];
        let vp_h = self.viewport_size[1];
        self.runtime.world.viewport_size = [vp_w, vp_h];
        if self.screen == AppScreen::Editor
            && (gpu.viewport_target.width != vp_w || gpu.viewport_target.height != vp_h)
        {
            gpu.viewport_target =
                gpu.scene_renderer
                    .create_offscreen_target(&gpu.device, vp_w, vp_h);
            // Keep `unorm_view` on resize (same egui-wgpu double-gamma invariant as initial registration).
            gpu.egui_renderer.update_egui_texture_from_wgpu_texture(
                &gpu.device,
                &gpu.viewport_target.unorm_view,
                wgpu::FilterMode::Linear,
                gpu.viewport_tex_id,
            );
            gpu.viewport_generation = gpu.viewport_generation.wrapping_add(1);
        }

        let scene_visible = self.viewport_tab == ViewportTab::Scene;
        let cam_override = if scene_visible && self.use_editor_camera {
            Some(match self.runtime.world.view_mode {
                ViewMode::Mode2D => EditorCameraOverride::Ortho2D {
                    center: self.cam_2d_center,
                    zoom: self.cam_2d_zoom,
                },
                ViewMode::Mode3D => self.editor_3d.camera_override(
                    self.cam_3d_target,
                    self.cam_3d_yaw,
                    self.cam_3d_pitch,
                    self.cam_3d_distance,
                ),
            })
        } else {
            None
        };

        if let Some(tr) = self.lang_transition {
            let screen_pts = gpu.egui_ctx.content_rect().size();
            let picker_rect = gpu
                .egui_ctx
                .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("flopr_lang_picker_rect")));
            theme::apply_lang_text_transition(
                &mut full_output.shapes,
                screen_pts,
                tr.elapsed,
                tr.swapped,
                picker_rect,
            );
            gpu.egui_ctx.request_repaint();
        }

        let can_capture_context = self.screen == AppScreen::Editor
            && self.runtime.world.playing
            && !self.play_paused
            && self.viewport_tab == ViewportTab::Game
            && !self.has_modal_open()
            && !gpu.egui_ctx.text_edit_focused();
        if self.cursor_capture.is_cursor_hidden()
            && self.cursor_capture.can_engage(can_capture_context)
        {
            full_output.platform_output.cursor_icon = egui::CursorIcon::None;
        }

        gpu.egui_winit
            .handle_platform_output(&gpu.window, full_output.platform_output);
        self.cursor_capture.sync_window(
            &gpu.window,
            &mut self.runtime.world.input,
            can_capture_context,
        );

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
                if !self.window_revealed {
                    gpu.window.set_visible(true);
                    gpu.window.focus_window();
                    self.window_revealed = true;
                    self.last_frame = Instant::now();
                }
                self.gpu = Some(gpu);
                return;
            }
            _ => {
                for id in full_output.textures_delta.free.drain() {
                    gpu.egui_renderer.free_texture(&id);
                }
                if !self.window_revealed {
                    gpu.window.set_visible(true);
                    gpu.window.focus_window();
                    self.window_revealed = true;
                    self.last_frame = Instant::now();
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
                    exclude_mesh_id: None,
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

        let active_palette = theme::palette();
        let screen_pts = gpu.egui_ctx.content_rect().size();
        let glass_time = gpu.egui_ctx.input(|i| i.time) as f32;
        let glass_ptr = gpu.egui_ctx.input(|i| i.pointer.hover_pos()).map(|pos| {
            [
                (pos.x / screen_pts.x.max(1.0)).clamp(0.0, 1.0),
                (pos.y / screen_pts.y.max(1.0)).clamp(0.0, 1.0),
            ]
        });
        let has_live_viewport =
            self.screen == AppScreen::Editor && self.viewport_tab != ViewportTab::Script;
        glass_gpu::update_frame_textures(
            &mut gpu.egui_renderer,
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            glass_gpu::FrameUpdateInput {
                is_glass: active_palette.is_glass(),
                shell: active_palette.shell,
                accent: active_palette.accent,
                time: glass_time,
                pointer_uv: glass_ptr,
                viewport_view: has_live_viewport.then_some(&gpu.viewport_target.view),
                viewport_size: [gpu.viewport_target.width, gpu.viewport_target.height],
                viewport_generation: gpu.viewport_generation,
            },
        );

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

        if !self.window_revealed {
            gpu.window.set_visible(true);
            gpu.window.focus_window();
            self.window_revealed = true;
            self.last_frame = Instant::now();
        }

        for id in full_output.textures_delta.free.drain() {
            gpu.egui_renderer.free_texture(&id);
        }

        gpu.window.request_redraw();
        self.gpu = Some(gpu);
    }

    fn handle_editor_hotkeys(&mut self, ui: &egui::Ui) {
        if self.screen != AppScreen::Editor || self.runtime.world.playing {
            return;
        }
        let open_palette = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::K,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command || modifiers.ctrl
                )
            })
        });
        if open_palette && !self.has_modal_open() {
            self.command_palette.open();
            return;
        }
        if open_palette && self.command_palette.open {
            self.command_palette.close();
            return;
        }
        if self.has_modal_open()
            || self.viewport_tab == ViewportTab::Script
            || ui.ctx().text_edit_focused()
        {
            return;
        }
        let (do_undo, do_redo, do_save, do_dup, do_del, do_add, tool_switch) = ui.input(|input| {
            use egui::Key;
            let (mut undo, mut redo, mut save, mut duplicate, mut delete, mut add_obj) =
                (false, false, false, false, false, false);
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
                    Key::Z | Key::Y | Key::S | Key::D | Key::A | Key::Delete => *key,
                    _ => physical_key.unwrap_or(*key),
                };
                let control = modifiers.command || modifiers.ctrl;
                match (key, control, modifiers.shift) {
                    (Key::Z, true, false) => undo = true,
                    (Key::Z, true, true) | (Key::Y, true, _) => redo = true,
                    (Key::S, true, _) => save = true,
                    (Key::D, true, _) => duplicate = true,
                    (Key::A, false, true) => add_obj = true,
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
            (undo, redo, save, duplicate, delete, add_obj, tool_switch)
        });
        if do_add {
            self.add_object.open_at(None);
        }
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

    fn draw_ui(
        &mut self,
        ui: &mut egui::Ui,
        viewport_tex_id: TextureId,
        window: &Window,
        window_title: &str,
    ) -> bool {
        let p = theme::palette();
        if self.screen == AppScreen::Hub || p.is_glass() {
            let (time, pointer) = ui.input(|i| (i.time, i.pointer.hover_pos()));
            theme::draw_ambient_backdrop(ui.painter(), ui.max_rect(), time, pointer);
        } else {
            ui.painter().rect_filled(ui.max_rect(), 0, p.shell);
        }
        theme::handle_frameless_resize(ui.ctx(), window);
        let close_requested = theme::draw_custom_titlebar(ui, window, window_title, true);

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
                HubAction::OpenSpriteEditor => {
                    self.sprite_editor.open = true;
                }
                HubAction::OpenSfxEditor => {
                    self.sfx_editor.open = true;
                }
                HubAction::PlayAudioPreview(buffer, vol) => {
                    self.runtime.audio.stop_all();
                    let _ = self.runtime.audio.play_sfx_buffer(&buffer, vol);
                }
                HubAction::StopAudioPreview => {
                    self.runtime.audio.stop_all();
                }
                HubAction::RequestModel3DPreview(req) => {
                    self.hub.studio.pending_model_preview = Some(req);
                }
            }
            self.draw_sprite_editor_window(ui.ctx(), self.last_dt);
            self.draw_sfx_editor_window(ui.ctx());
            self.draw_ai_offer_overlay(ui);
            self.draw_startup_and_loading_overlays(ui);
            let fg_sp = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                ui.make_persistent_id("flopr_sparkles_layer"),
            ));
            theme::paint_sparkles(ui.ctx(), &fg_sp);
            return close_requested;
        }

        if self.last_experience_mode != Some(self.settings.experience_mode) {
            if self.settings.experience_mode == config::ExperienceMode::VibeCoder {
                self.dock_open = false;
            }
            self.last_experience_mode = Some(self.settings.experience_mode);
        }
        self.handle_editor_hotkeys(ui);
        self.draw_toolbar(ui);
        self.draw_status(ui);
        self.draw_bottom_panel(ui);
        self.draw_hierarchy(ui);
        self.draw_inspector(ui);
        self.draw_viewport(ui, viewport_tex_id);
        self.draw_modals(ui.ctx());
        self.draw_command_palette(ui.ctx());
        if let Some(preset_name) = add_object::draw_add_object_popover(ui.ctx(), &mut self.add_object) {
            self.spawn_preset_by_name(preset_name);
            let burst_pos = ui
                .input(|i| i.pointer.interact_pos())
                .unwrap_or_else(|| ui.ctx().content_rect().center());
            theme::trigger_sparkle_burst(ui.ctx(), burst_pos, 8);
        }
        if self.hovered_drop_files {
            let rect = ui.max_rect();
            ui.painter().rect_filled(
                rect,
                0.0,
                theme::with_alpha(p.shell, 190),
            );
            ui.painter().rect_stroke(
                rect.shrink(16.0),
                16.0,
                egui::Stroke::new(2.0, p.accent),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr("Drop PNG / WAV / OGG / TTF / OTF to import into project assets/"),
                egui::FontId::proportional(18.0),
                p.text,
            );
        }
        self.draw_ai_offer_overlay(ui);
        self.draw_startup_and_loading_overlays(ui);
        let fg_sp = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.make_persistent_id("flopr_sparkles_layer"),
        ));
        theme::paint_sparkles(ui.ctx(), &fg_sp);
        close_requested
    }

    fn draw_ai_offer_overlay(&mut self, ui: &mut egui::Ui) {
        let action = self.ai_activity.draw_offer_notification(
            ui,
            self.runtime.world.project_root.as_deref(),
            self.screen == AppScreen::Editor,
            self.settings.mcp_notifications,
        );
        match action {
            AiOfferAction::None | AiOfferAction::Dismiss => {}
            AiOfferAction::AddToRecentOnly { path, name } => {
                self.settings.record_recent(name, &path);
                self.hub.refresh(&self.settings);
                self.ai_activity.dismiss_add_recent_toast();
            }
            AiOfferAction::OpenProject { path, source } => {
                let loaded_same = source == AiOfferSource::LiveIpc
                    && self.screen == AppScreen::Hub
                    && self
                        .runtime
                        .world
                        .project_root
                        .as_ref()
                        .is_some_and(|r| path_dedup_key(r) == path_dedup_key(&path));
                if loaded_same {
                    self.enter_loaded_mcp_project();
                } else if let Err(err) = self.request_open_project(path) {
                    if self.screen == AppScreen::Hub {
                        self.hub.status_error = Some(err);
                    } else {
                        self.runtime.world.log(LogLevel::Error, "editor", err);
                    }
                }
            }
            AiOfferAction::OpenInNewWindow { path } => {
                if let Err(err) = open_project_in_new_window(&path) {
                    self.runtime.world.log(LogLevel::Error, "editor", err);
                }
            }
        }
    }

    fn draw_startup_and_loading_overlays(&mut self, ui: &mut egui::Ui) {
        loading_ui::draw_overlays(
            ui,
            self.lang_transition,
            &mut self.startup_intro_elapsed,
            self.pending_project_open.as_ref(),
            &mut self.project_fade_elapsed,
        );
    }

    fn draw_command_palette(&mut self, ctx: &egui::Context) {
        if !self.command_palette.open {
            let open_t = theme::spring_scalar(
                ctx,
                egui::Id::unique("cmd_palette_open_t"),
                0.0,
                theme::SpringConfig::SPATIAL.stiffness,
                theme::SpringConfig::SPATIAL.damping,
            );
            if open_t <= 0.02 {
                return;
            }
        }
        let entities: Vec<(u64, String, String)> = self
            .runtime
            .world
            .list_entities()
            .into_iter()
            .map(|e| (e.id, e.name, e.tag))
            .collect();
        let items = command_palette::build_items(
            &entities,
            self.runtime.world.view_mode,
            self.runtime.world.playing,
            self.runtime.world.project_root.is_some(),
        );
        if let Some(action) = command_palette::draw_command_palette(ctx, &mut self.command_palette, &items) {
            match action {
                command_palette::PaletteAction::SelectEntity(id) => {
                    self.select_single(Some(id));
                    if let Some(ent) = self.runtime.world.get_entity_data(id) {
                        let [x, y, z] = ent.transform.position;
                        self.cam_2d_center = [x, y];
                        self.cam_3d_target = [x, y, z];
                    }
                }
                command_palette::PaletteAction::SaveScene => self.save_current_scene(),
                command_palette::PaletteAction::TogglePlay => {
                    if self.runtime.world.playing {
                        self.runtime.stop_play();
                        self.play_state_changed();
                    } else {
                        if self.settings.auto_save_on_play && self.scene_dirty {
                            self.save_current_scene();
                        }
                        self.timeline.exit_preview(&mut self.runtime.world);
                        self.runtime.start_play();
                        self.play_state_changed();
                        self.select_viewport(ViewportTab::Game);
                    }
                }
                command_palette::PaletteAction::ToggleGrid => self.show_grid = !self.show_grid,
                command_palette::PaletteAction::ToggleColliders => {
                    self.show_colliders = !self.show_colliders;
                }
                command_palette::PaletteAction::OpenSettings => self.show_editor_settings = true,
                command_palette::PaletteAction::OpenExport => self.show_export_modal = true,
                command_palette::PaletteAction::OpenHub => {
                    self.hub.tab = hub::HubTab::Projects;
                    self.hub.refresh(&self.settings);
                    self.screen = AppScreen::Hub;
                    self.sync_instance_registry();
                }
                command_palette::PaletteAction::OpenProjectNewWindow => {
                    if let Some(root) = self.runtime.world.project_root.clone() {
                        if let Err(err) = open_project_in_new_window(&root) {
                            self.runtime.world.log(LogLevel::Error, "editor", err);
                        }
                    }
                }
                command_palette::PaletteAction::SetExperienceMode(mode) => {
                    self.settings.experience_mode = mode;
                    self.settings.save();
                }
                command_palette::PaletteAction::SetTheme(style) => {
                    self.settings.ui_theme = style;
                    self.settings.save();
                }
                command_palette::PaletteAction::SpawnPreset(name) => {
                    self.spawn_preset_by_name(name);
                }
            }
        }
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        self.draw_project_plugins(ctx);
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
            egui::Window::new(tr("New Scene"))
                .id(egui::Id::unique("flopr_new_scene"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("Scene Name:"));
                        ui.text_edit_singleline(&mut self.new_scene_name);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(tr("Create")).fill(PRIMARY)).clicked() {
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
                        if ui.button(tr("Cancel")).clicked() {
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
            egui::Window::new(tr("Save Scene As"))
                .id(egui::Id::unique("flopr_save_scene_as"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("Scene Name:"));
                        ui.text_edit_singleline(&mut self.save_as_scene_name);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(tr("Save")).fill(PRIMARY)).clicked() {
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
                        if ui.button(tr("Cancel")).clicked() {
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
        let exp_dir = self.settings.exports_dir.clone();
        if let timeline::TimelineAction::ExportVideo(cfg) =
            self.timeline.draw_windows(ctx, &mut self.runtime.world, &exp_dir)
        {
            self.pending_video_export = Some(cfg);
        }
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
            if tab != ViewportTab::Game {
                self.cursor_capture.force_release(
                    self.gpu.as_ref().map(|g| &*g.window),
                    &mut self.runtime.world.input,
                    false,
                );
            }
        }
    }

    fn play_state_changed(&mut self) {
        self.play_paused = false;
        self.accum_dt = 0.0;
        self.runtime.world.input.pressed_keys.clear();
        self.runtime.world.input.mouse_buttons.clear();
        if !self.runtime.world.playing {
            self.cursor_capture.reset_all(
                self.gpu.as_ref().map(|g| &*g.window),
                &mut self.runtime.world.input,
            );
        }
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.egui_ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        self.select_viewport(if self.runtime.world.playing {
            ViewportTab::Game
        } else {
            ViewportTab::Scene
        });
    }

    pub(crate) fn delete_entity(&mut self, id: u64) {
        if self.runtime.world.playing || !self.runtime.world.id_to_entity.contains_key(&id) {
            return;
        }
        self.push_undo();
        let _ = self.runtime.world.despawn(id);
        self.retain_live_selection();
    }

    pub(crate) fn delete_selected(&mut self) {
        if self.runtime.world.playing {
            return;
        }
        let ids = self.selected_roots();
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
        let p = theme::palette();
        let is_vibe = self.settings.experience_mode == config::ExperienceMode::VibeCoder;
        let top_frame = if p.is_pro_studio() {
            egui::Frame::new()
                .fill(p.content_surface)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(6)
                .outer_margin(egui::Margin::symmetric(3, 3))
                .inner_margin(egui::Margin::symmetric(10, 5))
        } else if p.is_glass() {
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .stroke(egui::Stroke::NONE)
                .corner_radius(16)
                .outer_margin(egui::Margin::symmetric(5, 4))
                .inner_margin(egui::Margin::symmetric(8, 4))
        } else {
            egui::Frame::new()
                .fill(p.content_surface)
                .stroke(egui::Stroke::new(1.0, theme::with_alpha(p.border, 100)))
                .corner_radius(14)
                .outer_margin(egui::Margin::symmetric(4, 3))
                .inner_margin(egui::Margin::symmetric(12, 6))
        };
        let toolbar = egui::Panel::top("toolbar").show_separator_line(false);
        let draw_bar = |ui: &mut egui::Ui| {
            let playing = self.runtime.world.playing;
            let show_wordmark = ui.available_width() >= 1120.0;
            let scene_path = self.runtime.world.project_config.as_ref().map_or_else(
                || tr("No project").to_owned(),
                |project| {
                    let scene = &self.runtime.world.scene_name;
                    if scene.is_empty() {
                        project.name.clone()
                    } else {
                        let dirty = if self.scene_dirty { " *" } else { "" };
                        format!("{}  /  {scene}{dirty}", project.name)
                    }
                },
            );
            let mode_items = config::ExperienceMode::ALL.map(|m| (m, m.label()));
            let ai_count = self
                .ai_activity
                .visible_count(self.runtime.world.project_root.as_deref());
            let cur_theme = self.settings.ui_theme;
            let mut mode_changed = false;
            let mut open_ai_dock = false;
            let mut cycle_theme = false;
            let mut open_export = false;
            let mut open_palette = false;
            egui::Sides::new()
                .height(30.0)
                .shrink_right()
                .truncate()
                .show(
                    ui,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        theme::draw_interactive_logo(ui, 22.0, "editor_topbar_logo");

                        if show_wordmark {
                            ui.label(heading("Flopr", 18.0));
                        }
                        if !is_vibe {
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
                        } else {
                            ui.add_space(6.0);
                        }

                        self.draw_play_controls(ui, playing);
                        ui.add_space(4.0);
                        mode_changed |= theme::draw_segmented_group(
                            ui,
                            "topbar_experience_mode",
                            &mut self.settings.experience_mode,
                            &mode_items,
                        );
                    },
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if is_vibe {
                            let ai_lbl = if ai_count > 0 {
                                format!("AI ({ai_count})")
                            } else {
                                String::from("AI")
                            };
                            if theme::draw_tonal_button(
                                ui,
                                Some(Icon::Agent),
                                &ai_lbl,
                                Vec2::new(62.0, 26.0),
                            )
                            .clicked()
                            {
                                open_ai_dock = true;
                            }
                            if icon_button(ui, Icon::Frame, cur_theme.label(), true, false)
                                .on_hover_text(cur_theme.label())
                                .clicked()
                            {
                                cycle_theme = true;
                            }
                            if theme::draw_tonal_button(
                                ui,
                                Some(Icon::Save),
                                tr("Export"),
                                Vec2::new(76.0, 26.0),
                            )
                            .clicked()
                            {
                                open_export = true;
                            }
                        } else if ui.available_width() >= 220.0 {
                            egui::Frame::new()
                                .fill(p.header)
                                .corner_radius(if p.is_pro_studio() { 5 } else { 12 })
                                .inner_margin(egui::Margin::symmetric(10, 3))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(&scene_path).small().color(p.muted))
                                            .truncate(),
                                    )
                                    .on_hover_text(&scene_path);
                                });
                        }
                        if icon_button(ui, Icon::Search, "Command Palette · Ctrl+K", !playing, false)
                            .clicked()
                        {
                            open_palette = true;
                        }
                    },
                );
            if open_ai_dock {
                self.bottom_tab = BottomTab::AiActivity;
                self.dock_open = true;
            }
            if cycle_theme {
                self.settings.ui_theme = match cur_theme {
                    UiThemeStyle::Material3Expressive => UiThemeStyle::LiquidGlass,
                    UiThemeStyle::LiquidGlass => UiThemeStyle::ProStudio,
                    UiThemeStyle::ProStudio => UiThemeStyle::Material3Expressive,
                };
                self.settings.save();
            }
            if open_export {
                self.show_export_modal = true;
            }
            if open_palette {
                self.command_palette.open();
            }
            if mode_changed {
                self.settings.save();
            }
        };
        if p.is_glass() {
            toolbar.frame(top_frame).show(ui, |ui| {
                theme::show_floating_pill(ui, None, draw_bar);
            });
        } else {
            theme::show_dock_panel(toolbar, top_frame, ui, draw_bar);
        }
    }

    fn draw_editor_menus(&mut self, ui: &mut egui::Ui, playing: bool) {
        ui.add_enabled_ui(!playing, |ui| {
            let idle = &mut ui.visuals_mut().widgets.inactive;
            idle.weak_bg_fill = Color32::TRANSPARENT;
            idle.bg_stroke = egui::Stroke::NONE;
            ui.menu_button(tr("File"), |ui| {
                if ui.button(tr("New Scene...")).clicked() {
                    self.show_new_scene_modal = true;
                    ui.close();
                }
                ui.menu_button(tr("Open Scene"), |ui| {
                    let (scenes, _, _, _, _) = self.collect_project_assets();
                    if scenes.is_empty() {
                        ui.weak(tr("No scenes"));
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
                if ui.button(tr("Save Scene (Ctrl+S)")).clicked() {
                    self.save_current_scene();
                    ui.close();
                }
                if ui.button(tr("Save Scene As...")).clicked() {
                    self.show_save_as_modal = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Project Hub")).clicked() {
                    self.hub.tab = hub::HubTab::Projects;
                    self.hub.refresh(&self.settings);
                    self.screen = AppScreen::Hub;
                    self.sync_instance_registry();
                    ui.close();
                }
                if ui.button(tr("Quit")).clicked() {
                    self.quit_requested = true;
                    ui.close();
                }
            });

            ui.menu_button(tr("Edit"), |ui| {
                if ui
                    .add_enabled(self.undo_history.can_undo(), egui::Button::new(tr("Undo")))
                    .clicked()
                {
                    self.undo();
                    ui.close();
                }
                if ui
                    .add_enabled(self.undo_history.can_redo(), egui::Button::new(tr("Redo")))
                    .clicked()
                {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.selected_id.is_some() || !self.selected_ids.is_empty(),
                        egui::Button::new(tr("Duplicate (Ctrl+D)")),
                    )
                    .clicked()
                {
                    self.duplicate_selected();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        self.selected_id.is_some() || !self.selected_ids.is_empty(),
                        egui::Button::new(tr("Delete (Del)")),
                    )
                    .clicked()
                {
                    self.delete_selected();
                    ui.close();
                }
            });

            ui.menu_button(tr("Project"), |ui| {
                if ui.button(tr("Project Settings...")).clicked() {
                    self.show_project_settings = true;
                    ui.close();
                }
                if ui.button(tr("Project Plugins...")).clicked() {
                    if let Some(root) = self.runtime.world.project_root.as_deref() {
                        self.plugin_browser = Some(project_plugins::PluginBrowser::new(root));
                    }
                    ui.close();
                }
                if ui.button(tr("Export Game...")).clicked() {
                    self.show_export_modal = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Open Project Folder")).clicked() {
                    if let Some(ref root) = self.runtime.world.project_root {
                        open_in_file_manager(root);
                    }
                    ui.close();
                }
                if ui.button(tr("Reload Project")).clicked() {
                    if let Some(root) = self.runtime.world.project_root.clone() {
                        let _ = self.request_open_project(root);
                    }
                    ui.close();
                }
            });

            ui.menu_button(tr("Tools"), |ui| {
                if ui.button(tr("Editor Settings...")).clicked() {
                    self.show_editor_settings = true;
                    ui.close();
                }
                #[cfg(windows)]
                if ui.button(tr("Check for updates now")).clicked() {
                    updates::request_check(ui.ctx());
                    ui.close();
                }
                if ui.button(tr("Sprite Editor")).clicked() {
                    self.sprite_editor.open = !self.sprite_editor.open;
                    ui.close();
                }
                if ui.button(tr("SFX Studio")).clicked() {
                    self.sfx_editor.open = !self.sfx_editor.open;
                    ui.close();
                }
            });
        });
    }

    fn draw_play_controls(&mut self, ui: &mut egui::Ui, playing: bool) {
        let p = theme::palette();
        theme::show_floating_pill(ui, None, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (icon, label, btn_fill) = match (playing, self.play_paused) {
                (false, _) => (Icon::Play, "Play", p.primary),
                (true, true) => (Icon::Play, "Resume", p.primary),
                (true, false) => (Icon::Pause, "Pause", p.success),
            };
            let play = theme::draw_primary_button(
                ui,
                Some(icon),
                label,
                Vec2::new(84.0, 26.0),
                btn_fill,
            );
            if play.clicked() {
                play.surrender_focus();
                theme::trigger_sparkle_burst(ui.ctx(), play.rect.center(), 9);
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
                    self.timeline.exit_preview(&mut self.runtime.world);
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
        });
    }

    fn draw_status(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let ai_status = self.ai_activity.current_project_status(
            self.runtime.world.project_root.as_deref(),
            &self.ipc_addr,
        );
        let mut open_ai_activity = false;
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(if p.is_glass() {
                        theme::with_alpha(p.shell, 180)
                    } else {
                        p.shell
                    })
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                egui::Sides::new().height(18.0).show(
                    ui,
                    |ui| {
                        let (mode, color) = match (self.runtime.world.playing, self.play_paused) {
                            (false, _) => (tr("Editing"), p.muted),
                            (true, true) => (tr("Paused"), p.accent),
                            (true, false) => (tr("Playing"), p.success),
                        };
                        ui.label(RichText::new(mode).small().color(color));
                    },
                    |ui| {
                        ui.label(
                            RichText::new(format!("{:.0} FPS", self.fps_smooth))
                                .small()
                                .color(p.muted),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(format!("{} {}", tr("Tick"), self.runtime.world.tick))
                                .small()
                                .color(p.muted),
                        );
                        ui.separator();
                        if self.runtime.audio.is_available() {
                            ui.label(RichText::new(tr("Audio: OK")).small().color(p.success));
                        } else {
                            let tip = self
                                .runtime
                                .audio
                                .init_error()
                                .unwrap_or(tr("Audio output unavailable"));
                            ui.label(
                                RichText::new(tr("No Audio"))
                                    .small()
                                    .color(Color32::from_rgb(240, 150, 95)),
                            )
                            .on_hover_text(tip);
                        }
                        ui.separator();
                        let label_color = if ai_status.has_error {
                            p.danger
                        } else if ai_status.busy {
                            p.success
                        } else if ai_status.active {
                            p.accent
                        } else {
                            p.muted
                        };
                        if ai_status.busy {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(80));
                        }
                        let resp = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(&ai_status.text).small().color(label_color),
                                )
                                .frame(false),
                            )
                            .on_hover_text(&ai_status.tooltip)
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            open_ai_activity = true;
                        }
                    },
                );
            });
        if open_ai_activity {
            self.bottom_tab = BottomTab::AiActivity;
            self.dock_open = true;
        }
    }

    fn draw_bottom_panel(&mut self, ui: &mut egui::Ui) {
        let target_h = if self.dock_open { 158.0 } else { 48.0 };
        let anim_h = theme::spring_scalar(
            ui.ctx(),
            egui::Id::unique("bottom_dock_anim_h"),
            target_h,
            360.0,
            30.0,
        )
        .clamp(46.0, 420.0);
        let settled_open = self.dock_open && (anim_h - 158.0).abs() < 1.5;
        let dock = egui::Panel::bottom(if self.dock_open {
            "bottom_panel"
        } else {
            "bottom_tabs"
        })
        .show_separator_line(false);
        let dock = if settled_open {
            dock.resizable(true)
                .default_size(156.0)
                .size_range(118.0..=(ui.available_height() * 0.56).max(118.0))
        } else {
            dock.exact_size(anim_h)
        };
        theme::show_dock_panel(dock, editor_panel(), ui, |ui| {
            let open = self.dock_open;
            let issues = self
                .runtime
                .world
                .logs
                .iter()
                .filter(|entry| entry.level != LogLevel::Info)
                .count();
            let console = if !open && issues > 0 {
                format!("{} ({issues})", tr("Console"))
            } else {
                tr("Console").to_owned()
            };
            let ai_count = self
                .ai_activity
                .visible_count(self.runtime.world.project_root.as_deref());
            let ai_busy = self
                .ai_activity
                .active_busy_tool(self.runtime.world.project_root.as_deref())
                .is_some();
            let ai_label = if ai_busy {
                tr("AI Activity (Live)").to_owned()
            } else if !open && ai_count > 0 {
                format!("{} ({ai_count})", tr("AI Activity"))
            } else {
                tr("AI Activity").to_owned()
            };
            let (selected_tab, toggle) = egui::Sides::new().show(
                ui,
                |ui| {
                    let mut selected_tab = None;
                    for (tab, icon, label) in [
                        (BottomTab::Console, Icon::Console, console.as_str()),
                        (BottomTab::Assets, Icon::Folder, "Assets"),
                        (BottomTab::Profiler, Icon::Frame, "Profiler"),
                        (BottomTab::Timeline, Icon::Play, tr("Timeline")),
                        (BottomTab::AiActivity, Icon::Agent, ai_label.as_str()),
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
                    if open
                        && self.bottom_tab == BottomTab::AiActivity
                        && icon_button(ui, Icon::Trash, "Clear AI activity", true, false).clicked()
                    {
                        self.ai_activity.clear_entries();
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
            if !self.dock_open || anim_h < 76.0 {
                return;
            }
            ui.separator();

            match self.bottom_tab {
                BottomTab::Console => self.draw_console(ui),
                BottomTab::Assets => self.draw_assets_panel(ui),
                BottomTab::Profiler => self.profiler.draw(ui, self.runtime.world.playing),
                BottomTab::Timeline => {
                    let exp_dir = self.settings.exports_dir.clone();
                    if let timeline::TimelineAction::ExportVideo(cfg) = self.timeline.draw_panel(
                        ui,
                        &mut self.runtime.world,
                        self.selected_id,
                        &exp_dir,
                    ) {
                        self.pending_video_export = Some(cfg);
                    }
                }
                BottomTab::AiActivity => {
                    let outcome = self.ai_activity.draw_ai_activity_panel(
                        ui,
                        self.runtime.world.project_root.as_deref(),
                        &self.ipc_addr,
                    );
                    if outcome.reload_requested {
                        self.reload_active_scene_from_disk();
                    }
                    if let Some(path) = outcome.open_in_new_window
                        && let Err(err) = open_project_in_new_window(&path)
                    {
                        self.runtime.world.log(LogLevel::Error, "editor", err);
                    }
                }
            }
        });
    }
}

impl ApplicationHandler for EditorApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.listen_device_events(DeviceEvents::WhenFocused);
        if self.gpu.is_none() {
            self.init_gpu(event_loop);
            self.render_frame();
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.cursor_capture
                .on_device_motion(&mut self.runtime.world.input, delta);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let route_key_to_game = matches!(&event, WindowEvent::KeyboardInput { .. })
            && self.screen == AppScreen::Editor
            && self.runtime.world.playing
            && !self.play_paused
            && self.viewport_tab == ViewportTab::Game
            && !self.has_modal_open()
            && !self
                .gpu
                .as_ref()
                .is_some_and(|g| g.egui_ctx.text_edit_focused());

        let consumed = if route_key_to_game {
            false
        } else if let Some(gpu) = self.gpu.as_mut() {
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
            if *code == KeyCode::Escape
                && *state == ElementState::Pressed
                && self.cursor_capture.is_locked_active()
                && self.runtime.world.input.is_key_down("shift")
            {
                self.cursor_capture.force_release(
                    self.gpu.as_ref().map(|g| &*g.window),
                    &mut self.runtime.world.input,
                    true,
                );
                return;
            }
            let game_has_input = route_key_to_game
                || (self.runtime.world.playing
                    && self.viewport_tab == ViewportTab::Game
                    && !consumed);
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
            WindowEvent::Focused(focused) => {
                self.runtime.world.input.set_window_focused(focused);
                self.cursor_capture.set_window_focused(
                    self.gpu.as_ref().map(|g| &*g.window),
                    &mut self.runtime.world.input,
                    focused,
                );
                if !focused {
                    self.runtime.world.input.pressed_keys.clear();
                    self.runtime.world.input.mouse_buttons.clear();
                    self.dragging_entity = None;
                    self.gizmo_drag = None;
                    self.marquee_start = None;
                    self.tile_rect_start = None;
                }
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

impl Drop for EditorApp {
    fn drop(&mut self) {
        flopr_mcp::registry::unregister_editor_instance(std::process::id());
    }
}

fn open_project_in_new_window(path: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate editor exe: {e}"))?;
    std::process::Command::new(exe)
        .arg("--project")
        .arg(path)
        .spawn()
        .map_err(|e| format!("Failed to open new editor window: {e}"))?;
    Ok(())
}

fn spawn_ipc_server(addr: String, tx: Sender<PendingIpc>) -> Result<String, String> {
    let listener = TcpListener::bind(&addr).map_err(|e| e.to_string())?;
    let bound_addr = listener
        .local_addr()
        .map(|s| s.to_string())
        .unwrap_or(addr);
    std::thread::spawn(move || {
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
    Ok(bound_addr)
}

fn render_studio_model_preview(
    gpu: &mut GpuState,
    req: &studio::Model3DPreviewRequest,
) -> Option<egui::ColorImage> {
    use flopr_core::{
        CameraMode, Environment3D, Light3D, LightKind3D, Mesh3D, MeshKind, TonemapMode3D,
        rotation_deg_looking_at,
    };

    let key = req.path.to_string_lossy().into_owned();
    gpu.scene_renderer.invalidate_texture(None, &key);

    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d = Environment3D::from_preset("studio").unwrap_or_default();
    world.env3d.tonemap = TonemapMode3D::AgX;
    world.post_process.bloom_threshold = 1.05;
    world.post_process.bloom_intensity = 0.2;

    for (name, dir, col, int, shadows) in [
        ("KeyLight", world.env3d.sun_direction, world.env3d.sun_color, world.env3d.sun_intensity, true),
        ("FillLight", [0.60, -0.30, -0.74], [0.76, 0.85, 1.0], 0.60, false),
        ("RimLight", [-0.20, -0.42, 0.88], [0.92, 0.95, 1.0], 0.90, false),
    ] {
        let mut l_ent = EntityData::new_empty(0, name);
        l_ent.transform.rotation_deg = rotation_deg_looking_at([0.0, 0.0, 0.0], dir, [0.0, 1.0, 0.0]);
        l_ent.light3d = Some(Light3D {
            kind: LightKind3D::Directional,
            color: col,
            intensity: int,
            cast_shadows: shadows,
            enabled: true,
            ..Default::default()
        });
        world.spawn_from_data(l_ent);
    }

    let center = [
        (req.aabb_min[0] + req.aabb_max[0]) * 0.5,
        (req.aabb_min[1] + req.aabb_max[1]) * 0.5,
        (req.aabb_min[2] + req.aabb_max[2]) * 0.5,
    ];
    let ext_x = (req.aabb_max[0] - req.aabb_min[0]).abs();
    let ext_y = (req.aabb_max[1] - req.aabb_min[1]).abs();
    let ext_z = (req.aabb_max[2] - req.aabb_min[2]).abs();
    let radius = (ext_x * ext_x + ext_y * ext_y + ext_z * ext_z).sqrt().max(0.4) * 0.5;
    let dist = (radius / 20.0_f32.to_radians().tan()).max(1.2) * 1.25;
    let yaw = req.yaw_deg.to_radians();
    let pitch = req.pitch_deg.to_radians();
    let cam_pos = [
        center[0] + dist * pitch.cos() * yaw.sin(),
        center[1] + dist * pitch.sin(),
        center[2] + dist * pitch.cos() * yaw.cos(),
    ];

    let mut cam = EntityData::new_empty(0, "StudioCam");
    cam.transform.position = cam_pos;
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 40.0,
            target: center,
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut model = EntityData::new_empty(0, "StudioModel");
    model.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(key),
        ..Default::default()
    });
    world.spawn_from_data(model);

    let [width, height] = [512, 512];
    world.viewport_size = [width, height];
    let capture = gpu.studio_capture.get_or_insert_with(|| {
        gpu.scene_renderer
            .create_video_capture_target(&gpu.device, width, height)
    });
    let mut rgba = Vec::new();
    gpu.scene_renderer
        .render_to_rgba_into(
            &gpu.device,
            &gpu.queue,
            &world,
            capture,
            RenderOptions::default(),
            &mut rgba,
        )
        .ok()?;
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut project_path: Option<PathBuf> = None;
    let mut ipc_addr = String::from("127.0.0.1:0");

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
    let bound_addr = spawn_ipc_server(ipc_addr.clone(), ipc_tx).unwrap_or(ipc_addr);
    let _ = flopr_mcp::registry::register_editor_instance(std::process::id(), &bound_addr);

    let mut app = EditorApp::new(project_path, bound_addr, ipc_rx);
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let _ = event_loop.run_app(&mut app);
    drop(app);
    flopr_mcp::registry::unregister_editor_instance(std::process::id());
}
