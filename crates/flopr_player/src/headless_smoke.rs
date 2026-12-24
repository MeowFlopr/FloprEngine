//! Headless deterministic smoke runner: loads a project or `game.fpk`, steps simulation and
//! scripts with optional JSON inputs, optionally saves a PNG screenshot, and emits JSON to stdout.

use crate::{PlayerSource, open_source_into_world, resolve_default_source};
use flopr_core::{EngineWorld, LogLevel};
use flopr_render::{RenderOptions, SceneRenderer};
use flopr_script::ScriptHost;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "Usage: flopr_player --headless-smoke [--project DIR | --pack FILE] [--steps N] [--input-json PATH] [--screenshot PATH] [--width W] [--height H]";

#[derive(Debug, Clone)]
pub struct SmokeConfig {
    pub source: Option<PlayerSource>,
    pub steps: u32,
    pub input_json: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
}

impl Default for SmokeConfig {
    fn default() -> Self {
        Self { source: None, steps: 30, input_json: None, screenshot: None, width: 1280, height: 720 }
    }
}

#[derive(Debug, Clone, Default)]
struct StepInputEvent {
    keys_down: Vec<String>,
    keys_up: Vec<String>,
    mouse_pos: Option<[f32; 2]>,
    mouse_delta: Option<[f32; 2]>,
    mouse_buttons_down: Vec<String>,
    mouse_buttons_up: Vec<String>,
    mouse_wheel: f32,
}

fn parse_string_list(obj: &serde_json::Map<String, Value>, singular: &str, plural: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(s) = obj.get(singular).and_then(Value::as_str) {
        out.push(s.to_string());
    }
    if let Some(arr) = obj.get(plural).and_then(Value::as_array) {
        for v in arr {
            if let Some(s) = v.as_str() {
                out.push(s.to_string());
            }
        }
    }
    out
}

fn parse_vec2(val: Option<&Value>) -> Option<[f32; 2]> {
    let arr = val?.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
}

fn load_input_schedule(path: &Path) -> Result<BTreeMap<u32, Vec<StepInputEvent>>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read input-json '{}': {e}", path.display()))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid input-json '{}': {e}", path.display()))?;
    let list = if let Some(arr) = val.as_array() {
        arr
    } else if let Some(arr) = val.get("actions").and_then(Value::as_array) {
        arr
    } else if let Some(arr) = val.get("steps").and_then(Value::as_array) {
        arr
    } else {
        return Err("input-json must be an array or an object with 'actions'/'steps' array".into());
    };

    let mut schedule: BTreeMap<u32, Vec<StepInputEvent>> = BTreeMap::new();
    for item in list {
        let Some(obj) = item.as_object() else {
            return Err("each input-json entry must be an object".into());
        };
        let step = obj.get("step").and_then(Value::as_u64).unwrap_or(0) as u32;
        let ev = StepInputEvent {
            keys_down: parse_string_list(obj, "key_down", "keys_down"),
            keys_up: parse_string_list(obj, "key_up", "keys_up"),
            mouse_pos: parse_vec2(obj.get("mouse_pos")),
            mouse_delta: parse_vec2(obj.get("mouse_delta")),
            mouse_buttons_down: parse_string_list(obj, "mouse_down", "mouse_buttons_down"),
            mouse_buttons_up: parse_string_list(obj, "mouse_up", "mouse_buttons_up"),
            mouse_wheel: obj.get("mouse_wheel").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        };
        schedule.entry(step).or_default().push(ev);
    }
    Ok(schedule)
}

fn apply_step_inputs(world: &mut EngineWorld, events: &[StepInputEvent]) {
    for ev in events {
        for key in &ev.keys_down {
            world.input.set_key_down(key, true);
        }
        for key in &ev.keys_up {
            world.input.set_key_down(key, false);
        }
        if let Some(pos) = ev.mouse_pos {
            world.input.mouse_pos = pos;
            world.input.mouse_world = world.screen_to_world_2d(pos, world.viewport_size, None);
        }
        if let Some(delta) = ev.mouse_delta {
            world.input.add_mouse_delta(delta[0], delta[1]);
        }
        for btn in &ev.mouse_buttons_down {
            world.input.set_mouse_button(btn, true);
        }
        for btn in &ev.mouse_buttons_up {
            world.input.set_mouse_button(btn, false);
        }
        if ev.mouse_wheel != 0.0 {
            world.input.mouse_wheel += ev.mouse_wheel;
        }
    }
}

pub fn parse_args(mut args: impl Iterator<Item = OsString>) -> Option<SmokeConfig> {
    let mut cfg = SmokeConfig::default();
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--headless-smoke" => continue,
            "--project" => {
                let p = args.next()?;
                if p.is_empty() { return None; }
                cfg.source = Some(PlayerSource::ProjectDir(PathBuf::from(p)));
            }
            "--pack" => {
                let p = args.next()?;
                if p.is_empty() { return None; }
                cfg.source = Some(PlayerSource::PackFile(PathBuf::from(p)));
            }
            "--steps" => cfg.steps = args.next()?.to_str()?.parse().ok()?,
            "--input-json" => {
                let p = args.next()?;
                if p.is_empty() { return None; }
                cfg.input_json = Some(PathBuf::from(p));
            }
            "--screenshot" => {
                let p = args.next()?;
                if p.is_empty() { return None; }
                cfg.screenshot = Some(PathBuf::from(p));
            }
            "--width" => cfg.width = args.next()?.to_str()?.parse::<u32>().ok()?.max(1),
            "--height" => cfg.height = args.next()?.to_str()?.parse::<u32>().ok()?.max(1),
            _ => return None,
        }
    }
    Some(cfg)
}

fn smoke_error(scene: &str, err: String) -> Value {
    json!({ "ok": false, "steps": 0, "scene": scene, "errors": [err], "screenshot": Value::Null })
}

pub fn run_smoke(cfg: &SmokeConfig) -> Value {
    let mut errors: Vec<String> = Vec::new();
    let mut world = EngineWorld::new();
    world.viewport_size = [cfg.width.max(1), cfg.height.max(1)];

    let source = cfg.source.clone().unwrap_or_else(resolve_default_source);
    let scene_rel = match open_source_into_world(&mut world, &source) {
        Ok(rel) => rel,
        Err(err) => return smoke_error(&world.scene_name, err),
    };

    let load_res = match &source {
        PlayerSource::ProjectDir(_) => {
            let root = world.project_root.clone().unwrap_or_else(|| PathBuf::from("."));
            world.load_scene_file(root.join(&scene_rel))
        }
        PlayerSource::PackFile(_) | PlayerSource::PackBytes(_) => world.load_scene(&scene_rel),
    };
    if let Err(err) = load_res {
        return smoke_error(&world.scene_name, format!("Failed to load start scene '{scene_rel}': {err}"));
    }

    let schedule = match &cfg.input_json {
        Some(path) => match load_input_schedule(path) {
            Ok(s) => s,
            Err(err) => return smoke_error(&world.scene_name, err),
        },
        None => BTreeMap::new(),
    };

    let mut scripts = ScriptHost::new();
    scripts.reload_if_changed(&mut world);
    world.playing = true;

    let mut headless = match SceneRenderer::new_headless() {
        Ok(dq_r) => {
            let (device, queue, mut renderer) = dq_r;
            renderer.warmup_world_textures(&device, &queue, &world);
            Some((device, queue, renderer))
        }
        Err(err) => {
            errors.push(format!("SceneRenderer::new_headless failed: {err}"));
            None
        }
    };

    let fixed_dt = world
        .project_config
        .as_ref()
        .map(|c| c.fixed_dt)
        .filter(|dt| dt.is_finite() && *dt > 0.0)
        .unwrap_or(1.0 / 60.0);

    let mut executed_steps = 0u32;
    for step in 0..cfg.steps {
        if let Some(events) = schedule.get(&step) {
            apply_step_inputs(&mut world, events);
        }
        scripts.step_world(&mut world, fixed_dt);
        executed_steps += 1;
        if let Some(next_scene) = world.pending_scene_load.take() {
            if let Err(err) = world.load_scene(&next_scene) {
                world.log(
                    LogLevel::Error,
                    "player",
                    format!("Failed to load scene '{next_scene}': {err}"),
                );
            } else {
                scripts.retain_preserved_entities(&world);
                scripts.reload_if_changed(&mut world);
                if let Some((device, queue, renderer)) = headless.as_mut() {
                    renderer.warmup_world_textures(device, queue, &world);
                }
            }
        }
        if world.quit_requested {
            break;
        }
    }

    for entry in &world.logs {
        if matches!(entry.level, LogLevel::Error) {
            errors.push(format!("[{}] {}", entry.source, entry.message));
        }
    }

    let mut screenshot_out = Value::Null;
    if let Some(shot_path) = &cfg.screenshot {
        match headless.as_mut() {
            Some((device, queue, renderer)) => {
                let opts = RenderOptions {
                    show_grid: false,
                    show_colliders: false,
                    show_camera_bounds: false,
                    show_ui: true,
                    ..Default::default()
                };
                match renderer.render_to_png(device, queue, &world, cfg.width, cfg.height, opts) {
                    Ok(bytes) => {
                        if let Some(parent) = shot_path.parent()
                            && !parent.as_os_str().is_empty()
                        {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Err(err) = std::fs::write(shot_path, bytes) {
                            errors.push(format!(
                                "failed to write screenshot '{}': {err}",
                                shot_path.display()
                            ));
                        } else {
                            screenshot_out = json!(shot_path.display().to_string());
                        }
                    }
                    Err(err) => {
                        errors.push(format!("render_to_png failed: {err}"));
                    }
                }
            }
            None => {
                errors.push("screenshot requested but headless renderer is unavailable".into());
            }
        }
    }

    let ok = errors.is_empty() && world.logged_error_count() == 0;
    json!({
        "ok": ok,
        "steps": executed_steps,
        "scene": world.scene_name,
        "errors": errors,
        "screenshot": screenshot_out,
    })
}

pub fn run(args: impl Iterator<Item = OsString>) -> ExitCode {
    let Some(cfg) = parse_args(args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let report = run_smoke(&cfg);
    println!("{report}");
    if report["ok"].as_bool() == Some(true) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_smoke_runs_project_with_inputs_and_outputs_json_and_png() {
        let root = std::env::temp_dir().join(format!(
            "flopr_player_headless_smoke_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("scenes")).unwrap();
        std::fs::create_dir_all(root.join("scripts")).unwrap();

        let cfg_data = flopr_core::ProjectConfig {
            name: "SmokeTest".into(),
            start_scene: "scenes/main.ron".into(),
            default_view: flopr_core::ViewMode::Mode2D,
            fixed_dt: 1.0 / 60.0,
            ..Default::default()
        };
        std::fs::write(
            root.join("project.ron"),
            ron::to_string(&cfg_data).unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join("scripts/mover.rhai"),
            "fn on_update(dt) {\n    if is_key_down(\"d\") {\n        set_global(\"moved\", true);\n    }\n}\n",
        )
        .unwrap();
        let mut hero = flopr_core::EntityData::new_empty(1, "Hero");
        hero.script = Some(flopr_core::Script {
            path: "scripts/mover.rhai".into(),
            params: BTreeMap::new(),
        });
        let scene_data = flopr_core::SceneData {
            name: "Main".into(),
            view_mode: flopr_core::ViewMode::Mode2D,
            ambient_color: [0.2, 0.2, 0.25],
            light_dir: [0.0, -1.0, 0.0],
            entities: vec![hero],
            ..Default::default()
        };
        std::fs::write(
            root.join("scenes/main.ron"),
            ron::to_string(&scene_data).unwrap(),
        )
        .unwrap();

        let input_path = root.join("inputs.json");
        std::fs::write(
            &input_path,
            "[{\"step\": 0, \"keys_down\": [\"d\"]}, {\"step\": 3, \"keys_up\": [\"d\"]}]",
        )
        .unwrap();
        let shot_path = root.join("out.png");

        let cfg = SmokeConfig {
            source: Some(PlayerSource::ProjectDir(root.clone())),
            steps: 5,
            input_json: Some(input_path),
            screenshot: Some(shot_path.clone()),
            width: 160,
            height: 90,
        };
        let report = run_smoke(&cfg);
        assert_eq!(report["steps"], 5, "report={report}");
        assert_eq!(report["scene"], "Main", "report={report}");
        if report["ok"] == json!(true) {
            assert_eq!(report["errors"], json!([]));
            let png = std::fs::read(&shot_path).unwrap();
            assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        } else {
            let errs = report["errors"].as_array().unwrap();
            assert!(
                errs.iter()
                    .any(|e| e.as_str().unwrap_or("").contains("new_headless")),
                "unexpected smoke errors: {report}"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
