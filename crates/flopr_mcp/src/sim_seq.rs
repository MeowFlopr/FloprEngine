use crate::{EngineRuntime, encode_base64};
use flopr_core::{EngineWorld, LogLevel};
use flopr_render::{RenderOptions, SceneRenderer};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn parse_v2(val: &Value) -> Option<[f32; 2]> {
    let arr = val.as_array()?;
    if arr.len() < 2 {
        return None;
    }
    Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
}

pub(crate) fn apply_input_step(world: &mut EngineWorld, step: &Value) {
    if step
        .get("clear_all")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        world.input.injected_keys.clear();
        world.input.injected_mouse.clear();
        world.input.clear_touches();
    }
    if let Some(arr) = step.get("keys_down").and_then(|v| v.as_array()) {
        for k in arr.iter().filter_map(|v| v.as_str()) {
            world.input.inject_key(k, true);
        }
    }
    if let Some(arr) = step.get("keys_up").and_then(|v| v.as_array()) {
        for k in arr.iter().filter_map(|v| v.as_str()) {
            world.input.inject_key(k, false);
        }
    }
    if let Some(arr) = step.get("mouse_down").and_then(|v| v.as_array()) {
        for b in arr.iter().filter_map(|v| v.as_str()) {
            world.input.inject_mouse_button(b, true);
        }
    }
    if let Some(arr) = step.get("mouse_up").and_then(|v| v.as_array()) {
        for b in arr.iter().filter_map(|v| v.as_str()) {
            world.input.inject_mouse_button(b, false);
        }
    }
    if let Some(mp) = step.get("mouse_pos").and_then(parse_v2) {
        world.input.mouse_pos = mp;
    }
    if let Some(mw) = step.get("mouse_world").and_then(parse_v2) {
        world.input.mouse_world = mw;
    }
}

pub(crate) fn capture_viewport_png(
    world: &mut EngineWorld,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Option<String>, String), String> {
    let (device, queue, renderer) =
        gpu.ok_or_else(|| String::from("GPU renderer unavailable"))?;
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(800) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(600) as u32;
    let show_grid = args
        .get("show_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let show_colliders = args
        .get("show_colliders")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let show_ui = args
        .get("show_ui")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    world.viewport_size = [width.max(1), height.max(1)];
    let png_bytes = renderer
        .render_to_png(
            device,
            queue,
            world,
            width,
            height,
            RenderOptions {
                show_grid,
                show_colliders,
                show_camera_bounds: false,
                show_ui,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;

    let saved_path = if let Some(out) = args.get("screenshot_path").and_then(|v| v.as_str()) {
        let p = PathBuf::from(out);
        let full = if p.is_absolute() {
            p
        } else if let Some(root) = &world.project_root {
            root.join(p)
        } else {
            p
        };
        if let Some(parent) = full.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&full, &png_bytes).map_err(|e| e.to_string())?;
        Some(full.display().to_string())
    } else if let Some(root) = &world.project_root {
        let dir = root.join(".flopr_tmp");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join(format!("shot_{}.png", world.tick));
        fs::write(&p, &png_bytes).map_err(|e| e.to_string())?;
        Some(p.display().to_string())
    } else {
        None
    };
    let b64 = encode_base64(&png_bytes);
    Ok((saved_path, b64))
}

pub(crate) fn execute_run_input_sequence(
    runtime: &mut EngineRuntime,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let steps = args
        .get("steps")
        .and_then(|v| v.as_array())
        .ok_or_else(|| String::from("Missing array argument 'steps'"))?;
    let dt = args
        .get("dt")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0 / 60.0) as f32;

    let pre_log_len = runtime.world.logs.len();
    let mut total_frames: u64 = 0;
    let mut steps_executed: usize = 0;

    for step in steps {
        apply_input_step(&mut runtime.world, step);

        let frames = step
            .get("frames")
            .and_then(|v| v.as_u64())
            .unwrap_or(1)
            .min(3600_u64.saturating_sub(total_frames));
        for _ in 0..frames {
            runtime.step_one_frame(dt);
        }
        total_frames += frames;
        steps_executed += 1;
        if total_frames >= 3600 {
            break;
        }
    }

    let new_errors = runtime
        .world
        .logs
        .iter()
        .skip(pre_log_len)
        .filter(|e| matches!(e.level, LogLevel::Error))
        .count();

    let want_shot = args
        .get("capture_screenshot")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || args.get("screenshot_path").is_some();

    let mut saved_path: Option<String> = None;
    let mut b64: Option<String> = None;

    if want_shot {
        let (sp, encoded) = capture_viewport_png(&mut runtime.world, args, gpu)?;
        saved_path = sp;
        b64 = Some(encoded);
    }

    Ok((
        json!({
            "steps_executed": steps_executed,
            "total_frames": total_frames,
            "tick": runtime.world.tick,
            "elapsed": runtime.world.elapsed,
            "new_errors": new_errors,
            "screenshot_path": saved_path,
        }),
        b64,
    ))
}

pub(crate) fn tool_definition_run_input_sequence() -> Value {
    json!({
        "name": "run_input_sequence",
        "description": "Execute a multi-step input + simulation sequence in one call and optionally capture a screenshot.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "steps": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "clear_all": { "type": "boolean" },
                            "keys_down": { "type": "array", "items": { "type": "string" } },
                            "keys_up": { "type": "array", "items": { "type": "string" } },
                            "mouse_down": { "type": "array", "items": { "type": "string" } },
                            "mouse_up": { "type": "array", "items": { "type": "string" } },
                            "mouse_pos": { "type": "array", "items": { "type": "number" } },
                            "mouse_world": { "type": "array", "items": { "type": "number" } },
                            "frames": { "type": "integer" }
                        }
                    }
                },
                "dt": { "type": "number" },
                "capture_screenshot": { "type": "boolean" },
                "screenshot_path": { "type": "string" },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "show_grid": { "type": "boolean" },
                "show_colliders": { "type": "boolean" },
                "show_ui": { "type": "boolean" }
            },
            "required": ["steps"]
        }
    })
}
