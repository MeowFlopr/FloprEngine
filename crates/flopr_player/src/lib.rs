use flopr_audio::AudioEngine;
use flopr_core::{EngineWorld, LogLevel, WindowCommand};
use flopr_render::{RenderOptions, SceneRenderer};
use flopr_script::ScriptHost;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

struct PlayerGpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    renderer: SceneRenderer,
}

pub enum PlayerSource {
    ProjectDir(PathBuf),
    PackFile(PathBuf),
    PackBytes(Vec<u8>),
}

pub struct PlayerApp {
    pub world: EngineWorld,
    scripts: ScriptHost,
    audio: AudioEngine,
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    gilrs: Option<gilrs::Gilrs>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    gamepad_ids: Vec<gilrs::GamepadId>,
    primary_touch_id: Option<u64>,
    gpu: Option<PlayerGpu>,
    last_frame: Instant,
    accum_dt: f32,
}

impl PlayerApp {
    pub fn new(source: PlayerSource) -> Self {
        let audio = AudioEngine::new();
        let mut world = EngineWorld::new();
        if let Some(err) = audio.init_error() {
            eprintln!("[audio] {err}");
            world.log(LogLevel::Warn, "audio", err.to_string());
        }
        let mut scripts = ScriptHost::new();
        let res = match &source {
            PlayerSource::ProjectDir(p) => world.open_project(p),
            PlayerSource::PackFile(p) => world.open_pack(p),
            PlayerSource::PackBytes(bytes) => world.open_pack_bytes(bytes),
        };
        if let Err(err) = res {
            let label = match &source {
                PlayerSource::ProjectDir(p) | PlayerSource::PackFile(p) => p.display().to_string(),
                PlayerSource::PackBytes(bytes) => format!("embedded pack ({} bytes)", bytes.len()),
            };
            world.log(
                LogLevel::Error,
                "player",
                format!("Failed to open {label}: {err}"),
            );
        } else {
            scripts.reload_if_changed(&mut world);
        }
        world.playing = true;
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        let gilrs = gilrs::Gilrs::new().ok();
        Self {
            world,
            scripts,
            audio,
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            gilrs,
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            gamepad_ids: Vec::new(),
            primary_touch_id: None,
            gpu: None,
            last_frame: Instant::now(),
            accum_dt: 0.0,
        }
    }

    fn init_gpu(&mut self, event_loop: &ActiveEventLoop) {
        let title = self
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("FloprPlayer");
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes().with_title(title);
        #[cfg(not(target_os = "android"))]
        {
            let (win_w, win_h, fullscreen) = self
                .world
                .project_config
                .as_ref()
                .map(|c| (c.window_size[0].max(320), c.window_size[1].max(240), c.fullscreen))
                .unwrap_or((1280, 720, false));
            attrs = attrs
                .with_inner_size(winit::dpi::LogicalSize::new(win_w as f64, win_h as f64))
                .with_window_icon(build_window_icon());
            if fullscreen {
                attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                self.world
                    .log(LogLevel::Error, "player", format!("create_window failed: {err}"));
                return;
            }
        };

        let instance = wgpu::Instance::default();
        let surface = match instance.create_surface(Arc::clone(&window)) {
            Ok(s) => s,
            Err(err) => {
                self.world
                    .log(LogLevel::Error, "player", format!("create_surface failed: {err}"));
                return;
            }
        };
        let Some(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .ok() else {
            self.world
                .log(LogLevel::Error, "player", "No compatible GPU adapter found");
            return;
        };

        let (device, queue) = match pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("flopr_player_device"),
            ..Default::default()
        })) {
            Ok(dq) => dq,
            Err(err) => {
                self.world
                    .log(LogLevel::Error, "player", format!("request_device failed: {err}"));
                return;
            }
        };

        let size = window.inner_size();
        self.world.viewport_size = [size.width.max(1), size.height.max(1)];
        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .unwrap_or(wgpu::TextureFormat::Rgba8UnormSrgb);
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Opaque);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: if self.world.vsync {
                wgpu::PresentMode::AutoVsync
            } else {
                wgpu::PresentMode::AutoNoVsync
            },
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &surface_config);

        let renderer = SceneRenderer::new(&device, &queue, surface_format);
        self.gpu = Some(PlayerGpu {
            window,
            surface,
            device,
            queue,
            surface_config,
            renderer,
        });
    }

    fn step_simulation(&mut self, fixed_dt: f32) {
        self.scripts.step_world(&mut self.world, fixed_dt);

        let cmds = self.world.take_audio_commands();
        let errs = self.audio.process_commands_with_pack(
            self.world.project_root.as_deref(),
            self.world.asset_pack.as_deref(),
            cmds,
        );
        for e in errs {
            self.world.log(LogLevel::Warn, "audio", e);
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.1);
        self.last_frame = now;

        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        if let Some(gilrs) = &mut self.gilrs {
            poll_gilrs_into_input(gilrs, &mut self.gamepad_ids, &mut self.world.input);
        }

        self.world.input.mouse_world =
            self.world
                .screen_to_world_2d(self.world.input.mouse_pos, self.world.viewport_size, None);

        let fixed_dt = self
            .world
            .project_config
            .as_ref()
            .map(|c| c.fixed_dt)
            .unwrap_or(1.0 / 60.0);
        self.accum_dt += dt;
        let mut steps = 0;
        while self.accum_dt >= fixed_dt && steps < 4 {
            self.step_simulation(fixed_dt);
            self.accum_dt -= fixed_dt;
            steps += 1;
        }

        let Some(mut gpu) = self.gpu.take() else {
            return;
        };

        let win_cmds = self.world.take_window_commands();
        for cmd in win_cmds {
            match cmd {
                WindowCommand::SetFullscreen(on) => {
                    self.world.fullscreen = on;
                    #[cfg(not(target_os = "android"))]
                    {
                        let mode = if on {
                            Some(winit::window::Fullscreen::Borderless(None))
                        } else {
                            None
                        };
                        gpu.window.set_fullscreen(mode);
                    }
                }
                WindowCommand::SetWindowSize(_w, _h) => {
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = gpu.window.request_inner_size(winit::dpi::LogicalSize::new(
                            _w.max(320) as f64,
                            _h.max(240) as f64,
                        ));
                    }
                }
                WindowCommand::SetVsync(on) => {
                    self.world.vsync = on;
                    gpu.surface_config.present_mode = if on {
                        wgpu::PresentMode::AutoVsync
                    } else {
                        wgpu::PresentMode::AutoNoVsync
                    };
                    gpu.surface.configure(&gpu.device, &gpu.surface_config);
                }
                WindowCommand::SetCursorVisible(_vis) => {
                    #[cfg(not(target_os = "android"))]
                    gpu.window.set_cursor_visible(_vis);
                }
                WindowCommand::SetCursorLocked(_locked) => {
                    #[cfg(not(target_os = "android"))]
                    {
                        if _locked {
                            if gpu
                                .window
                                .set_cursor_grab(winit::window::CursorGrabMode::Locked)
                                .is_err()
                            {
                                let _ = gpu
                                    .window
                                    .set_cursor_grab(winit::window::CursorGrabMode::Confined);
                            }
                        } else {
                            let _ = gpu.window.set_cursor_grab(winit::window::CursorGrabMode::None);
                        }
                    }
                }
            }
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                self.gpu = Some(gpu);
                return;
            }
            _ => {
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
                label: Some("player_frame_encoder"),
            });

        gpu.renderer.render_world(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &frame_view,
            gpu.surface_config.width,
            gpu.surface_config.height,
            &self.world,
            RenderOptions {
                show_grid: false,
                show_colliders: false,
                show_camera_bounds: false,
                show_ui: true,
                ..Default::default()
            },
        );

        gpu.queue.submit(Some(encoder.finish()));
        gpu.queue.present(frame);
        gpu.window.request_redraw();
        self.gpu = Some(gpu);
    }
}

impl ApplicationHandler for PlayerApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.last_frame = Instant::now();
        if self.gpu.is_none() {
            self.init_gpu(event_loop);
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.world.input.pressed_keys.clear();
        self.world.input.mouse_buttons.clear();
        self.world.input.clear_touches();
        self.primary_touch_id = None;
        #[cfg(target_os = "android")]
        {
            self.gpu = None;
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.world.input.pressed_keys.clear();
                self.world.input.mouse_buttons.clear();
                self.world.input.clear_touches();
                self.primary_touch_id = None;
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.surface_config.width = new_size.width;
                        gpu.surface_config.height = new_size.height;
                        self.world.viewport_size = [new_size.width, new_size.height];
                        gpu.surface.configure(&gpu.device, &gpu.surface_config);
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        text,
                        ..
                    },
                ..
            } => {
                #[cfg(not(target_os = "android"))]
                if code == KeyCode::F11 && state == ElementState::Pressed && !repeat {
                    if let Some(gpu) = &self.gpu {
                        let next = if gpu.window.fullscreen().is_some() {
                            None
                        } else {
                            Some(winit::window::Fullscreen::Borderless(None))
                        };
                        gpu.window.set_fullscreen(next);
                    }
                }
                if state == ElementState::Pressed
                    && let Some(txt) = text
                {
                    for ch in txt.chars() {
                        self.world.input.push_typed_char(ch);
                    }
                }
                if let Some(name) = keycode_to_name(code) {
                    self.world
                        .input
                        .set_key_down(name, state == ElementState::Pressed);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let mp = [position.x as f32, position.y as f32];
                self.world.input.mouse_pos = mp;
                self.world.input.mouse_world =
                    self.world
                        .screen_to_world_2d(mp, self.world.viewport_size, None);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let btn = match button {
                    MouseButton::Left => Some("left"),
                    MouseButton::Right => Some("right"),
                    MouseButton::Middle => Some("middle"),
                    _ => None,
                };
                if let Some(name) = btn {
                    self.world
                        .input
                        .set_mouse_button(name, state == ElementState::Pressed);
                }
            }
            WindowEvent::Touch(touch) => {
                let pos = [touch.location.x as f32, touch.location.y as f32];
                let world_pos = self
                    .world
                    .screen_to_world_2d(pos, self.world.viewport_size, None);
                match touch.phase {
                    TouchPhase::Started => {
                        self.world.input.on_touch_start(touch.id, pos, world_pos);
                        if self.primary_touch_id.is_none() {
                            self.primary_touch_id = Some(touch.id);
                            self.world.input.mouse_pos = pos;
                            self.world.input.mouse_world = world_pos;
                            self.world.input.set_mouse_button("left", true);
                        }
                    }
                    TouchPhase::Moved => {
                        self.world.input.on_touch_move(touch.id, pos, world_pos);
                        if self.primary_touch_id == Some(touch.id) {
                            self.world.input.mouse_pos = pos;
                            self.world.input.mouse_world = world_pos;
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        self.world.input.on_touch_end(touch.id, pos, world_pos);
                        if self.primary_touch_id == Some(touch.id) {
                            self.primary_touch_id = None;
                            self.world.input.mouse_pos = pos;
                            self.world.input.mouse_world = world_pos;
                            self.world.input.set_mouse_button("left", false);
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32 / 40.0,
                };
                self.world.input.mouse_wheel += y;
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
                if self.world.quit_requested {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.world.quit_requested {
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

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn pad_index_for(ids: &mut Vec<gilrs::GamepadId>, id: gilrs::GamepadId) -> usize {
    if let Some(idx) = ids.iter().position(|&x| x == id) {
        idx
    } else {
        ids.push(id);
        ids.len() - 1
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn poll_gilrs_into_input(
    gilrs: &mut gilrs::Gilrs,
    gamepad_ids: &mut Vec<gilrs::GamepadId>,
    input: &mut flopr_core::InputState,
) {
    while let Some(gilrs::Event { id, event, .. }) = gilrs.next_event() {
        let pad_idx = pad_index_for(gamepad_ids, id);
        match event {
            gilrs::EventType::ButtonPressed(btn, _) => {
                if let Some(name) = gilrs_button_name(btn) {
                    input.set_gamepad_button_for(pad_idx, name, true);
                }
            }
            gilrs::EventType::ButtonReleased(btn, _) => {
                if let Some(name) = gilrs_button_name(btn) {
                    input.set_gamepad_button_for(pad_idx, name, false);
                }
            }
            gilrs::EventType::AxisChanged(axis, val, _) => {
                if let Some(name) = gilrs_axis_name(axis) {
                    input.set_gamepad_axis_for(pad_idx, name, val);
                }
            }
            gilrs::EventType::ButtonChanged(btn, val, _) => match btn {
                gilrs::Button::LeftTrigger2 => {
                    input.set_gamepad_axis_for(pad_idx, "left_trigger", val)
                }
                gilrs::Button::RightTrigger2 => {
                    input.set_gamepad_axis_for(pad_idx, "right_trigger", val)
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn gilrs_button_name(btn: gilrs::Button) -> Option<&'static str> {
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

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn gilrs_axis_name(axis: gilrs::Axis) -> Option<&'static str> {
    match axis {
        gilrs::Axis::LeftStickX => Some("left_x"),
        gilrs::Axis::LeftStickY => Some("left_y"),
        gilrs::Axis::RightStickX => Some("right_x"),
        gilrs::Axis::RightStickY => Some("right_y"),
        gilrs::Axis::LeftZ => Some("left_trigger"),
        gilrs::Axis::RightZ => Some("right_trigger"),
        _ => None,
    }
}

#[cfg(not(target_os = "android"))]
fn build_window_icon() -> Option<winit::window::Icon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let xf = x as f32;
            let yf = y as f32;
            let bar1 = (8.0..=14.0).contains(&yf)
                && xf >= (10.0 - (yf - 8.0) * 0.5)
                && xf <= (25.0 - (yf - 8.0) * 0.5);
            let bar2 = (18.0..=24.0).contains(&yf)
                && xf >= (6.0 - (yf - 18.0) * 0.5)
                && xf <= (19.0 - (yf - 18.0) * 0.5);
            if bar1 || bar2 {
                rgba[idx] = 157;
                rgba[idx + 1] = 130;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 20;
                rgba[idx + 1] = 24;
                rgba[idx + 2] = 36;
                rgba[idx + 3] = 255;
            }
        }
    }
    winit::window::Icon::from_rgba(rgba, size, size).ok()
}

#[cfg(not(target_os = "android"))]
fn resolve_default_source() -> PlayerSource {
    if let Ok(cwd) = std::env::current_dir() {
        let fpk = cwd.join("game.fpk");
        if fpk.is_file() {
            return PlayerSource::PackFile(fpk);
        }
        if cwd.join("project.ron").exists() {
            return PlayerSource::ProjectDir(cwd);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let fpk = dir.join("game.fpk");
            if fpk.is_file() {
                return PlayerSource::PackFile(fpk);
            }
            if dir.join("project.ron").exists() {
                return PlayerSource::ProjectDir(dir.to_path_buf());
            }
        }
    }
    PlayerSource::ProjectDir(PathBuf::from("projects/demo_sandbox"))
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    let args: Vec<String> = std::env::args().collect();
    let mut source: Option<PlayerSource> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--project" && i + 1 < args.len() {
            source = Some(PlayerSource::ProjectDir(PathBuf::from(&args[i + 1])));
            i += 2;
        } else if args[i] == "--pack" && i + 1 < args.len() {
            source = Some(PlayerSource::PackFile(PathBuf::from(&args[i + 1])));
            i += 2;
        } else {
            i += 1;
        }
    }

    let resolved = source.unwrap_or_else(resolve_default_source);
    let mut app = PlayerApp::new(resolved);
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let _ = event_loop.run_app(&mut app);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: android_activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let mut pack_bytes = Vec::new();
    if let Some(mut asset) = app.asset_manager().open(c"game.fpk") {
        let _ = std::io::Read::read_to_end(&mut asset, &mut pack_bytes);
    }
    let data_dir = app.internal_data_path();
    let mut player = PlayerApp::new(PlayerSource::PackBytes(pack_bytes));
    player.world.user_data_dir = data_dir;
    if let Ok(event_loop) = EventLoop::builder().with_android_app(app).build() {
        event_loop.set_control_flow(ControlFlow::Poll);
        let _ = event_loop.run_app(&mut player);
    }
}
