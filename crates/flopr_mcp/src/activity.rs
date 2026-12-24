use crate::IpcResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_RECENT_ACTIONS: usize = 120;
const STALE_SESSION_PRUNE_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpSessionMode {
    Headless,
    LiveIpc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpActionCategory {
    Project,
    Scene,
    Entity,
    Script,
    Asset,
    Simulation,
    Export,
    Inspect,
}

impl McpActionCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Project => "PROJECT",
            Self::Scene => "SCENE",
            Self::Entity => "ENTITY",
            Self::Script => "SCRIPT",
            Self::Asset => "ASSET",
            Self::Simulation => "SIM",
            Self::Export => "EXPORT",
            Self::Inspect => "INSPECT",
        }
    }

    pub fn is_edit(self) -> bool {
        matches!(
            self,
            Self::Project | Self::Scene | Self::Entity | Self::Script | Self::Asset
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpActivityEntry {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub tool: String,
    pub category: McpActionCategory,
    pub summary: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub ok: bool,
    pub duration_ms: u64,
    #[serde(default)]
    pub project_root: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub scene_name: Option<String>,
    #[serde(default)]
    pub mutates_disk: bool,
    #[serde(default)]
    pub mutated_asset_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSessionSnapshot {
    pub session_id: String,
    pub pid: u32,
    pub mode: McpSessionMode,
    #[serde(default)]
    pub ipc_addr: Option<String>,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
    pub active: bool,
    #[serde(default)]
    pub busy_tool: Option<String>,
    #[serde(default)]
    pub project_root: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub scene_name: Option<String>,
    #[serde(default)]
    pub project_created: bool,
    pub total_actions: u64,
    #[serde(default)]
    pub recent_actions: Vec<McpActivityEntry>,
}

#[derive(Debug, Clone)]
pub struct ToolSummary {
    pub category: McpActionCategory,
    pub summary: String,
    pub detail: Option<String>,
    pub mutates_disk: bool,
    pub mutated_asset_path: Option<String>,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        unsafe extern "system" {
            fn OpenProcess(
                desired_access: u32,
                inherit_handle: i32,
                process_id: u32,
            ) -> *mut std::ffi::c_void;
            fn GetExitCodeProcess(
                process: *mut std::ffi::c_void,
                exit_code: *mut u32,
            ) -> i32;
            fn CloseHandle(object: *mut std::ffi::c_void) -> i32;
        }
        // SAFETY: OpenProcess returns null on failure; handle is closed before returning.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut exit_code: u32 = 0;
            let ok = GetExitCodeProcess(handle, &mut exit_code);
            let _ = CloseHandle(handle);
            ok != 0 && exit_code == STILL_ACTIVE
        }
    }
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        if std::path::Path::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
        // SAFETY: signal 0 only checks process existence without delivering a signal.
        let rc = unsafe { kill(pid as i32, 0) };
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(1)
    }
    #[cfg(not(any(windows, unix)))]
    {
        true
    }
}

pub fn default_sessions_dir() -> PathBuf {
    crate::registry::user_data_root().join("mcp_sessions")
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn entity_target_label(args: &Value) -> String {
    if let Some(name) = arg_str(args, "name") {
        return name.to_string();
    }
    if let Some(target) = arg_str(args, "target") {
        return target.to_string();
    }
    if let Some(id) = args.get("id").and_then(|v| v.as_u64()) {
        return format!("#{id}");
    }
    String::from("entity")
}

pub fn summarize_mcp_tool(tool: &str, args: &Value, resp: &IpcResponse) -> ToolSummary {
    let mut out = match tool {
        "create_project" => {
            let name = arg_str(args, "name").unwrap_or("NewFloprGame");
            let path = arg_str(args, "path");
            ToolSummary {
                category: McpActionCategory::Project,
                summary: format!("Created project {name}"),
                detail: path.map(ToString::to_string),
                mutates_disk: true,
                mutated_asset_path: None,
            }
        }
        "open_project" => {
            let path = arg_str(args, "path");
            ToolSummary {
                category: McpActionCategory::Project,
                summary: String::from("Opened project"),
                detail: path.map(ToString::to_string),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "set_project_settings" => {
            let mut changed = Vec::new();
            for key in [
                "name",
                "start_scene",
                "default_font",
                "window_size",
                "fullscreen",
                "vsync",
                "ui_reference_size",
                "gravity",
                "input_map",
                "startup",
            ] {
                if args.get(key).is_some() {
                    changed.push(key);
                }
            }
            let detail = if changed.is_empty() {
                None
            } else {
                Some(changed.join(", "))
            };
            ToolSummary {
                category: McpActionCategory::Project,
                summary: String::from("Updated project settings"),
                detail,
                mutates_disk: true,
                mutated_asset_path: None,
            }
        }
        "load_scene" => {
            let path = arg_str(args, "path").unwrap_or("scene");
            let count = resp.result.get("entities").and_then(|v| v.as_u64());
            ToolSummary {
                category: McpActionCategory::Scene,
                summary: format!("Loaded scene {path}"),
                detail: count.map(|n| format!("{n} entities")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "save_scene" => {
            let path = arg_str(args, "path")
                .map(ToString::to_string)
                .or_else(|| {
                    resp.result
                        .get("saved")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string)
                });
            ToolSummary {
                category: McpActionCategory::Scene,
                summary: String::from("Saved scene"),
                detail: path,
                mutates_disk: true,
                mutated_asset_path: None,
            }
        }
        "set_view_mode" => {
            let mode = arg_str(args, "mode").unwrap_or("unknown");
            ToolSummary {
                category: McpActionCategory::Scene,
                summary: format!("Switched view mode to {mode}"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "set_scene_settings" => {
            let mut fields = Vec::new();
            for key in ["light2d_ambient", "post_process", "ambient_color", "light_dir"] {
                if args.get(key).is_some() {
                    fields.push(key);
                }
            }
            ToolSummary {
                category: McpActionCategory::Scene,
                summary: String::from("Updated scene settings"),
                detail: (!fields.is_empty()).then(|| fields.join(", ")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "spawn_entity" => {
            let name = arg_str(args, "name").unwrap_or("Entity");
            let id = resp.result.get("id").and_then(|v| v.as_u64());
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Spawned {name}"),
                detail: id.map(|eid| format!("id {eid}")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "spawn_entities" => {
            let count = resp
                .result
                .get("count")
                .and_then(|v| v.as_u64())
                .or_else(|| {
                    args.get("entities")
                        .and_then(|v| v.as_array())
                        .map(|arr| arr.len() as u64)
                })
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Spawned {count} entities"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "update_entity" => {
            let target = entity_target_label(args);
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Updated {target}"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "update_entities" => {
            let count = resp
                .result
                .get("count")
                .and_then(|v| v.as_u64())
                .or_else(|| {
                    args.get("updates")
                        .and_then(|v| v.as_array())
                        .map(|arr| arr.len() as u64)
                })
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Updated {count} entities"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "despawn_entity" => {
            let target = entity_target_label(args);
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Despawned {target}"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "set_tiles" => {
            let target = entity_target_label(args);
            let total = resp.result.get("tile_count").and_then(|v| v.as_u64());
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Edited tilemap on {target}"),
                detail: total.map(|n| format!("{n} tiles")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "save_prefab" => {
            let path = arg_str(args, "path").unwrap_or("prefab");
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Saved prefab {path}"),
                detail: None,
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "spawn_prefab" | "spawn_plugin_prefab" => {
            let path = arg_str(&resp.result, "path")
                .or_else(|| arg_str(args, "path"))
                .unwrap_or("prefab");
            let name = arg_str(args, "name");
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Spawned prefab {path}"),
                detail: name.map(ToString::to_string),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "read_script" => {
            let path = arg_str(args, "path").unwrap_or("script");
            ToolSummary {
                category: McpActionCategory::Script,
                summary: format!("Read script {path}"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "write_script" => {
            let path = arg_str(args, "path").unwrap_or("script");
            let bytes = arg_str(args, "source").map(|s| s.len());
            ToolSummary {
                category: McpActionCategory::Script,
                summary: format!("Wrote script {path}"),
                detail: bytes.map(|b| format!("{b} bytes")),
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "generate_pixel_sprite" => {
            let path = arg_str(args, "path").unwrap_or("sprite.png");
            let size = match (
                resp.result.get("width").and_then(|v| v.as_u64()),
                resp.result.get("height").and_then(|v| v.as_u64()),
            ) {
                (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                _ => None,
            };
            ToolSummary {
                category: McpActionCategory::Asset,
                summary: format!("Generated pixel sprite {path}"),
                detail: size,
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "generate_art" => {
            let path = arg_str(args, "path").unwrap_or("art.png");
            let size = match (
                resp.result.get("width").and_then(|v| v.as_u64()),
                resp.result.get("height").and_then(|v| v.as_u64()),
            ) {
                (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                _ => None,
            };
            ToolSummary {
                category: McpActionCategory::Asset,
                summary: format!("Generated art {path}"),
                detail: size,
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "generate_sfx" => {
            let path = arg_str(args, "path").unwrap_or("sfx.wav");
            let preset = arg_str(args, "preset");
            ToolSummary {
                category: McpActionCategory::Asset,
                summary: format!("Generated SFX {path}"),
                detail: preset.map(|p| format!("preset {p}")),
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "generate_music" => {
            let path = arg_str(args, "path").unwrap_or("music.wav");
            let genre = arg_str(args, "genre");
            ToolSummary {
                category: McpActionCategory::Asset,
                summary: format!("Generated music {path}"),
                detail: genre.map(|g| format!("genre {g}")),
                mutates_disk: true,
                mutated_asset_path: Some(path.to_string()),
            }
        }
        "set_play_state" => {
            let playing = args
                .get("playing")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: if playing {
                    String::from("Started playtest")
                } else {
                    String::from("Stopped playtest")
                },
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "step_simulation" => {
            let frames = args.get("frames").and_then(|v| v.as_u64()).unwrap_or(1);
            let tick = resp.result.get("tick").and_then(|v| v.as_u64());
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: format!("Stepped simulation {frames} frames"),
                detail: tick.map(|t| format!("tick {t}")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "simulate_input" => {
            let mut parts = Vec::new();
            if args
                .get("clear_all")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                parts.push(String::from("clear"));
            }
            if let Some(key) = arg_str(args, "key") {
                let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
                parts.push(format!("{key} {}", if down { "down" } else { "up" }));
            }
            if let Some(btn) = arg_str(args, "mouse_button") {
                parts.push(format!("mouse {btn}"));
            }
            if args.get("touch_id").is_some() {
                let phase = arg_str(args, "touch_phase").unwrap_or("start");
                parts.push(format!("touch {phase}"));
            }
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: String::from("Simulated input"),
                detail: (!parts.is_empty()).then(|| parts.join(", ")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "screenshot" => {
            let w = resp
                .result
                .get("width")
                .and_then(|v| v.as_u64())
                .or_else(|| args.get("width").and_then(|v| v.as_u64()))
                .unwrap_or(800);
            let h = resp
                .result
                .get("height")
                .and_then(|v| v.as_u64())
                .or_else(|| args.get("height").and_then(|v| v.as_u64()))
                .unwrap_or(600);
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: format!("Captured screenshot ({w}x{h})"),
                detail: resp
                    .result
                    .get("saved_path")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "query_entities" => {
            let count = resp
                .result
                .get("entities")
                .and_then(|v| v.as_array())
                .map(|a| a.len());
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: String::from("Queried entities"),
                detail: count.map(|n| format!("{n} matched")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "list_plugins" => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: String::from("Inspected project plugins"),
            detail: resp.result["load_order"]
                .as_array()
                .map(|order| format!("{} active", order.len())),
            mutates_disk: false,
            mutated_asset_path: None,
        },
        "list_files" | "list_assets" => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: String::from("Listed project files"),
            detail: None,
            mutates_disk: false,
            mutated_asset_path: None,
        },
        "get_project_info" => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: String::from("Read project info"),
            detail: None,
            mutates_disk: false,
            mutated_asset_path: None,
        },
        "get_engine_api" => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: String::from("Inspected engine API"),
            detail: None,
            mutates_disk: false,
            mutated_asset_path: None,
        },
        "validate_project" => {
            let errs = resp
                .result
                .get("error_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: String::from("Validated project"),
                detail: Some(format!("{errs} errors")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "inspect_ui_layout" => {
            let count = resp
                .result
                .get("visible_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: String::from("Inspected UI layout"),
                detail: Some(format!("{count} elements")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "get_logs" => {
            let count = resp
                .result
                .get("logs")
                .and_then(|v| v.as_array())
                .map(|a| a.len());
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: String::from("Read runtime logs"),
                detail: count.map(|n| format!("{n} entries")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "get_globals" => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: String::from("Read globals"),
            detail: None,
            mutates_disk: false,
            mutated_asset_path: None,
        },
        "set_global" => {
            let key = arg_str(args, "key").unwrap_or("global");
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: format!("Set global {key}"),
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "export_game" => {
            let target = arg_str(args, "target").unwrap_or("native");
            ToolSummary {
                category: McpActionCategory::Export,
                summary: format!("Exported game ({target})"),
                detail: resp
                    .result
                    .get("exported_dir")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string),
                mutates_disk: true,
                mutated_asset_path: None,
            }
        }
        "build_ui_screen" => {
            let count = resp
                .result
                .get("spawned_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let preset = arg_str(args, "preset");
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: match preset {
                    Some(p) => format!("Built UI screen ({p})"),
                    None => String::from("Built UI screen"),
                },
                detail: Some(format!("{count} widgets")),
                mutates_disk: args.get("save_scene").is_some(),
                mutated_asset_path: None,
            }
        }
        "build_scene_blueprint" => {
            let count = resp
                .result
                .get("spawned_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let scene = resp
                .result
                .get("scene_name")
                .and_then(|v| v.as_str())
                .unwrap_or("scene");
            ToolSummary {
                category: McpActionCategory::Scene,
                summary: format!("Built scene blueprint '{scene}'"),
                detail: Some(format!("{count} entities")),
                mutates_disk: args.get("save_scene").is_some(),
                mutated_asset_path: None,
            }
        }
        "verify_playtest" => {
            let passed = resp
                .result
                .get("passed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let frames = resp
                .result
                .get("total_frames")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let total = resp
                .result
                .get("assertion_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: if passed {
                    format!("Verified playtest PASS ({total} checks)")
                } else {
                    format!("Verified playtest FAIL ({total} checks)")
                },
                detail: Some(format!("{frames} frames")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "scatter_entities" => {
            let count = resp
                .result
                .get("spawned_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Entity,
                summary: format!("Scattered {count} entities"),
                detail: arg_str(args, "name_prefix").map(ToString::to_string),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "inspect_scene_layout" => {
            let issues = resp
                .result
                .get("issue_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: String::from("Inspected scene layout"),
                detail: Some(format!("{issues} issues")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "set_art_direction" => ToolSummary {
            category: McpActionCategory::Scene,
            summary: String::from("Set art direction contract"),
            detail: arg_str(args, "ui_archetype").map(ToString::to_string),
            mutates_disk: true,
            mutated_asset_path: Some(String::from("art_direction.ron")),
        },
        "set_story_bible" => ToolSummary {
            category: McpActionCategory::Project,
            summary: String::from("Locked story bible"),
            detail: arg_str(args, "title").map(ToString::to_string),
            mutates_disk: true,
            mutated_asset_path: Some(String::from("story_bible.ron")),
        },
        "set_pacing_spec" => ToolSummary {
            category: McpActionCategory::Project,
            summary: String::from("Locked pacing spec"),
            detail: args
                .get("target_playtime_minutes")
                .and_then(|v| v.as_f64())
                .map(|m| format!("{m:.1}m target")),
            mutates_disk: true,
            mutated_asset_path: Some(String::from("pacing_spec.ron")),
        },
        "simulate_pacing" => {
            let passed = resp
                .result
                .get("passed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let median = resp
                .result
                .get("estimated_median_minutes")
                .and_then(|v| v.as_f64());
            ToolSummary {
                category: McpActionCategory::Simulation,
                summary: if passed {
                    String::from("Simulated game pacing (PASS)")
                } else {
                    String::from("Simulated game pacing (ISSUES)")
                },
                detail: median.map(|m| format!("{m:.1}m median")),
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        "audit_slop" => {
            let passed = resp
                .result
                .get("passed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ToolSummary {
                category: McpActionCategory::Inspect,
                summary: if passed {
                    String::from("Audited project quality (PASS)")
                } else {
                    String::from("Audited project quality (ISSUES)")
                },
                detail: None,
                mutates_disk: false,
                mutated_asset_path: None,
            }
        }
        other => ToolSummary {
            category: McpActionCategory::Inspect,
            summary: format!("Called {other}"),
            detail: None,
            mutates_disk: false,
            mutated_asset_path: None,
        },
    };

    if !resp.ok {
        out.mutates_disk = false;
        out.mutated_asset_path = None;
        if let Some(err) = resp.error.as_deref().filter(|s| !s.trim().is_empty()) {
            out.detail = Some(format!("Error: {err}"));
        } else {
            out.detail = Some(String::from("Error: Tool execution failed"));
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
pub fn build_activity_entry(
    seq: u64,
    timestamp_ms: u64,
    tool: &str,
    args: &Value,
    resp: &IpcResponse,
    duration_ms: u64,
    project_root: Option<String>,
    project_name: Option<String>,
    scene_name: Option<String>,
) -> McpActivityEntry {
    let summary = summarize_mcp_tool(tool, args, resp);
    McpActivityEntry {
        seq,
        timestamp_ms,
        tool: tool.to_string(),
        category: summary.category,
        summary: summary.summary,
        detail: summary.detail,
        ok: resp.ok,
        duration_ms,
        project_root,
        project_name,
        scene_name,
        mutates_disk: summary.mutates_disk,
        mutated_asset_path: summary.mutated_asset_path,
    }
}

pub struct McpSessionWriter {
    sessions_dir: PathBuf,
    file_path: PathBuf,
    snapshot: McpSessionSnapshot,
    written_once: bool,
    next_seq: u64,
}

impl McpSessionWriter {
    pub fn new(mode: McpSessionMode, ipc_addr: Option<String>) -> Self {
        Self::new_in_dir(default_sessions_dir(), mode, ipc_addr)
    }

    pub fn new_in_dir(dir: PathBuf, mode: McpSessionMode, ipc_addr: Option<String>) -> Self {
        prune_stale_sessions(&dir, STALE_SESSION_PRUNE_MS);
        let pid = std::process::id();
        let now = now_epoch_ms();
        let file_path = dir.join(format!("session_{pid}.json"));
        let session_id = format!("{pid}_{now}");
        Self {
            sessions_dir: dir,
            file_path,
            snapshot: McpSessionSnapshot {
                session_id,
                pid,
                mode,
                ipc_addr,
                started_at_ms: now,
                updated_at_ms: now,
                active: true,
                busy_tool: None,
                project_root: None,
                project_name: None,
                scene_name: None,
                project_created: false,
                total_actions: 0,
                recent_actions: Vec::new(),
            },
            written_once: false,
            next_seq: 1,
        }
    }

    pub fn snapshot(&self) -> &McpSessionSnapshot {
        &self.snapshot
    }

    pub fn begin_tool(
        &mut self,
        tool: &str,
        project_root: Option<&Path>,
        project_name: Option<&str>,
        scene_name: Option<&str>,
    ) {
        let now = now_epoch_ms();
        self.snapshot.active = true;
        self.snapshot.updated_at_ms = now;
        self.snapshot.busy_tool = Some(tool.to_string());
        if let Some(root) = project_root {
            self.snapshot.project_root = Some(root.display().to_string());
        }
        if let Some(name) = project_name {
            self.snapshot.project_name = Some(name.to_string());
        }
        if let Some(scene) = scene_name {
            self.snapshot.scene_name = Some(scene.to_string());
        }
        self.flush();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_tool(
        &mut self,
        tool: &str,
        args: &Value,
        resp: &IpcResponse,
        duration_ms: u64,
        project_root: Option<&Path>,
        project_name: Option<&str>,
        scene_name: Option<&str>,
    ) {
        let now = now_epoch_ms();
        let next_root = project_root.map(|p| p.display().to_string());
        if tool == "create_project" && resp.ok {
            self.snapshot.project_created = true;
        } else if tool == "open_project" && resp.ok && next_root != self.snapshot.project_root {
            self.snapshot.project_created = false;
        }

        if let Some(root) = next_root {
            self.snapshot.project_root = Some(root);
        }
        if let Some(name) = project_name {
            self.snapshot.project_name = Some(name.to_string());
        }
        if let Some(scene) = scene_name {
            self.snapshot.scene_name = Some(scene.to_string());
        }

        self.snapshot.active = true;
        self.snapshot.updated_at_ms = now;
        self.snapshot.busy_tool = None;
        self.snapshot.total_actions = self.snapshot.total_actions.saturating_add(1);

        let entry = build_activity_entry(
            self.next_seq,
            now,
            tool,
            args,
            resp,
            duration_ms,
            self.snapshot.project_root.clone(),
            self.snapshot.project_name.clone(),
            self.snapshot.scene_name.clone(),
        );
        self.next_seq = self.next_seq.saturating_add(1);
        self.snapshot.recent_actions.push(entry);
        if self.snapshot.recent_actions.len() > MAX_RECENT_ACTIONS {
            let excess = self.snapshot.recent_actions.len() - MAX_RECENT_ACTIONS;
            self.snapshot.recent_actions.drain(0..excess);
        }

        self.flush();
    }

    pub fn mark_inactive(&mut self) {
        if !self.written_once {
            return;
        }
        self.snapshot.active = false;
        self.snapshot.busy_tool = None;
        self.snapshot.updated_at_ms = now_epoch_ms();
        self.flush();
    }

    fn flush(&mut self) {
        if fs::create_dir_all(&self.sessions_dir).is_err() {
            return;
        }
        let Ok(encoded) = serde_json::to_string(&self.snapshot) else {
            return;
        };
        let tmp_path = self
            .sessions_dir
            .join(format!("session_{}.tmp", self.snapshot.pid));
        if fs::write(&tmp_path, &encoded).is_ok() {
            let mut renamed = false;
            for _ in 0..3 {
                if fs::rename(&tmp_path, &self.file_path).is_ok() {
                    renamed = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
            if !renamed {
                let _ = fs::write(&self.file_path, &encoded);
                let _ = fs::remove_file(&tmp_path);
            }
        } else {
            let _ = fs::write(&self.file_path, &encoded);
        }
        self.written_once = true;
    }
}

impl Drop for McpSessionWriter {
    fn drop(&mut self) {
        self.mark_inactive();
    }
}

pub fn read_sessions(dir: &Path, max_age_ms: u64) -> Vec<McpSessionSnapshot> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let now = now_epoch_ms();
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.starts_with("session_") || !name.ends_with(".json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(snapshot) = serde_json::from_str::<McpSessionSnapshot>(&raw) else {
            continue;
        };
        if max_age_ms > 0 && now.saturating_sub(snapshot.updated_at_ms) > max_age_ms {
            continue;
        }
        out.push(snapshot);
    }
    out.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
    out
}

fn prune_stale_sessions(dir: &Path, max_age_ms: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = now_epoch_ms();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.starts_with("session_") || !name.ends_with(".json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(snapshot) = serde_json::from_str::<McpSessionSnapshot>(&raw) else {
            continue;
        };
        if !is_pid_alive(snapshot.pid)
            || (!snapshot.active && now.saturating_sub(snapshot.updated_at_ms) > max_age_ms)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_sessions_dir(label: &str) -> PathBuf {
        let n = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flopr_mcp_activity_test_{}_{}_{}_{}",
            label,
            std::process::id(),
            now_epoch_ms(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn ok_resp(result: Value) -> IpcResponse {
        IpcResponse {
            ok: true,
            result,
            error: None,
            screenshot_png_base64: None,
        }
    }

    fn err_resp(err: &str) -> IpcResponse {
        IpcResponse {
            ok: false,
            result: Value::Null,
            error: Some(err.to_string()),
            screenshot_png_base64: None,
        }
    }

    #[test]
    fn summarize_mcp_tool_covers_normal_and_error_cases() {
        let created = summarize_mcp_tool(
            "create_project",
            &json!({ "name": "SpaceQuest", "path": "C:/Games/SpaceQuest" }),
            &ok_resp(json!({ "created": "C:/Games/SpaceQuest" })),
        );
        assert_eq!(created.category, McpActionCategory::Project);
        assert_eq!(created.summary, "Created project SpaceQuest");
        assert_eq!(created.detail.as_deref(), Some("C:/Games/SpaceQuest"));
        assert!(created.mutates_disk);

        let sprite = summarize_mcp_tool(
            "generate_pixel_sprite",
            &json!({ "path": "assets/textures/hero.png" }),
            &ok_resp(json!({ "width": 32, "height": 64 })),
        );
        assert_eq!(sprite.category, McpActionCategory::Asset);
        assert_eq!(sprite.detail.as_deref(), Some("32x64"));
        assert!(sprite.mutates_disk);
        assert_eq!(
            sprite.mutated_asset_path.as_deref(),
            Some("assets/textures/hero.png")
        );

        let failed = summarize_mcp_tool(
            "write_script",
            &json!({ "path": "scripts/hero.rhai", "source": "fn bad(" }),
            &err_resp("Syntax error"),
        );
        assert_eq!(failed.category, McpActionCategory::Script);
        assert!(!failed.mutates_disk);
        assert!(failed.mutated_asset_path.is_none());
        assert_eq!(failed.detail.as_deref(), Some("Error: Syntax error"));
    }

    #[test]
    fn session_writer_persists_caps_at_120_and_marks_inactive() {
        let dir = temp_sessions_dir("writer");
        let project = PathBuf::from("C:/Games/Demo");
        {
            let mut writer = McpSessionWriter::new_in_dir(dir.clone(), McpSessionMode::Headless, None);
            assert!(!dir.exists());

            writer.begin_tool("create_project", Some(&project), Some("Demo"), Some("Main"));
            let sessions = read_sessions(&dir, 60_000);
            assert_eq!(sessions.len(), 1);
            assert!(sessions[0].active);
            assert_eq!(sessions[0].busy_tool.as_deref(), Some("create_project"));

            for i in 0..135 {
                let name = format!("Box_{i}");
                writer.finish_tool(
                    "spawn_entity",
                    &json!({ "name": name }),
                    &ok_resp(json!({ "id": i + 1 })),
                    4,
                    Some(&project),
                    Some("Demo"),
                    Some("Main"),
                );
            }

            let sessions = read_sessions(&dir, 60_000);
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].total_actions, 135);
            assert_eq!(sessions[0].recent_actions.len(), 120);
            assert_eq!(sessions[0].recent_actions[0].seq, 16);
            assert_eq!(sessions[0].recent_actions[119].seq, 135);
            assert!(sessions[0].busy_tool.is_none());
        }

        let sessions = read_sessions(&dir, 60_000);
        assert_eq!(sessions.len(), 1);
        assert!(!sessions[0].active);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_and_open_project_updates_project_created_flag() {
        let dir = temp_sessions_dir("created_flag");
        let proj_a = PathBuf::from("C:/Games/Alpha");
        let proj_b = PathBuf::from("C:/Games/Beta");
        let mut writer = McpSessionWriter::new_in_dir(dir.clone(), McpSessionMode::Headless, None);

        writer.finish_tool(
            "create_project",
            &json!({ "name": "Alpha", "path": "C:/Games/Alpha" }),
            &ok_resp(json!({ "created": "C:/Games/Alpha" })),
            12,
            Some(&proj_a),
            Some("Alpha"),
            Some("Main"),
        );
        assert!(writer.snapshot().project_created);

        writer.finish_tool(
            "open_project",
            &json!({ "path": "C:/Games/Beta" }),
            &ok_resp(json!({ "opened": "C:/Games/Beta" })),
            5,
            Some(&proj_b),
            Some("Beta"),
            Some("Main"),
        );
        assert!(!writer.snapshot().project_created);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_immediately_removes_dead_pid_session_file() {
        let dir = temp_sessions_dir("dead_pid");
        fs::create_dir_all(&dir).unwrap();
        assert!(is_pid_alive(std::process::id()));
        let dead_pid = u32::MAX - 1;
        assert!(!is_pid_alive(dead_pid));

        let now = now_epoch_ms();
        let dead_path = dir.join(format!("session_{dead_pid}.json"));
        let dead_snap = McpSessionSnapshot {
            session_id: format!("{dead_pid}_{now}"),
            pid: dead_pid,
            mode: McpSessionMode::Headless,
            ipc_addr: None,
            started_at_ms: now,
            updated_at_ms: now,
            active: true,
            busy_tool: None,
            project_root: None,
            project_name: None,
            scene_name: None,
            project_created: false,
            total_actions: 0,
            recent_actions: Vec::new(),
        };
        fs::write(&dead_path, serde_json::to_string(&dead_snap).unwrap()).unwrap();
        assert!(dead_path.is_file());

        prune_stale_sessions(&dir, STALE_SESSION_PRUNE_MS);
        assert!(!dead_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
