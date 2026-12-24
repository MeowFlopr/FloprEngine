//! Headless engine runtime and JSON-RPC stdio MCP server for scene authoring, simulation, previews, anti-slop audits, and project export.

use flopr_audio::AudioEngine;
use flopr_core::{EngineWorld, LogLevel, SceneData};
use flopr_render::SceneRenderer;
use flopr_script::ScriptHost;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod activity;
mod android_export;
mod anti_slop;
mod api_docs;
mod audio_assets;
mod batch;
mod character_quality;
mod composite;
mod design_pipeline;
mod entity_patch;
mod floorplan;
mod gameplay;
mod handlers_project;
mod handlers_scene;
mod model_review;
mod native_export;
mod parse_helpers;
mod playtest;
#[cfg(test)]
mod playtest_regressions;
mod plugin_tools;
mod preview3d;
mod project_checks;
pub mod registry;
mod schemas;
mod sim_seq;
mod spatial;
mod ui_presets;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_assets;
mod tools3d;
mod tools_video;
mod ui_patch;
mod validate3d;
mod wasm_export;
mod win_icon;

pub use schemas::{McpToolset, mcp_tool_definitions, mcp_tool_definitions_for};

pub(crate) use entity_patch::{
    apply_entity_patch, apply_entity_patch_with_warnings, apply_scene_settings_patch,
    apply_tilemap_ops, spawn_entity_from_value, spawn_entity_from_value_with_warnings,
};
pub(crate) use parse_helpers::{
    asset_exists_in_world, json_to_script_value, parse_color, parse_vec2, parse_vec3,
    parse_view_mode, require_str,
};
pub(crate) use flopr_core::EntityData;

static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_temp_seq() -> u64 {
    TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn write_temp_png_and_encode(prefix: &str, png_bytes: &[u8]) -> Result<String, String> {
    let dir = std::env::temp_dir().join("flopr_mcp_tmp");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{prefix}_{}_{}.png", std::process::id(), next_temp_seq()));
    let _guard = TempFileGuard(path.clone());
    fs::write(&path, png_bytes).map_err(|e| e.to_string())?;
    let read_back = fs::read(&path).map_err(|e| e.to_string())?;
    Ok(encode_base64(&read_back))
}

pub(crate) fn ui_transition_ms(value: &Value) -> Result<u16, String> {
    value
        .as_u64()
        .and_then(|v| u16::try_from(v).ok())
        .ok_or_else(|| "transition_ms must be an integer from 0 to 65535".into())
}

pub fn default_standalone_output_dir() -> PathBuf {
    if let Ok(val) = std::env::var("FLOPR_EXPORT_DIR") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let base = PathBuf::from(home);
        let docs = base.join("Documents");
        if docs.is_dir() || cfg!(windows) {
            return docs.join("FloprExports");
        }
        return base.join("FloprExports");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("FloprExports")
}

pub(crate) fn optional_output_dir(args: &Value) -> Option<&str> {
    args.get("output_dir").and_then(|v| v.as_str())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub tool: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    pub result: Value,
    pub error: Option<String>,
    pub screenshot_png_base64: Option<String>,
}

pub struct EngineRuntime {
    pub world: EngineWorld,
    pub scripts: ScriptHost,
    pub audio: AudioEngine,
    pub editor_snapshot: Option<(SceneData, Option<PathBuf>)>,
}

impl Default for EngineRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineRuntime {
    pub fn new() -> Self {
        Self {
            world: EngineWorld::new(),
            scripts: ScriptHost::new(),
            audio: AudioEngine::new(),
            editor_snapshot: None,
        }
    }

    pub fn new_headless() -> Self {
        Self {
            world: EngineWorld::new(),
            scripts: ScriptHost::new(),
            audio: AudioEngine::new_silent(),
            editor_snapshot: None,
        }
    }

    pub fn open_project(&mut self, root: impl AsRef<Path>) -> Result<(), String> {
        self.audio.stop_all();
        self.world
            .open_project(root)
            .map_err(|e| e.to_string())?;
        self.scripts.invalidate_all();
        self.scripts.reload_if_changed(&mut self.world);
        self.editor_snapshot = None;
        Ok(())
    }

    pub fn start_play(&mut self) {
        if !self.world.playing {
            self.editor_snapshot = Some((
                self.world.to_scene_data(),
                self.world.active_scene_path.clone(),
            ));
            self.scripts.reset_runtime();
            self.world.globals.clear();
            self.world.quests.clear();
            self.world.seed_quests_from_ecs();
            self.world.pending_events.clear();
            self.world.pending_scene_load = None;
            self.world.pending_audio.clear();
            self.world.pending_window.clear();
            self.world.cursor_locked = false;
            self.world.cursor_visible = true;
            self.world.clicked_ui_buttons.clear();
            let prompt_ui = self.world.interact_prompt_ui.clone();
            self.world.clear_runtime_events();
            self.world.interact_prompt_ui = prompt_ui;
            self.world.playing = true;
            self.world.log(LogLevel::Info, "runtime", "Play started");
        }
    }

    pub fn stop_play(&mut self) {
        if self.world.playing {
            self.world.playing = false;
            self.audio.stop_all();
            self.world.quests.clear();
            if let Some((snap, path)) = self.editor_snapshot.take() {
                self.world.load_scene_data(&snap);
                self.world.active_scene_path = path;
            }
            self.world.scene_transition = None;
            self.world.pending_scene_transition = None;
            let prompt_ui = self.world.interact_prompt_ui.clone();
            self.scripts.reset_runtime();
            self.world.input.injected_keys.clear();
            self.world.input.injected_mouse.clear();
            self.world.globals.clear();
            self.world.pending_events.clear();
            self.world.pending_scene_load = None;
            self.world.pending_audio.clear();
            self.world.pending_window.clear();
            self.world.cursor_locked = false;
            self.world.cursor_visible = true;
            self.world.clicked_ui_buttons.clear();
            self.world.clear_runtime_events();
            self.world.interact_prompt_ui = prompt_ui;
            self.world
                .log(LogLevel::Info, "runtime", "Play stopped and scene restored");
        }
    }

    pub fn step_one_frame(&mut self, dt: f32) {
        self.scripts.step_world(&mut self.world, dt);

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

    pub fn execute_tool(
        &mut self,
        tool: &str,
        args: &Value,
        gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
    ) -> IpcResponse {
        match self.execute_tool_inner(tool, args, gpu) {
            Ok((result, png_b64)) => IpcResponse {
                ok: true,
                result,
                error: None,
                screenshot_png_base64: png_b64,
            },
            Err(err) => IpcResponse {
                ok: false,
                result: Value::Null,
                error: Some(err),
                screenshot_png_base64: None,
            },
        }
    }

    fn execute_tool_inner(
        &mut self,
        tool: &str,
        args: &Value,
        gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
    ) -> Result<(Value, Option<String>), String> {
        if let Some(res) = handlers_project::dispatch(self, tool, args) {
            return res;
        }
        handlers_scene::dispatch(self, tool, args, gpu)
    }

    pub(crate) fn inspect_ui_layout_impl(&self, args: &Value) -> Value {
        handlers_project::inspect_ui_layout_impl(self, args)
    }

    pub(crate) fn resolve_project_path(&self, rel: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(rel);
        if p.is_absolute() {
            return Ok(p);
        }
        let root = self
            .world
            .project_root
            .as_ref()
            .ok_or_else(|| String::from("No project loaded"))?;
        Ok(root.join(p))
    }

    pub(crate) fn resolve_generator_output_path(
        &self,
        rel: &str,
        category: &str,
        output_dir: Option<&str>,
    ) -> Result<PathBuf, String> {
        let trimmed = rel.trim();
        if trimmed.is_empty() {
            return Err(String::from("path must not be empty"));
        }
        let p = PathBuf::from(trimmed);
        if p.is_absolute() {
            return Ok(p);
        }
        if let Some(dir) = output_dir.map(str::trim).filter(|s| !s.is_empty()) {
            return Ok(PathBuf::from(dir).join(p));
        }
        if let Some(root) = &self.world.project_root {
            return Ok(root.join(p));
        }
        Ok(default_standalone_output_dir().join(category).join(p))
    }
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
