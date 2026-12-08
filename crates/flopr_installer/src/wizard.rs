//! GPU-accelerated Liquid Glass wizard UI (`winit` + `wgpu` + `egui-wgpu`) for setup and uninstall.

use crate::VERSION;
use crate::bundle::{Bundle, GroupSizes};
use crate::glass_gpu::{self, GlassRenderer};
use crate::install::{self, AccentPreset, InitialTheme, Outcome, Plan, Preset, ProgressEvent};
use crate::logo::LICENSE_TEXT;
use crate::system;
use crate::widgets::{
    self, DANGER, ELEVATED, MUTED, PANEL_TINT, RIM, SHELL, SUCCESS, TEXT, active_accent,
    draw_checkmark, draw_flag_en, draw_flag_ru, draw_interactive_logo, draw_lang_toggle,
    draw_pill_switch, draw_primary_button, draw_segmented_group, draw_tonal_button,
    draw_window_titlebar, handle_frameless_resize, heading, lerp_color, on_accent, reset_motion,
    set_active_accent, show_glass_card, show_glass_panel, spring_scalar, trigger_sparkles,
    with_alpha,
};
use egui::{Color32, CornerRadius, FontId, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Welcome,
    Components,
    Location,
    Appearance,
    Clients,
    Review,
    Installing,
    Complete,
    Failed,
}

impl Page {
    fn step_index(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Components => 1,
            Self::Location => 2,
            Self::Appearance => 3,
            Self::Clients => 4,
            Self::Review | Self::Failed => 5,
            Self::Installing | Self::Complete => 6,
        }
    }
}

enum WorkerMsg {
    Progress(ProgressEvent),
    Finished(io::Result<Outcome>),
}

pub enum Mode {
    Install { executable: PathBuf, plan: Plan },
    Uninstall { executable: PathBuf, folder: PathBuf },
}

pub fn run_ui(mode: Mode) -> io::Result<u8> {
    let event_loop = EventLoop::new().map_err(io::Error::other)?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = InstallerApp::new(mode);
    event_loop.run_app(&mut app).map_err(io::Error::other)?;
    Ok(app.exit_code)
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
}

struct InstallerApp {
    mode: Mode,
    gpu: Option<GpuState>,
    exit_code: u8,
    window_revealed: bool,
    startup_intro_elapsed: Option<f32>,
    intro_triggered_enter: bool,
    last_frame: Instant,
    lang_transition: Option<widgets::LangTransition>,
    page: Page,
    license_accepted: bool,
    show_license: bool,
    sizes: GroupSizes,
    detected_clients: [bool; 6],
    existing_version: Option<String>,
    has_existing_settings: bool,
    worker: Option<Receiver<WorkerMsg>>,
    progress_target: f32,
    progress_shown: f32,
    done_files: usize,
    total_files: usize,
    active_item: String,
    log_lines: Vec<String>,
    show_log: bool,
    error: String,
    outcome: Option<Outcome>,
    celebrated: bool,
}

impl InstallerApp {
    fn new(mut mode: Mode) -> Self {
        let (sizes, existing_version, has_existing_settings) = match &mut mode {
            Mode::Install { executable, plan } => {
                let sizes = Bundle::open(executable)
                    .map(|b| b.group_sizes())
                    .unwrap_or_default();
                if sizes.demo == 0 {
                    plan.demo = false;
                }
                (
                    sizes,
                    install::existing_version(),
                    install::has_existing_editor_settings(),
                )
            }
            Mode::Uninstall { .. } => (GroupSizes::default(), install::existing_version(), true),
        };
        Self {
            mode,
            gpu: None,
            exit_code: 0,
            window_revealed: false,
            startup_intro_elapsed: Some(0.0),
            intro_triggered_enter: false,
            last_frame: Instant::now(),
            lang_transition: None,
            page: Page::Welcome,
            license_accepted: true,
            show_license: false,
            sizes,
            detected_clients: install::detect_installed_clients(),
            existing_version,
            has_existing_settings,
            worker: None,
            progress_target: 0.0,
            progress_shown: 0.0,
            done_files: 0,
            total_files: 0,
            active_item: String::new(),
            log_lines: Vec::new(),
            show_log: false,
            error: String::new(),
            outcome: None,
            celebrated: false,
        }
    }

    fn request_language(&mut self, next_ru: bool) {
        let current_ru = match &self.mode {
            Mode::Install { plan, .. } => plan.russian,
            Mode::Uninstall { .. } => return,
        };
        if let Some(mut tr) = self.lang_transition {
            if !tr.swapped && next_ru == current_ru {
                self.lang_transition = None;
                return;
            }
            if tr.target_russian == next_ru {
                return;
            }
            tr.target_russian = next_ru;
            if tr.swapped {
                tr.elapsed = 0.0;
                tr.swapped = false;
            }
            self.lang_transition = Some(tr);
        } else if next_ru != current_ru {
            self.lang_transition = Some(widgets::LangTransition {
                target_russian: next_ru,
                elapsed: 0.0,
                swapped: false,
            });
        }
    }

    fn window_title(&self) -> &'static str {
        match &self.mode {
            Mode::Install { plan, .. } => plan.tr("Flopr Setup", "Установка Flopr"),
            Mode::Uninstall { .. } => {
                if system::windows_russian() {
                    "Удаление Flopr"
                } else {
                    "Uninstall Flopr"
                }
            }
        }
    }

    fn sync_accent(&self) {
        let accent = match &self.mode {
            Mode::Install { plan, .. } => {
                let [r, g, b] = plan.accent_preset.rgb();
                Color32::from_rgb(r, g, b)
            }
            Mode::Uninstall { .. } => widgets::ACCENT,
        };
        set_active_accent(accent);
    }

    fn init_gpu(&mut self, event_loop: &ActiveEventLoop) -> io::Result<()> {
        let title = self.window_title();
        let (w, h, min_w, min_h, resizable) = match &self.mode {
            Mode::Install { .. } => (940.0, 624.0, 860.0, 560.0, true),
            Mode::Uninstall { .. } => (560.0, 380.0, 520.0, 350.0, false),
        };

        let mut attrs = Window::default_attributes()
            .with_title(title)
            .with_decorations(false)
            .with_inner_size(winit::dpi::LogicalSize::new(w, h))
            .with_min_inner_size(winit::dpi::LogicalSize::new(min_w, min_h))
            .with_resizable(resizable)
            .with_visible(false);
        if let Some(icon) = crate::logo::window_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }

        let window = Arc::new(event_loop.create_window(attrs).map_err(io::Error::other)?);
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(win32) = handle.as_raw()
        {
            system::configure_frameless_window(win32.hwnd.get());
        }
        if let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) {
            let m_pos = monitor.position();
            let m_size = monitor.size();
            let w_size = window.outer_size();
            let x = m_pos.x + (m_size.width as i32 - w_size.width as i32) / 2;
            let y = m_pos.y + (m_size.height as i32 - w_size.height as i32) / 2;
            window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        // Keep the window hidden until Frame 0 is presented so DWM never flashes a blank frame.

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(io::Error::other)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| io::Error::other(format!("No compatible GPU adapter: {e}")))?;

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| io::Error::other(format!("Failed to initialize GPU device: {e}")))?;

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
        configure_style(&egui_ctx);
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
        egui_renderer
            .callback_resources
            .insert(GlassRenderer::new(&device, surface_format));

        self.gpu = Some(GpuState {
            window,
            surface,
            device,
            queue,
            surface_config,
            egui_ctx,
            egui_winit,
            egui_renderer,
        });
        Ok(())
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.worker.take() else {
            return;
        };
        let mut done = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::Progress(ev) => {
                    self.progress_target = ev.fraction.clamp(0.0, 1.0);
                    self.done_files = ev.done_files;
                    self.total_files = ev.total_files;
                    if !ev.item.is_empty() && ev.item != self.active_item {
                        self.active_item = ev.item.clone();
                        self.log_lines.push(ev.item);
                    }
                }
                WorkerMsg::Finished(res) => {
                    done = true;
                    match res {
                        Ok(outcome) => {
                            self.progress_target = 1.0;
                            self.outcome = Some(outcome);
                            self.switch_page(ctx, Page::Complete);
                        }
                        Err(err) => {
                            self.error = err.to_string();
                            self.exit_code = 1;
                            self.switch_page(ctx, Page::Failed);
                        }
                    }
                }
            }
        }
        if !done {
            self.worker = Some(rx);
        }
        ctx.request_repaint();
    }

    fn switch_page(&mut self, ctx: &egui::Context, next: Page) {
        self.page = next;
        self.error.clear();
        reset_motion(ctx, egui::Id::unique("inst_page_enter"), 0.0);
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        let (exe, plan_clone) = {
            let Mode::Install { executable, plan } = &self.mode else {
                return;
            };
            if let Err(err) = plan.validate() {
                self.error = err.to_string();
                return;
            }
            (executable.clone(), plan.clone())
        };
        self.progress_target = 0.0;
        self.progress_shown = 0.0;
        self.done_files = 0;
        self.total_files = 0;
        self.active_item.clear();
        self.log_lines.clear();
        self.celebrated = false;
        self.switch_page(ctx, Page::Installing);
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let result = install::install(&exe, &plan_clone, |ev| {
                let _ = tx.send(WorkerMsg::Progress(ev));
            });
            let _ = tx.send(WorkerMsg::Finished(result));
        });
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let dt = if !self.window_revealed {
            0.0
        } else {
            let now = Instant::now();
            let d = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.05);
            self.last_frame = now;
            d
        };

        let intro_dur = match self.mode {
            Mode::Install { .. } => 0.88,
            Mode::Uninstall { .. } => 0.72,
        };
        if let Some(t) = self.startup_intro_elapsed.as_mut() {
            *t += dt;
            if *t >= 0.50
                && !self.intro_triggered_enter
                && let Some(gpu) = &self.gpu
            {
                self.intro_triggered_enter = true;
                reset_motion(&gpu.egui_ctx, egui::Id::unique("inst_page_enter"), 0.0);
            }
            if *t >= intro_dur {
                self.startup_intro_elapsed = None;
            }
        }

        if let Some(tr) = self.lang_transition.as_mut() {
            tr.elapsed += dt;
            if tr.elapsed >= widgets::LANG_SWAP_AT && !tr.swapped {
                if let Mode::Install { plan, .. } = &mut self.mode {
                    plan.russian = tr.target_russian;
                    if let Some(gpu) = &self.gpu {
                        gpu.window.set_title(if tr.target_russian {
                            "Установка Flopr"
                        } else {
                            "Flopr Setup"
                        });
                    }
                }
                tr.swapped = true;
            }
            if tr.elapsed >= widgets::LANG_TOTAL_DUR {
                self.lang_transition = None;
            }
        }

        self.sync_accent();
        let Some(mut gpu) = self.gpu.take() else {
            return;
        };
        self.poll_worker(&gpu.egui_ctx);

        let window = Arc::clone(&gpu.window);
        let raw_input = gpu.egui_winit.take_egui_input(&window);
        let mut should_close = false;
        let mut full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            should_close = self.draw_ui(ui, &window);
        });
        if should_close {
            for id in full_output.textures_delta.free.drain() {
                gpu.egui_renderer.free_texture(&id);
            }
            self.gpu = Some(gpu);
            event_loop.exit();
            return;
        }

        if let Some(tr) = self.lang_transition {
            let screen_pts = gpu.egui_ctx.content_rect().size();
            let toggle_rect = gpu
                .egui_ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::unique("inst_lang_toggle_rect")));
            widgets::apply_lang_text_transition(
                &mut full_output.shapes,
                screen_pts,
                tr.elapsed,
                tr.swapped,
                toggle_rect,
            );
            gpu.egui_ctx.request_repaint();
        }

        gpu.egui_winit
            .handle_platform_output(&window, full_output.platform_output);
        let tris = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        for (id, deltas) in full_output.textures_delta.set.drain() {
            for delta in &deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, id, delta);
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
                    window.set_visible(true);
                    window.focus_window();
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
                    window.set_visible(true);
                    window.focus_window();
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
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());

        let screen_pts = gpu.egui_ctx.content_rect().size();
        let time = gpu.egui_ctx.input(|i| i.time) as f32;
        let ptr_uv = gpu.egui_ctx.input(|i| i.pointer.hover_pos()).map(|pos| {
            [
                (pos.x / screen_pts.x.max(1.0)).clamp(0.0, 1.0),
                (pos.y / screen_pts.y.max(1.0)).clamp(0.0, 1.0),
            ]
        });
        if let Some(glass) = gpu
            .egui_renderer
            .callback_resources
            .get_mut::<GlassRenderer>()
        {
            glass.update_frame(&gpu.queue, &mut encoder, time, ptr_uv, active_accent());
        }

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
                label: Some("inst_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let mut static_rpass = rpass.forget_lifetime();
            gpu.egui_renderer
                .render(&mut static_rpass, &tris, &screen_desc);
        }

        let mut cmds = extra_cmds;
        cmds.push(encoder.finish());
        gpu.queue.submit(cmds);
        gpu.queue.present(frame);

        if !self.window_revealed {
            window.set_visible(true);
            window.focus_window();
            self.window_revealed = true;
            self.last_frame = Instant::now();
        }

        for id in full_output.textures_delta.free.drain() {
            gpu.egui_renderer.free_texture(&id);
        }
        window.request_redraw();
        self.gpu = Some(gpu);
    }

    fn draw_ui(&mut self, ui: &mut egui::Ui, window: &Window) -> bool {
        glass_gpu::paint_backdrop(ui.painter(), ui.max_rect());

        let resizable = matches!(self.mode, Mode::Install { .. });
        if resizable {
            handle_frameless_resize(ui.ctx(), window);
        }
        let allow_close = self.page != Page::Installing;
        let title = self.window_title();
        let title_close = draw_window_titlebar(ui, window, title, resizable, allow_close);

        let body_close = match &self.mode {
            Mode::Uninstall { .. } => self.draw_uninstall_ui(ui),
            Mode::Install { .. } => self.draw_install_ui(ui),
        };

        if let Some(tr) = self.lang_transition {
            let fg_shimmer = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("inst_lang_shimmer_layer"),
            ));
            widgets::paint_lang_shimmer(&fg_shimmer, ui.max_rect(), tr.elapsed);
        }
        self.draw_startup_intro(ui);

        let fg = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("inst_sparkles_layer"),
        ));
        widgets::paint_sparkles(ui.ctx(), &fg);
        title_close || body_close
    }

    fn draw_startup_intro(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.startup_intro_elapsed else {
            return;
        };
        if t > 0.24
            && ui.input(|i| {
                i.pointer.any_pressed()
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            })
        {
            self.startup_intro_elapsed = None;
            return;
        }
        let (dissolve_start, dissolve_dur, subtitle_text) = match &self.mode {
            Mode::Install { plan, .. } => (
                0.52,
                0.36,
                if plan.russian {
                    format!("Установка v{VERSION}")
                } else {
                    format!("Setup v{VERSION}")
                },
            ),
            Mode::Uninstall { .. } => (
                0.40,
                0.32,
                if system::windows_russian() {
                    format!("Удаление v{VERSION}")
                } else {
                    format!("Uninstall v{VERSION}")
                },
            ),
        };

        let dissolve_t = ((t - dissolve_start) / dissolve_dur).clamp(0.0, 1.0);
        let dissolve_e = dissolve_t * dissolve_t * (3.0 - 2.0 * dissolve_t);
        let veil = 1.0 - dissolve_e;

        let rect = ui.max_rect();
        let fg = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("inst_startup_intro_layer"),
        ));
        let accent = active_accent();

        fg.rect_filled(
            rect,
            CornerRadius::ZERO,
            with_alpha(SHELL, (veil * 228.0).round() as u8),
        );

        let lift_y = -dissolve_e * 10.0;
        let logo_size = (rect.width().min(rect.height()) * 0.16).clamp(68.0, 108.0);
        let logo_center = rect.center() + Vec2::new(0.0, -24.0 + lift_y);

        let ring_t = (t / 0.58).clamp(0.0, 1.0);
        let ring_e = 1.0 - (1.0 - ring_t).powi(3);
        let ring_alpha = ((1.0 - ring_t).powf(1.4) * veil * 76.0).round() as u8;
        if ring_alpha > 1 {
            fg.circle_stroke(
                logo_center,
                logo_size * (0.58 + ring_e * 0.85),
                Stroke::new(1.5, with_alpha(accent, ring_alpha)),
            );
        }
        fg.circle_filled(
            logo_center,
            logo_size * (0.68 + 0.16 * veil),
            with_alpha(accent, (34.0 * veil).round() as u8),
        );

        let asm_u = ((t - 0.04) / 0.40).clamp(0.0, 1.0);
        let logo_progress = 1.0 - (1.0 - asm_u).powi(3);
        let overshoot = if asm_u < 1.0 {
            (asm_u * std::f32::consts::PI).sin() * 0.035
        } else {
            0.0
        };
        let bounce = (0.84 + 0.16 * logo_progress + overshoot) * (1.0 + dissolve_e * 0.035);
        let spin = -0.14 * (1.0 - logo_progress);
        let logo_rect = Rect::from_center_size(logo_center, Vec2::splat(logo_size));
        crate::logo::paint_flopr_logo_intro(&fg, logo_rect, logo_progress, spin, bounce, veil);

        let text_u = ((t - 0.14) / 0.30).clamp(0.0, 1.0);
        let text_e = 1.0 - (1.0 - text_u).powi(3);
        let text_a = (text_e * veil * 255.0).round() as u8;
        let text_slide = (1.0 - text_e) * 10.0;
        let title_pos = logo_rect.center_bottom() + Vec2::new(0.0, 14.0 + text_slide);
        fg.text(
            title_pos,
            egui::Align2::CENTER_TOP,
            "Flopr",
            FontId::new(28.0, egui::FontFamily::Name("installer heading".into())),
            with_alpha(TEXT, text_a),
        );

        let rule_u = ((t - 0.18) / 0.34).clamp(0.0, 1.0);
        let rule_e = 1.0 - (1.0 - rule_u).powi(3);
        let rule_w = 108.0 * rule_e;
        if rule_w > 2.0 {
            let rule_y = title_pos.y + 38.0;
            fg.line_segment(
                [
                    egui::pos2(rect.center().x - rule_w * 0.5, rule_y),
                    egui::pos2(rect.center().x + rule_w * 0.5, rule_y),
                ],
                Stroke::new(2.0, with_alpha(accent, (veil * rule_e * 170.0).round() as u8)),
            );
        }

        let sub_u = ((t - 0.22) / 0.26).clamp(0.0, 1.0);
        let sub_e = 1.0 - (1.0 - sub_u).powi(3);
        let sub_a = (sub_e * veil * 235.0).round() as u8;
        fg.text(
            title_pos + Vec2::new(0.0, 46.0 + (1.0 - sub_e) * 6.0),
            egui::Align2::CENTER_TOP,
            subtitle_text,
            FontId::proportional(13.0),
            with_alpha(MUTED, sub_a),
        );

        ui.ctx().request_repaint();
    }

    fn draw_uninstall_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let Mode::Uninstall { executable, folder } = &self.mode else {
            return true;
        };
        let ru = system::windows_russian();
        let tr = |en: &'static str, ru_text: &'static str| if ru { ru_text } else { en };
        let mut close = false;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                show_glass_panel(ui, 22, 20, 0.36, |ui| {
                    ui.horizontal(|ui| {
                        draw_interactive_logo(ui, 38.0);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(heading(tr("Uninstall Flopr", "Удаление Flopr"), 20.0));
                            ui.label(
                                RichText::new(tr(
                                    "Projects and editor settings are preserved.",
                                    "Проекты и настройки редактора сохранятся.",
                                ))
                                .color(MUTED),
                            );
                        });
                    });
                    ui.add_space(16.0);
                    show_glass_card(ui, 14, 12, 0.24, |ui| {
                        ui.label(
                            RichText::new(tr("Installation folder", "Папка установки"))
                                .small()
                                .color(MUTED),
                        );
                        ui.label(RichText::new(folder.display().to_string()).color(TEXT));
                    });
                    if !self.error.is_empty() {
                        ui.add_space(10.0);
                        ui.colored_label(DANGER, &self.error);
                    }
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
                        ui.horizontal(|ui| {
                            if draw_tonal_button(
                                ui,
                                tr("Cancel", "Отмена"),
                                Vec2::new(110.0, 36.0),
                            )
                            .clicked()
                            {
                                close = true;
                            }
                            ui.add_space(8.0);
                            if draw_primary_button(
                                ui,
                                tr("Remove Flopr", "Удалить Flopr"),
                                Vec2::new(146.0, 36.0),
                                true,
                            )
                            .clicked()
                            {
                                match install::remove_from_temporary(executable, folder, false) {
                                    Ok(()) => close = true,
                                    Err(err) => self.error = err.to_string(),
                                }
                            }
                        });
                    });
                });
            });
        close
    }

    fn draw_install_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        let russian = match &self.mode {
            Mode::Install { plan, .. } => plan.russian,
            _ => false,
        };
        let tr = |en: &'static str, ru: &'static str| if russian { ru } else { en };

        let sidebar = egui::Panel::left("inst_sidebar")
            .exact_size(238.0)
            .resizable(false)
            .show_separator_line(false);
        let sidebar_frame = egui::Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(22)
            .outer_margin(egui::Margin {
                left: 12,
                right: 6,
                top: 4,
                bottom: 12,
            })
            .inner_margin(16);

        sidebar.frame(sidebar_frame).show(ui, |ui| {
            let slot = ui.painter().add(egui::Shape::Noop);
            self.draw_sidebar_contents(ui, russian);
            let rect = sidebar_frame.widget_rect(ui.max_rect());
            let shape = glass_gpu::glass_card_shape(ui.painter(), rect, 22.0, 0.36);
            ui.painter().set(slot, shape);
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(
                egui::Margin {
                    left: 8,
                    right: 12,
                    top: 4,
                    bottom: 12,
                },
            ))
            .show(ui, |ui| {
                show_glass_panel(ui, 22, 20, 0.30, |ui| {
                    let enter_raw = spring_scalar(
                        ui.ctx(),
                        egui::Id::unique("inst_page_enter"),
                        1.0,
                        320.0,
                        22.0,
                    );
                    if (1.0 - enter_raw).abs() > 0.01 {
                        ui.add_space(((1.0 - enter_raw) * 12.0).max(0.0));
                    }

                    let (title, subtitle) = self.page_header(tr);
                    ui.label(heading(title, 22.0));
                    ui.add_space(2.0);
                    ui.label(RichText::new(subtitle).color(MUTED));
                    ui.add_space(12.0);

                    let footer_h = 48.0;
                    let body_h = (ui.available_height() - footer_h).max(160.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    self.draw_page_body(ui);
                                });
                        },
                    );

                    if !self.error.is_empty() && self.page != Page::Failed {
                        ui.colored_label(DANGER, &self.error);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        close = self.draw_footer(ui, tr);
                    });
                });
            });

        close
    }

    fn draw_sidebar_contents(&mut self, ui: &mut egui::Ui, russian: bool) {
        let tr = |en: &'static str, ru: &'static str| if russian { ru } else { en };
        let accent = active_accent();
        let ink = on_accent();

        ui.horizontal(|ui| {
            draw_interactive_logo(ui, 36.0);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(heading("Flopr", 20.0));
                ui.label(
                    RichText::new(format!("v{VERSION}  ·  Windows x64"))
                        .small()
                        .color(MUTED),
                );
            });
        });

        if let Some(prev) = &self.existing_version {
            ui.add_space(10.0);
            egui::Frame::new()
                .fill(with_alpha(accent, 34))
                .stroke(Stroke::new(1.0, with_alpha(accent, 110)))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} v{prev}",
                            tr("Updating from", "Обновление с")
                        ))
                        .small()
                        .color(accent),
                    );
                });
        }

        ui.add_space(14.0);
        let current = self.page.step_index();
        let mcp_enabled = matches!(&self.mode, Mode::Install { plan, .. } if plan.mcp);
        let can_jump = !matches!(self.page, Page::Installing | Page::Complete);
        let steps = [
            (0usize, Page::Welcome, tr("Welcome", "Приветствие")),
            (1, Page::Components, tr("Components", "Компоненты")),
            (2, Page::Location, tr("Folders & paths", "Папки и пути")),
            (3, Page::Appearance, tr("Interface", "Интерфейс")),
            (4, Page::Clients, tr("MCP & skills", "MCP и навыки")),
            (5, Page::Review, tr("Review", "Проверка")),
            (6, Page::Installing, tr("Install", "Установка")),
        ];

        let mut clicked_page: Option<Page> = None;
        for (idx, target_page, label) in steps {
            if idx == 4 && !mcp_enabled {
                continue;
            }
            let active = idx == current;
            let done = idx < current || self.page == Page::Complete;
            let clickable = can_jump
                && idx < 6
                && (self.license_accepted || idx == 0);
            let sense = if clickable {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let (row, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 36.0),
                sense,
            );
            let active_t = spring_scalar(
                ui.ctx(),
                egui::Id::unique(("inst_step", idx)),
                if active { 1.0 } else { 0.0 },
                360.0,
                24.0,
            )
            .clamp(0.0, 1.0);
            let hover_t = spring_scalar(
                ui.ctx(),
                egui::Id::unique(("inst_step_h", idx)),
                if clickable && resp.hovered() { 1.0 } else { 0.0 },
                400.0,
                25.0,
            )
            .clamp(0.0, 1.0);

            let bg_t = active_t.max(hover_t * 0.45);
            if bg_t > 0.02 {
                ui.painter().rect(
                    row,
                    CornerRadius::same(12),
                    with_alpha(accent, (bg_t * 36.0).round() as u8),
                    Stroke::new(1.0, with_alpha(accent, (active_t * 115.0 + hover_t * 45.0).round() as u8)),
                    StrokeKind::Inside,
                );
            }
            let dot_c = egui::pos2(row.left() + 14.0, row.center().y);
            let dot_r = if active { 7.0 } else { 6.5 };
            let dot_col = if done || active {
                accent
            } else {
                with_alpha(ELEVATED, 200)
            };
            ui.painter().circle_filled(dot_c, dot_r, dot_col);
            if done && !active {
                draw_checkmark(
                    ui.painter(),
                    Rect::from_center_size(dot_c, Vec2::splat(9.0)),
                    ink,
                    1.6,
                );
            }
            ui.painter().text(
                egui::pos2(row.left() + 30.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                FontId::new(13.5, egui::FontFamily::Name("installer heading".into())),
                lerp_color(MUTED, TEXT, if done { 1.0 } else { active_t.max(hover_t * 0.75) }),
            );
            if clickable {
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() && target_page != self.page {
                    clicked_page = Some(target_page);
                }
            }
            ui.add_space(3.0);
        }

        if let Some(target_page) = clicked_page {
            if let Mode::Install { plan, .. } = &self.mode
                && self.page == Page::Clients
                && let Err(err) = plan.validate()
            {
                self.error = err.to_string();
            } else {
                self.switch_page(ui.ctx(), target_page);
            }
        }

        let desired_ru = self.lang_transition.map(|t| t.target_russian);
        let mut requested_ru = None;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if let Mode::Install { plan, .. } = &self.mode {
                let mut is_ru = desired_ru.unwrap_or(plan.russian);
                if draw_lang_toggle(ui, &mut is_ru) {
                    requested_ru = Some(is_ru);
                }
            }
        });
        if let Some(next_ru) = requested_ru {
            self.request_language(next_ru);
        }
    }

    fn page_header<'a>(
        &self,
        tr: impl Fn(&'static str, &'static str) -> &'static str,
    ) -> (&'static str, &'static str) {
        match self.page {
            Page::Welcome => (
                tr("Welcome to Flopr", "Добро пожаловать во Flopr"),
                tr(
                    "Choose your language and review the license before installing.",
                    "Выбери язык установщика и ознакомься с лицензией перед установкой.",
                ),
            ),
            Page::Components => (
                tr("Select components", "Выбор компонентов"),
                tr(
                    "Choose a preset or pick individual modules to install.",
                    "Выбери готовый профиль или настрой нужные модули вручную.",
                ),
            ),
            Page::Location => (
                tr("Folders & integration", "Папки и интеграция"),
                tr(
                    "Set installation paths, shortcuts, and User PATH integration.",
                    "Настрой папки установки, ярлыки и добавление Flopr в PATH.",
                ),
            ),
            Page::Appearance => (
                tr("Editor appearance", "Интерфейс редактора"),
                tr(
                    "Pick theme style, accent color, UI scale, and motion feel.",
                    "Настрой стиль интерфейса, акцентный цвет, масштаб и плавные анимации.",
                ),
            ),
            Page::Clients => (
                tr("Connect AI clients & skills", "Подключение ИИ-клиентов и навыков"),
                tr(
                    "Automatically install MCP server config and Flopr Engine skills.",
                    "Автоматически подключи сервер MCP и навыки движка Flopr.",
                ),
            ),
            Page::Review => (
                tr("Ready to install", "Всё готово к установке"),
                tr(
                    "Verify your setup summary before files are copied.",
                    "Проверь итоговые параметры перед копированием файлов.",
                ),
            ),
            Page::Installing => (
                tr("Installing Flopr", "Установка Flopr"),
                tr(
                    "Extracting compressed modules and configuring shortcuts.",
                    "Распаковка модулей и настройка системных ярлыков.",
                ),
            ),
            Page::Complete => (
                tr("Flopr is ready", "Flopr установлен"),
                tr("Setup completed cleanly.", "Установка успешно завершена."),
            ),
            Page::Failed => (
                tr("Installation failed", "Ошибка установки"),
                tr(
                    "Check the error details below and try again.",
                    "Проверь описание ошибки ниже и попробуй снова.",
                ),
            ),
        }
    }

    fn draw_page_body(&mut self, ui: &mut egui::Ui) {
        let desired_ru = self.lang_transition.map(|t| t.target_russian);
        let mut requested_ru = None;
        {
            let Mode::Install { plan, .. } = &mut self.mode else {
                return;
            };
            let accent = active_accent();
            let ru = plan.russian;
            let selected_ru = desired_ru.unwrap_or(ru);
            let tr = |en: &'static str, ru_s: &'static str| if ru { ru_s } else { en };

            match self.page {
                Page::Welcome => {
                    ui.label(
                        RichText::new(tr("Installer language", "Язык установщика"))
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let card_w = ((ui.available_width() - 10.0) * 0.5).max(160.0);
                        for (is_ru, title, sub) in [
                            (true, "Русский", "Интерфейс, пути и начальный язык редактора"),
                            (false, "English", "Installer UI, paths & initial editor language"),
                        ] {
                            if draw_lang_card(
                                ui,
                                selected_ru == is_ru,
                                is_ru,
                                title,
                                sub,
                                Vec2::new(card_w, 64.0),
                            )
                            .clicked()
                            {
                                requested_ru = Some(is_ru);
                            }
                        }
                    });

                ui.add_space(12.0);
                show_glass_card(ui, 16, 14, 0.24, |ui| {
                    ui.label(
                        RichText::new(tr(
                            "Included in Flopr Engine",
                            "Что внутри Flopr Engine",
                        ))
                        .strong()
                        .color(TEXT),
                    );
                    ui.add_space(6.0);
                    for (t, d) in [
                        (
                            tr("2D & 3D wgpu Renderer", "2D и 3D рендер на wgpu"),
                            tr(
                                "PBR lighting, bloom, 2D lightmaps, Liquid Glass & Material 3 UI",
                                "PBR-освещение, блум, 2D-лайтмапы, Liquid Glass и Material 3 UI",
                            ),
                        ),
                        (
                            tr("Rhai Scripting & Physics", "Скрипты Rhai и физика"),
                            tr(
                                "Fast hot-reloaded gameplay scripts, 2D/3D collisions & cutscenes",
                                "Быстрые Rhai-скрипты, 2D/3D-коллизии, твины и катсцены",
                            ),
                        ),
                        (
                            tr("AI-Native MCP & Studio Tools", "MCP-сервер и встроенные студии"),
                            tr(
                                "Built-in pixel/sprite & SFX studios plus MCP tools & skills for AI",
                                "Встроенные редакторы спрайтов и SFX плюс MCP и навыки для ИИ",
                            ),
                        ),
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("•").color(accent).strong());
                            ui.label(RichText::new(t).strong().color(TEXT));
                            ui.label(RichText::new("—").color(MUTED));
                            ui.label(RichText::new(d).color(MUTED));
                        });
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    draw_pill_switch(
                        ui,
                        &mut self.license_accepted,
                        tr(
                            "I accept the MIT License",
                            "Я принимаю условия лицензии MIT",
                        ),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lbl = if self.show_license {
                            tr("Hide license", "Скрыть лицензию")
                        } else {
                            tr("Read MIT License", "Открыть лицензию")
                        };
                        if draw_tonal_button(ui, lbl, Vec2::new(136.0, 30.0)).clicked() {
                            self.show_license = !self.show_license;
                        }
                    });
                });
                if self.show_license {
                    ui.add_space(8.0);
                    show_glass_card(ui, 12, 10, 0.28, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(105.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(LICENSE_TEXT)
                                        .monospace()
                                        .small()
                                        .color(MUTED),
                                );
                            });
                    });
                }
            }

            Page::Components => {
                let sz = self.sizes;
                let mut preset = if sz.demo == 0 && plan.player && plan.mcp {
                    Preset::Full
                } else {
                    plan.preset()
                };
                let changed = draw_segmented_group(
                    ui,
                    "comp_preset",
                    &mut preset,
                    &[
                        (Preset::Full, tr("Full install", "Полная")),
                        (Preset::Compact, tr("Editor + player", "Редактор + плеер")),
                        (Preset::Editor, tr("Editor only", "Только редактор")),
                    ],
                );
                if changed {
                    plan.set_preset(preset);
                }
                if sz.demo == 0 {
                    plan.demo = false;
                }
                ui.add_space(12.0);

                let card_w = ((ui.available_width() - 10.0) * 0.5).max(180.0);
                ui.horizontal(|ui| {
                    let _ = draw_component_card(
                        ui,
                        true,
                        true,
                        tr("Flopr Editor", "Редактор Flopr"),
                        tr("Required core IDE", "Базовая среда разработки"),
                        format_bytes(sz.core),
                        Vec2::new(card_w, 72.0),
                    );
                    if draw_component_card(
                        ui,
                        plan.player,
                        false,
                        tr("Standalone Player", "Игровой плеер"),
                        tr("Run and export standalone games", "Запуск и экспорт игр"),
                        format_bytes(sz.player),
                        Vec2::new(card_w, 72.0),
                    )
                    .clicked()
                    {
                        plan.player = !plan.player;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if sz.demo > 0
                        && draw_component_card(
                            ui,
                            plan.demo,
                            false,
                            tr("Demo Projects", "Демопроекты"),
                            tr(
                                "Ready-to-open 2D & 3D sample projects",
                                "Готовые 2D и 3D демопроекты",
                            ),
                            format_bytes(sz.demo),
                            Vec2::new(card_w, 72.0),
                        )
                        .clicked()
                    {
                        plan.demo = !plan.demo;
                    }
                    if draw_component_card(
                        ui,
                        plan.mcp,
                        false,
                        tr("MCP Server & Skills", "MCP-сервер и навыки"),
                        tr("Connect AI coding agents", "Интеграция с ИИ-агентами"),
                        format_bytes(sz.mcp),
                        Vec2::new(card_w, 72.0),
                    )
                    .clicked()
                    {
                        plan.mcp = !plan.mcp;
                    }
                });

                ui.add_space(12.0);
                let needed = sz.core
                    + if plan.player { sz.player } else { 0 }
                    + if plan.demo { sz.demo } else { 0 }
                    + if plan.mcp { sz.mcp } else { 0 };
                let free = system::free_disk_bytes(&plan.app);
                show_glass_card(ui, 12, 12, 0.24, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr("Required space", "Требуется места"),
                                format_bytes(needed)
                            ))
                            .strong()
                            .color(TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(avail) = free {
                                let low = avail < needed.saturating_add(64 * 1024 * 1024);
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        tr("Free on drive", "Свободно на диске"),
                                        format_bytes(avail)
                                    ))
                                    .color(if low { DANGER } else { MUTED }),
                                );
                            }
                        });
                    });
                });
            }

            Page::Location => {
                draw_path_row(
                    ui,
                    tr("Install Flopr in", "Папка установки"),
                    &mut plan.app,
                    false,
                    tr("Browse", "Обзор"),
                    tr("Select installation folder", "Выбор папки установки"),
                );
                if plan.demo {
                    ui.add_space(10.0);
                    draw_path_row(
                        ui,
                        tr(
                            "Install demo projects inside",
                            "Папка для демопроектов",
                        ),
                        &mut plan.demo_dir,
                        false,
                        tr("Browse", "Обзор"),
                        tr("Select demo projects folder", "Выбор папки демопроектов"),
                    );
                }

                ui.add_space(12.0);
                show_glass_card(ui, 14, 14, 0.22, |ui| {
                    ui.label(
                        RichText::new(tr("System integration", "Системная интеграция"))
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(18.0, 8.0);
                        draw_pill_switch(ui, &mut plan.start, tr("Start menu", "Меню «Пуск»"));
                        draw_pill_switch(
                            ui,
                            &mut plan.desktop,
                            tr("Desktop shortcut", "Ярлык на рабочий стол"),
                        );
                        draw_pill_switch(
                            ui,
                            &mut plan.add_to_path,
                            tr("Add Flopr to User PATH", "Добавить Flopr в PATH"),
                        );
                    });
                });
            }

            Page::Appearance => {
                if self.has_existing_settings {
                    show_glass_card(ui, 12, 12, 0.22, |ui| {
                        draw_pill_switch(
                            ui,
                            &mut plan.apply_ui_settings,
                            tr(
                                "Apply these UI preferences to existing editor settings",
                                "Применить эти настройки интерфейса к существующему редактору",
                            ),
                        );
                    });
                    ui.add_space(10.0);
                }

                ui.add_enabled_ui(plan.apply_ui_settings, |ui| {
                    ui.label(
                        RichText::new(tr("Theme style", "Стиль интерфейса"))
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(6.0);
                    let card_w = ((ui.available_width() - 10.0) * 0.5).max(180.0);
                    ui.horizontal(|ui| {
                        for (theme, title, sub) in [
                            (
                                InitialTheme::LiquidGlass,
                                "Liquid Glass",
                                tr(
                                    "Translucent refracting glass, specular rims & aurora",
                                    "Полупрозрачное стекло с преломлением и бликами",
                                ),
                            ),
                            (
                                InitialTheme::Material3Expressive,
                                "Material 3 Expressive",
                                tr(
                                    "Tonal graphite panels, crisp strokes & playful springs",
                                    "Тональный графит, чёткие контуры и живые пружины",
                                ),
                            ),
                        ] {
                            if draw_theme_preview_card(
                                ui,
                                plan.initial_theme == theme,
                                theme,
                                accent,
                                title,
                                sub,
                                Vec2::new(card_w, 106.0),
                            )
                            .clicked()
                            {
                                plan.initial_theme = theme;
                            }
                        }
                    });

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tr("Accent color (live preview)", "Акцентный цвет (живой предпросмотр)"))
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for preset in AccentPreset::ALL {
                            if draw_accent_chip(ui, preset, plan.accent_preset == preset).clicked() {
                                plan.accent_preset = preset;
                                let [r, g, b] = preset.rgb();
                                set_active_accent(Color32::from_rgb(r, g, b));
                            }
                        }
                    });

                    ui.add_space(12.0);
                    show_glass_card(ui, 14, 12, 0.22, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                            ui.label(RichText::new(tr("UI scale:", "Масштаб UI:")).color(TEXT));
                            let mut scale_idx = if (plan.ui_scale - 0.9).abs() < 0.04 {
                                0
                            } else if (plan.ui_scale - 1.1).abs() < 0.04 {
                                2
                            } else if (plan.ui_scale - 1.25).abs() < 0.04 {
                                3
                            } else {
                                1
                            };
                            if draw_segmented_group(
                                ui,
                                "ui_scale_pick",
                                &mut scale_idx,
                                &[(0, "90%"), (1, "100%"), (2, "110%"), (3, "125%")],
                            ) {
                                plan.ui_scale = [0.9, 1.0, 1.1, 1.25][scale_idx];
                            }
                            ui.add_space(6.0);
                            draw_pill_switch(
                                ui,
                                &mut plan.playful_motion,
                                tr("Spring animations", "Пружинные анимации"),
                            );
                        });
                    });
                });
            }

            Page::Clients => {
                show_glass_card(ui, 12, 12, 0.22, |ui| {
                    let btn_label = tr("Select detected", "Выбрать найденные");
                    let btn_font = FontId::new(13.5, egui::FontFamily::Name("installer heading".into()));
                    let btn_galley = ui
                        .painter()
                        .layout_no_wrap(btn_label.to_owned(), btn_font, TEXT);
                    let btn_w = (btn_galley.size().x + 28.0).max(146.0);
                    let text_w = (ui.available_width() - btn_w - 16.0).max(180.0);

                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(text_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_max_width(text_w);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            "Configures the MCP server and installs both skills: flopr-engine and flopr-engine-dev.",
                                            "Прописывает MCP-сервер и устанавливает оба навыка: flopr-engine и flopr-engine-dev.",
                                        ))
                                        .color(TEXT),
                                    )
                                    .wrap(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(
                                            "Optional — you can also run setup later from the install folder.",
                                            "Необязательно — при желании можно подключить клиенты позже.",
                                        ))
                                        .small()
                                        .color(MUTED),
                                    )
                                    .wrap(),
                                );
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if draw_tonal_button(ui, btn_label, Vec2::new(btn_w, 32.0)).clicked() {
                                for (idx, found) in self.detected_clients.into_iter().enumerate() {
                                    if found && idx != 4 {
                                        plan.clients.insert(idx);
                                    }
                                }
                                if plan.clients.contains(&3) {
                                    plan.clients.remove(&4);
                                }
                            }
                        });
                    });
                });
                ui.add_space(10.0);

                let card_w = ((ui.available_width() - 10.0) * 0.5).max(180.0);
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        for col in 0..2 {
                            let idx = row * 2 + col;
                            let (_, label, hint) = install::CLIENTS[idx];
                            let caption = if idx == 5 {
                                tr("Other client (JSON/JSONC)", "Другой клиент (JSON/JSONC)")
                            } else {
                                label
                            };
                            let detected = self.detected_clients[idx];
                            let badge = if detected {
                                tr("Detected", "Обнаружен")
                            } else {
                                ""
                            };
                            if draw_client_card(
                                ui,
                                plan.clients.contains(&idx),
                                caption,
                                hint,
                                badge,
                                Vec2::new(card_w, 56.0),
                            )
                            .clicked()
                            {
                                plan.toggle_client(idx);
                            }
                        }
                    });
                    ui.add_space(6.0);
                }

                if plan.clients.contains(&5) {
                    ui.add_space(6.0);
                    draw_path_row(
                        ui,
                        tr(
                            "MCP configuration file (JSON / JSONC)",
                            "Файл конфигурации MCP (JSON / JSONC)",
                        ),
                        &mut plan.config,
                        true,
                        tr("Browse", "Обзор"),
                        tr("Select MCP config", "Выбор файла MCP"),
                    );
                    ui.add_space(8.0);
                    draw_path_row(
                        ui,
                        tr("Skills directory", "Папка навыков"),
                        &mut plan.skills,
                        false,
                        tr("Browse", "Обзор"),
                        tr("Select skills directory", "Выбор папки навыков"),
                    );
                }
            }

            Page::Review => {
                let mut components = vec![tr("Editor", "Редактор")];
                if plan.player {
                    components.push(tr("Player", "Плеер"));
                }
                if plan.demo {
                    components.push(tr("Demos", "Демопроекты"));
                }
                if plan.mcp {
                    components.push(tr("MCP & skills", "MCP и навыки"));
                }
                let mut shortcuts = Vec::new();
                if plan.start {
                    shortcuts.push(tr("Start menu", "Меню «Пуск»"));
                }
                if plan.desktop {
                    shortcuts.push(tr("Desktop", "Рабочий стол"));
                }
                if plan.add_to_path {
                    shortcuts.push("User PATH");
                }
                let clients: Vec<_> = plan
                    .clients
                    .iter()
                    .map(|i| install::CLIENTS[*i].1)
                    .collect();

                show_glass_card(ui, 16, 16, 0.24, |ui| {
                    review_row(
                        ui,
                        tr("Installation folder", "Папка установки"),
                        &plan.app.display().to_string(),
                    );
                    review_row(ui, tr("Components", "Компоненты"), &components.join("  ·  "));
                    if plan.demo {
                        review_row(
                            ui,
                            tr("Demo projects", "Демопроекты"),
                            &plan.demo_dir.display().to_string(),
                        );
                    }
                    let shortcuts_text = shortcuts.join("  ·  ");
                    review_row(
                        ui,
                        tr("Shortcuts & PATH", "Ярлыки и PATH"),
                        if shortcuts.is_empty() {
                            tr("None", "Нет")
                        } else {
                            &shortcuts_text
                        },
                    );
                    if plan.apply_ui_settings {
                        let theme_name = match plan.initial_theme {
                            InitialTheme::LiquidGlass => "Liquid Glass",
                            InitialTheme::Material3Expressive => "Material 3 Expressive",
                        };
                        review_row(
                            ui,
                            tr("Editor interface", "Интерфейс редактора"),
                            &format!(
                                "{theme_name}  ·  {}  ·  {}%",
                                plan.accent_preset.label(),
                                (plan.ui_scale * 100.0).round() as i32
                            ),
                        );
                    }
                    if plan.mcp && !clients.is_empty() {
                        review_row(
                            ui,
                            tr("MCP clients & skills", "Клиенты MCP и навыки"),
                            &clients.join(", "),
                        );
                    }
                });
            }

            Page::Installing => {
                self.progress_shown = spring_scalar(
                    ui.ctx(),
                    egui::Id::unique("inst_progress_bar"),
                    self.progress_target,
                    220.0,
                    26.0,
                )
                .clamp(0.0, 1.0);
                show_glass_card(ui, 16, 18, 0.24, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            heading(
                                &format!("{}%", (self.progress_shown * 100.0).round() as i32),
                                30.0,
                            )
                            .color(accent),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.total_files > 0 {
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {} {}",
                                        self.done_files,
                                        self.total_files,
                                        tr("files", "файлов")
                                    ))
                                    .color(MUTED),
                                );
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let (track, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 10.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(track, CornerRadius::same(5), with_alpha(ELEVATED, 190));
                    let fill_w = (track.width() * self.progress_shown).max(0.0);
                    if fill_w > 2.0 {
                        let fill =
                            Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
                        ui.painter()
                            .rect_filled(fill, CornerRadius::same(5), accent);
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(if self.active_item.is_empty() {
                            tr("Preparing installation...", "Подготовка установки...")
                        } else {
                            &self.active_item
                        })
                        .color(MUTED),
                    );
                });
                ui.add_space(10.0);
                if draw_tonal_button(
                    ui,
                    if self.show_log {
                        tr("Hide details", "Скрыть детали")
                    } else {
                        tr("Show details", "Показать детали")
                    },
                    Vec2::new(136.0, 30.0),
                )
                .clicked()
                {
                    self.show_log = !self.show_log;
                }
                if self.show_log {
                    ui.add_space(8.0);
                    show_glass_card(ui, 12, 10, 0.28, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(130.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for line in &self.log_lines {
                                    ui.label(RichText::new(line).monospace().small().color(MUTED));
                                }
                            });
                    });
                }
            }

            Page::Complete => {
                if !self.celebrated {
                    self.celebrated = true;
                    trigger_sparkles(ui.ctx(), ui.max_rect().center(), 22);
                }
                show_glass_card(ui, 16, 16, 0.24, |ui| {
                    ui.label(
                        RichText::new(tr("Installed in", "Установлено в"))
                            .small()
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new(plan.app.display().to_string())
                            .strong()
                            .color(TEXT),
                    );
                    if let Some(outcome) = &self.outcome {
                        if !outcome.restarts.is_empty() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    tr(
                                        "Restart these clients to reload MCP tools & skills",
                                        "Перезапусти эти клиенты для загрузки MCP и навыков",
                                    ),
                                    outcome.restarts.join(", ")
                                ))
                                .color(accent),
                            );
                        }
                        if !outcome.warnings.is_empty() {
                            ui.add_space(8.0);
                            for w in &outcome.warnings {
                                ui.label(RichText::new(w).small().color(MUTED));
                            }
                        }
                    }
                });
                ui.add_space(12.0);
                draw_pill_switch(
                    ui,
                    &mut plan.launch_after,
                    tr("Launch Flopr on finish", "Запустить Flopr после закрытия"),
                );
                if plan.demo {
                    ui.add_space(6.0);
                    draw_pill_switch(
                        ui,
                        &mut plan.open_demo_after,
                        tr("Open demo folder", "Открыть папку демопроекта"),
                    );
                }
            }

            Page::Failed => {
                show_glass_card(ui, 16, 16, 0.26, |ui| {
                    ui.label(RichText::new(&self.error).color(DANGER));
                });
            }
        }
        }
        if let Some(next_ru) = requested_ru {
            self.request_language(next_ru);
        }
    }

    fn draw_footer(
        &mut self,
        ui: &mut egui::Ui,
        tr: impl Fn(&'static str, &'static str) -> &'static str,
    ) -> bool {
        if self.page == Page::Installing {
            return false;
        }
        enum FooterAction {
            None,
            Switch(Page),
            Install,
            Finish,
        }
        let mut footer_action = FooterAction::None;
        let (mcp_enabled, app_dir) = match &self.mode {
            Mode::Install { plan, .. } => (plan.mcp, plan.app.clone()),
            Mode::Uninstall { .. } => return true,
        };
        let page = self.page;
        let license_accepted = self.license_accepted;

        ui.horizontal(|ui| {
            let show_back = matches!(
                page,
                Page::Components
                    | Page::Location
                    | Page::Appearance
                    | Page::Clients
                    | Page::Review
                    | Page::Failed
            );
            if show_back
                && draw_tonal_button(ui, tr("Back", "Назад"), Vec2::new(108.0, 36.0)).clicked()
            {
                let prev = match page {
                    Page::Components => Page::Welcome,
                    Page::Location => Page::Components,
                    Page::Appearance => Page::Location,
                    Page::Clients => Page::Appearance,
                    Page::Review | Page::Failed => {
                        if mcp_enabled {
                            Page::Clients
                        } else {
                            Page::Appearance
                        }
                    }
                    other => other,
                };
                footer_action = FooterAction::Switch(prev);
            }
            if page == Page::Complete
                && draw_tonal_button(
                    ui,
                    tr("Open folder", "Открыть папку"),
                    Vec2::new(136.0, 36.0),
                )
                .clicked()
            {
                let _ = Command::new("explorer.exe").arg(&app_dir).spawn();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (cta_label, enabled) = match page {
                    Page::Welcome => (tr("Continue", "Продолжить"), license_accepted),
                    Page::Review => (tr("Install", "Установить"), true),
                    Page::Failed => (tr("Retry", "Повторить"), true),
                    Page::Complete => (tr("Finish", "Готово"), true),
                    _ => (tr("Continue", "Продолжить"), true),
                };
                let btn = draw_primary_button(ui, cta_label, Vec2::new(148.0, 36.0), enabled);
                if btn.clicked() && enabled {
                    footer_action = match page {
                        Page::Welcome => FooterAction::Switch(Page::Components),
                        Page::Components => FooterAction::Switch(Page::Location),
                        Page::Location => FooterAction::Switch(Page::Appearance),
                        Page::Appearance => FooterAction::Switch(if mcp_enabled {
                            Page::Clients
                        } else {
                            Page::Review
                        }),
                        Page::Clients => FooterAction::Switch(Page::Review),
                        Page::Review | Page::Failed => FooterAction::Install,
                        Page::Complete => FooterAction::Finish,
                        Page::Installing => FooterAction::None,
                    };
                }
            });
        });

        match footer_action {
            FooterAction::None => false,
            FooterAction::Switch(Page::Review) if page == Page::Clients => {
                if let Mode::Install { plan, .. } = &self.mode
                    && let Err(err) = plan.validate()
                {
                    self.error = err.to_string();
                } else {
                    self.switch_page(ui.ctx(), Page::Review);
                }
                false
            }
            FooterAction::Switch(next) => {
                self.switch_page(ui.ctx(), next);
                false
            }
            FooterAction::Install => {
                self.start_install(ui.ctx());
                false
            }
            FooterAction::Finish => {
                if let Mode::Install { plan, .. } = &self.mode {
                    if plan.launch_after {
                        let _ = Command::new(plan.app.join("Flopr.exe"))
                            .creation_flags(0x0000_0008)
                            .spawn();
                    }
                    if plan.demo && plan.open_demo_after {
                        let _ = Command::new("explorer.exe")
                            .arg(&plan.demo_dir)
                            .spawn();
                    }
                }
                true
            }
        }
    }
}

impl ApplicationHandler for InstallerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            if let Err(err) = self.init_gpu(event_loop) {
                system::alert_box(&err.to_string(), true);
                self.exit_code = 1;
                event_loop.exit();
                return;
            }
            self.render_frame(event_loop);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let resp = gpu.egui_winit.on_window_event(&gpu.window, &event);
        if resp.repaint {
            gpu.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => {
                if self.page != Page::Installing {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    gpu.surface_config.width = size.width;
                    gpu.surface_config.height = size.height;
                    gpu.surface.configure(&gpu.device, &gpu.surface_config);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }
}

const MANROPE_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Manrope-Regular.ttf");
const MANROPE_SEMIBOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/Manrope-SemiBold.ttf");

fn configure_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Manrope Regular".into(),
        Arc::new(egui::FontData::from_static(MANROPE_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        "Manrope SemiBold".into(),
        Arc::new(egui::FontData::from_static(MANROPE_SEMIBOLD_TTF)),
    );

    let mut headings = fonts.families[&egui::FontFamily::Proportional].clone();
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Manrope Regular".into());
    headings.insert(0, "Manrope Regular".into());
    headings.insert(0, "Manrope SemiBold".into());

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
                .push("Segoe UI".into());
            headings.push("Segoe UI".into());
        }
        if let Ok(data) = fs::read(dir.join("CascadiaMono.ttf")) {
            fonts.font_data.insert(
                "Cascadia Mono".into(),
                Arc::new(egui::FontData::from_owned(data)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "Cascadia Mono".into());
        }
        if let Ok(data) = fs::read(dir.join("seguisym.ttf")) {
            fonts.font_data.insert(
                "Segoe UI Symbol".into(),
                Arc::new(egui::FontData::from_owned(data)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("Segoe UI Symbol".into());
            headings.push("Segoe UI Symbol".into());
        }
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("installer heading".into()), headings);
    ctx.set_fonts(fonts);

    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(11.5));
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(13.5, egui::FontFamily::Name("installer heading".into())),
    );
    let v = &mut style.visuals;
    v.panel_fill = SHELL;
    v.window_fill = PANEL_TINT;
    v.text_edit_bg_color = Some(with_alpha(SHELL, 200));
    v.override_text_color = Some(TEXT);
    v.weak_text_color = Some(MUTED);
    v.selection.bg_fill = with_alpha(widgets::ACCENT, 70);
    v.selection.stroke = Stroke::new(1.0, widgets::ACCENT);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(10);
        w.bg_stroke = Stroke::new(1.0, RIM);
    }
    ctx.set_global_style(style);
}

fn draw_lang_card(
    ui: &mut egui::Ui,
    selected: bool,
    is_ru: bool,
    title: &str,
    sub: &str,
    size: Vec2,
) -> egui::Response {
    let accent = active_accent();
    let ink = on_accent();
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("h"),
        if resp.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel = spring_scalar(
        ui.ctx(),
        resp.id.with("s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        22.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(
            lerp_color(with_alpha(PANEL_TINT, 190), ELEVATED, hov * 0.65),
            with_alpha(accent, 42),
            sel,
        );
        let stroke = lerp_color(RIM, accent, sel.max(hov * 0.5));
        ui.painter().rect(
            rect,
            CornerRadius::same(14),
            fill,
            Stroke::new(if selected { 1.5 } else { 1.0 }, stroke),
            StrokeKind::Inside,
        );
        let flag_rect = Rect::from_min_size(rect.min + Vec2::new(14.0, 13.0), Vec2::new(20.0, 14.0));
        if is_ru {
            draw_flag_ru(ui.painter(), flag_rect);
        } else {
            draw_flag_en(ui.painter(), flag_rect);
        }
        ui.painter().text(
            egui::pos2(flag_rect.right() + 9.0, flag_rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            FontId::new(14.5, egui::FontFamily::Name("installer heading".into())),
            TEXT,
        );
        let sub_galley = ui.painter().layout(
            sub.to_owned(),
            FontId::proportional(11.5),
            MUTED,
            (rect.width() - 28.0).max(80.0),
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 14.0, rect.top() + 33.0),
            sub_galley,
            MUTED,
        );
        if sel > 0.05 {
            let dot = egui::pos2(rect.right() - 16.0, flag_rect.center().y);
            ui.painter().circle_filled(dot, 6.0 * sel, accent);
            ui.painter().circle_filled(dot, 2.2 * sel, ink);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_theme_preview_card(
    ui: &mut egui::Ui,
    selected: bool,
    theme: InitialTheme,
    accent: Color32,
    title: &str,
    sub: &str,
    size: Vec2,
) -> egui::Response {
    let ink = on_accent();
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("h"),
        if resp.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel = spring_scalar(
        ui.ctx(),
        resp.id.with("s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        22.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(
            lerp_color(with_alpha(PANEL_TINT, 195), ELEVATED, hov * 0.65),
            with_alpha(accent, 38),
            sel,
        );
        let stroke = lerp_color(RIM, accent, sel.max(hov * 0.5));
        ui.painter().rect(
            rect,
            CornerRadius::same(14),
            fill,
            Stroke::new(if selected { 1.5 } else { 1.0 }, stroke),
            StrokeKind::Inside,
        );
        let preview = Rect::from_min_size(
            rect.min + Vec2::new(10.0, 10.0),
            Vec2::new(rect.width() - 20.0, 38.0),
        );
        match theme {
            InitialTheme::LiquidGlass => {
                ui.painter().rect_filled(
                    preview,
                    CornerRadius::same(9),
                    lerp_color(Color32::from_rgb(12, 20, 32), accent, 0.22),
                );
                ui.painter().circle_filled(
                    preview.left_top() + Vec2::new(34.0, 14.0),
                    20.0,
                    with_alpha(accent, 70),
                );
                let glass_box = Rect::from_min_size(
                    preview.min + Vec2::new(6.0, 5.0),
                    Vec2::new(42.0, 28.0),
                );
                ui.painter().rect(
                    glass_box,
                    CornerRadius::same(6),
                    with_alpha(Color32::WHITE, 28),
                    Stroke::new(1.0, with_alpha(Color32::WHITE, 95)),
                    StrokeKind::Inside,
                );
                let pill = Rect::from_min_size(
                    preview.right_bottom() - Vec2::new(42.0, 14.0),
                    Vec2::new(34.0, 9.0),
                );
                ui.painter().rect_filled(pill, CornerRadius::same(4), accent);
            }
            InitialTheme::Material3Expressive => {
                ui.painter().rect_filled(
                    preview,
                    CornerRadius::same(9),
                    Color32::from_rgb(18, 20, 25),
                );
                let rail = Rect::from_min_size(
                    preview.min + Vec2::new(5.0, 5.0),
                    Vec2::new(26.0, 28.0),
                );
                ui.painter().rect_filled(
                    rail,
                    CornerRadius::same(6),
                    Color32::from_rgb(32, 36, 44),
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(rail.min + Vec2::new(4.0, 5.0), Vec2::new(18.0, 6.0)),
                    CornerRadius::same(3),
                    accent,
                );
                let main_box = Rect::from_min_size(
                    egui::pos2(rail.right() + 5.0, preview.top() + 5.0),
                    Vec2::new(preview.width() - 41.0, 28.0),
                );
                ui.painter().rect_filled(
                    main_box,
                    CornerRadius::same(6),
                    Color32::from_rgb(28, 31, 38),
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        main_box.max - Vec2::new(32.0, 12.0),
                        Vec2::new(26.0, 8.0),
                    ),
                    CornerRadius::same(4),
                    accent,
                );
            }
        }
        ui.painter().text(
            egui::pos2(rect.left() + 12.0, preview.bottom() + 14.0),
            egui::Align2::LEFT_CENTER,
            title,
            FontId::new(13.5, egui::FontFamily::Name("installer heading".into())),
            TEXT,
        );
        let sub_galley = ui.painter().layout(
            sub.to_owned(),
            FontId::proportional(11.0),
            MUTED,
            (rect.width() - 24.0).max(80.0),
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 12.0, preview.bottom() + 24.0),
            sub_galley,
            MUTED,
        );
        if sel > 0.05 {
            let dot = egui::pos2(rect.right() - 15.0, preview.bottom() + 14.0);
            ui.painter().circle_filled(dot, 5.5 * sel, accent);
            ui.painter().circle_filled(dot, 2.0 * sel, ink);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_accent_chip(
    ui: &mut egui::Ui,
    preset: AccentPreset,
    selected: bool,
) -> egui::Response {
    let [r, g, b] = preset.rgb();
    let swatch = Color32::from_rgb(r, g, b);
    let font = FontId::new(12.5, egui::FontFamily::Name("installer heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(preset.label().to_owned(), font.clone(), TEXT);
    let w = galley.size().x + 40.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), egui::Sense::click());
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("h"),
        if resp.hovered() { 1.0 } else { 0.0 },
        400.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel = spring_scalar(
        ui.ctx(),
        resp.id.with("s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        22.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(
            lerp_color(with_alpha(PANEL_TINT, 195), ELEVATED, hov * 0.65),
            with_alpha(swatch, 48),
            sel,
        );
        let stroke = lerp_color(RIM, swatch, sel.max(hov * 0.6));
        ui.painter().rect(
            rect,
            CornerRadius::same(15),
            fill,
            Stroke::new(if selected { 1.5 } else { 1.0 }, stroke),
            StrokeKind::Inside,
        );
        ui.painter().circle_filled(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            6.5 + sel * 1.0,
            swatch,
        );
        ui.painter().text(
            egui::pos2(rect.left() + 27.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            preset.label(),
            font,
            lerp_color(MUTED, TEXT, sel.max(hov * 0.7)),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_component_card(
    ui: &mut egui::Ui,
    selected: bool,
    locked: bool,
    title: &str,
    detail: &str,
    size_label: String,
    size: Vec2,
) -> egui::Response {
    let accent = active_accent();
    let ink = on_accent();
    let sense = if locked {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("h"),
        if !locked && resp.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel = spring_scalar(
        ui.ctx(),
        resp.id.with("s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        22.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(
            lerp_color(with_alpha(PANEL_TINT, 195), ELEVATED, hov * 0.65),
            with_alpha(accent, 36),
            sel,
        );
        let stroke = lerp_color(RIM, accent, sel * 0.85 + hov * 0.35);
        ui.painter().rect(
            rect,
            CornerRadius::same(14),
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let box_rect = Rect::from_min_size(rect.min + Vec2::new(14.0, 16.0), Vec2::splat(16.0));
        ui.painter().rect(
            box_rect,
            CornerRadius::same(5),
            lerp_color(with_alpha(SHELL, 200), accent, sel),
            Stroke::new(1.0, lerp_color(MUTED, accent, sel)),
            StrokeKind::Inside,
        );
        if sel > 0.3 {
            draw_checkmark(ui.painter(), box_rect.shrink(2.0), ink, 1.8);
        }
        let mut title_right_limit = rect.right() - 12.0;
        if !size_label.is_empty() {
            let size_font = FontId::proportional(11.5);
            let size_galley = ui
                .painter()
                .layout_no_wrap(size_label.clone(), size_font.clone(), MUTED);
            title_right_limit = (rect.right() - 20.0 - size_galley.size().x).max(rect.left() + 50.0);
            ui.painter().text(
                egui::pos2(rect.right() - 12.0, rect.top() + 22.0),
                egui::Align2::RIGHT_CENTER,
                size_label,
                size_font,
                if selected { accent } else { MUTED },
            );
        }
        let title_clip = ui.painter().with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 38.0, rect.top()),
            egui::pos2(title_right_limit, rect.bottom()),
        ));
        title_clip.text(
            egui::pos2(rect.left() + 38.0, rect.top() + 22.0),
            egui::Align2::LEFT_CENTER,
            title,
            FontId::new(14.0, egui::FontFamily::Name("installer heading".into())),
            TEXT,
        );
        let detail_galley = ui.painter().layout(
            detail.to_owned(),
            FontId::proportional(12.0),
            MUTED,
            (rect.width() - 50.0).max(80.0),
        );
        ui.painter().galley(
            egui::pos2(rect.left() + 38.0, rect.top() + 36.0),
            detail_galley,
            MUTED,
        );
    }
    if locked {
        resp
    } else {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

fn draw_client_card(
    ui: &mut egui::Ui,
    selected: bool,
    title: &str,
    hint: &str,
    badge: &str,
    size: Vec2,
) -> egui::Response {
    let accent = active_accent();
    let ink = on_accent();
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("h"),
        if resp.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let sel = spring_scalar(
        ui.ctx(),
        resp.id.with("s"),
        if selected { 1.0 } else { 0.0 },
        360.0,
        22.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(
            lerp_color(with_alpha(PANEL_TINT, 190), ELEVATED, hov * 0.6),
            with_alpha(accent, 38),
            sel,
        );
        ui.painter().rect(
            rect,
            CornerRadius::same(13),
            fill,
            Stroke::new(1.0, lerp_color(RIM, accent, sel.max(hov * 0.5))),
            StrokeKind::Inside,
        );
        let dot = egui::pos2(rect.left() + 18.0, rect.center().y);
        ui.painter().circle(
            dot,
            7.0,
            lerp_color(with_alpha(SHELL, 200), accent, sel),
            Stroke::new(1.0, lerp_color(MUTED, accent, sel)),
        );
        if sel > 0.3 {
            draw_checkmark(
                ui.painter(),
                Rect::from_center_size(dot, Vec2::splat(9.0)),
                ink,
                1.6,
            );
        }
        let mut title_right_limit = rect.right() - 12.0;
        if !badge.is_empty() {
            let badge_font = FontId::proportional(11.0);
            let badge_galley = ui
                .painter()
                .layout_no_wrap(badge.to_owned(), badge_font.clone(), SUCCESS);
            title_right_limit = (rect.right() - 20.0 - badge_galley.size().x).max(rect.left() + 50.0);
            ui.painter().text(
                egui::pos2(rect.right() - 12.0, rect.top() + 18.0),
                egui::Align2::RIGHT_CENTER,
                badge,
                badge_font,
                SUCCESS,
            );
        }
        let title_clip = ui.painter().with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 34.0, rect.top()),
            egui::pos2(title_right_limit, rect.bottom()),
        ));
        title_clip.text(
            egui::pos2(rect.left() + 34.0, rect.top() + 18.0),
            egui::Align2::LEFT_CENTER,
            title,
            FontId::new(13.5, egui::FontFamily::Name("installer heading".into())),
            TEXT,
        );
        let hint_clip = ui.painter().with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 34.0, rect.top()),
            egui::pos2(rect.right() - 12.0, rect.bottom()),
        ));
        hint_clip.text(
            egui::pos2(rect.left() + 34.0, rect.top() + 38.0),
            egui::Align2::LEFT_CENTER,
            hint,
            FontId::proportional(11.0),
            MUTED,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_path_row(
    ui: &mut egui::Ui,
    label: &str,
    path: &mut PathBuf,
    is_file: bool,
    browse_label: &str,
    dialog_title: &str,
) {
    ui.label(RichText::new(label).strong().color(TEXT));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let mut text = path.to_string_lossy().into_owned();
        let edit_w = (ui.available_width() - 116.0).max(160.0);
        if ui
            .add_sized(
                Vec2::new(edit_w, 34.0),
                egui::TextEdit::singleline(&mut text).align(egui::Align2::LEFT_CENTER),
            )
            .changed()
        {
            *path = PathBuf::from(text);
        }
        if draw_tonal_button(ui, browse_label, Vec2::new(104.0, 34.0)).clicked() {
            let picked = if is_file {
                system::browse_config_file(path, dialog_title)
            } else {
                system::browse_folder(path, dialog_title)
            };
            if let Some(chosen) = picked {
                *path = chosen;
            }
        }
    });
}

fn review_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).small().color(MUTED));
    ui.label(RichText::new(value).color(TEXT));
    ui.add_space(8.0);
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 KB".to_owned();
    }
    if bytes < 1024 * 1024 {
        let kb = (bytes as f64 / 1024.0).ceil().max(1.0);
        return format!("{kb:.0} KB");
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{LANG_SWAP_AT, LANG_TOTAL_DUR, apply_lang_text_transition};

    fn collect_text_opacities(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Pos2, f32)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Pos2, f32)>) {
            match shape {
                egui::Shape::Text(ts) => {
                    out.push((ts.visual_bounding_rect().center(), ts.opacity_factor));
                }
                egui::Shape::Vec(children) => {
                    for child in children {
                        walk(child, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn manrope_fonts_load_and_shape_cyrillic_and_latin() {
        let ctx = egui::Context::default();
        configure_style(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let body_galley = ui.painter().layout_no_wrap(
                "Подключение ИИ-клиентов и навыков — Flopr · ёЁ".to_owned(),
                FontId::proportional(13.5),
                TEXT,
            );
            let head_galley = ui.painter().layout_no_wrap(
                "Установка Flopr · ёЁ".to_owned(),
                FontId::new(20.0, egui::FontFamily::Name("installer heading".into())),
                TEXT,
            );
            assert!(body_galley.mesh_bounds.width() > 20.0);
            assert!(body_galley.mesh_bounds.height() > 5.0);
            assert!(head_galley.mesh_bounds.width() > 20.0);
            assert!(head_galley.mesh_bounds.height() > 5.0);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn lang_text_transition_fades_out_swaps_and_excludes_toggle() {
        let ctx = egui::Context::default();
        configure_style(&ctx);
        let exclude = Rect::from_min_size(egui::pos2(10.0, 400.0), Vec2::new(140.0, 30.0));
        let build_shapes = || {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.painter().text(
                    egui::pos2(80.0, 60.0),
                    egui::Align2::LEFT_TOP,
                    "Welcome to Flopr",
                    FontId::proportional(16.0),
                    TEXT,
                );
                ui.painter().text(
                    exclude.center(),
                    egui::Align2::CENTER_CENTER,
                    "RU  EN",
                    FontId::proportional(12.5),
                    TEXT,
                );
            });
            out.textures_delta.clear();
            out.shapes
        };

        let mut at_start = build_shapes();
        apply_lang_text_transition(&mut at_start, Vec2::new(940.0, 624.0), 0.0, false, Some(exclude));
        let start_ops = collect_text_opacities(&at_start);
        assert!(start_ops.iter().all(|(_, a)| (*a - 1.0).abs() < 1e-4));

        let mut at_swap = build_shapes();
        apply_lang_text_transition(
            &mut at_swap,
            Vec2::new(940.0, 624.0),
            LANG_SWAP_AT,
            false,
            Some(exclude),
        );
        let swap_ops = collect_text_opacities(&at_swap);
        let (body_pos, body_a) = swap_ops[0];
        let (toggle_pos, toggle_a) = swap_ops[1];
        assert!(body_pos.y < 100.0);
        assert!(body_a <= 0.001, "expected body text faded out at swap, got {body_a}");
        assert!(exclude.contains(toggle_pos));
        assert!((toggle_a - 1.0).abs() < 1e-4, "excluded toggle text must stay opaque");

        let mut at_end = build_shapes();
        apply_lang_text_transition(
            &mut at_end,
            Vec2::new(940.0, 624.0),
            LANG_TOTAL_DUR,
            true,
            Some(exclude),
        );
        let end_ops = collect_text_opacities(&at_end);
        assert!(end_ops.iter().all(|(_, a)| (*a - 1.0).abs() < 1e-4));
    }
}
