use crate::{EngineRuntime, optional_output_dir};
use flopr_core::{BlendMode2D, Camera, EntityMeta, Shape2D, ShapeKind2D};
use flopr_render::{RenderOptions, SceneRenderer};
use flopr_timeline::{
    EvalContext, SceneBaseSnapshot, Sequence, compile_rhai_sequence, evaluate_sequence,
};
use flopr_video::{
    VideoExportConfig, VideoFormat, compute_audio_envelopes, export_sequence_video,
    export_sequence_video_with_renderer, ffmpeg_available,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

pub(crate) fn parse_shape2d(val: &Value, existing: Option<&Shape2D>) -> Result<Shape2D, String> {
    let mut sh = existing.cloned().unwrap_or_default();
    if let Some(kind_str) = val.get("kind").and_then(|v| v.as_str()) {
        sh.kind = match kind_str.trim().to_ascii_lowercase().as_str() {
            "rect" | "rectangle" => {
                let w = val.get("width").and_then(|v| v.as_f64()).unwrap_or(160.0) as f32;
                let h = val.get("height").and_then(|v| v.as_f64()).unwrap_or(160.0) as f32;
                let size = val
                    .get("size")
                    .and_then(|v| v.as_array())
                    .filter(|a| a.len() >= 2)
                    .map(|a| {
                        [
                            a[0].as_f64().unwrap_or(w as f64) as f32,
                            a[1].as_f64().unwrap_or(h as f64) as f32,
                        ]
                    })
                    .unwrap_or([w, h]);
                let corner_radius = val
                    .get("corner_radius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(12.0) as f32;
                ShapeKind2D::Rect { size, corner_radius }
            }
            "circle" => ShapeKind2D::Circle {
                radius: val.get("radius").and_then(|v| v.as_f64()).unwrap_or(60.0) as f32,
                segments: val.get("segments").and_then(|v| v.as_u64()).unwrap_or(48) as u32,
            },
            "ring" => ShapeKind2D::Ring {
                outer_radius: val
                    .get("outer_radius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(80.0) as f32,
                inner_radius: val
                    .get("inner_radius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(56.0) as f32,
                segments: val.get("segments").and_then(|v| v.as_u64()).unwrap_or(48) as u32,
            },
            "polygon" => ShapeKind2D::Polygon {
                radius: val.get("radius").and_then(|v| v.as_f64()).unwrap_or(64.0) as f32,
                sides: val.get("sides").and_then(|v| v.as_u64()).unwrap_or(6) as u32,
            },
            "star" => ShapeKind2D::Star {
                outer_radius: val
                    .get("outer_radius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(72.0) as f32,
                inner_radius: val
                    .get("inner_radius")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(32.0) as f32,
                points: val.get("points").and_then(|v| v.as_u64()).unwrap_or(5) as u32,
            },
            "polyline" => {
                let mut pts = Vec::new();
                if let Some(arr) = val.get("points").and_then(|v| v.as_array()) {
                    for p in arr {
                        if let Some(pa) = p.as_array()
                            && pa.len() >= 2
                        {
                            pts.push([
                                pa[0].as_f64().unwrap_or(0.0) as f32,
                                pa[1].as_f64().unwrap_or(0.0) as f32,
                            ]);
                        }
                    }
                }
                let closed = val.get("closed").and_then(|v| v.as_bool()).unwrap_or(false);
                ShapeKind2D::Polyline { points: pts, closed }
            }
            other => return Err(format!("Unsupported shape2d kind '{other}'")),
        };
    }
    if let Some(fc) = val.get("fill_color").and_then(parse_c4) {
        sh.fill_color = fc;
    }
    if let Some(sc) = val.get("stroke_color").and_then(parse_c4) {
        sh.stroke_color = sc;
    }
    if let Some(sw) = val.get("stroke_width").and_then(|v| v.as_f64()) {
        sh.stroke_width = sw as f32;
    }
    if let Some(ts) = val.get("trim_start").and_then(|v| v.as_f64()) {
        sh.trim_start = (ts as f32).clamp(0.0, 1.0);
    }
    if let Some(te) = val.get("trim_end").and_then(|v| v.as_f64()) {
        sh.trim_end = (te as f32).clamp(0.0, 1.0);
    }
    if let Some(to) = val.get("trim_offset").and_then(|v| v.as_f64()) {
        sh.trim_offset = to as f32;
    }
    if let Some(layer) = val.get("layer").and_then(|v| v.as_i64()) {
        sh.layer = layer as i32;
    }
    if let Some(vis) = val.get("visible").and_then(|v| v.as_bool()) {
        sh.visible = vis;
    }
    if let Some(bm) = val.get("blend_mode").and_then(|v| v.as_str()) {
        sh.blend_mode = if bm.eq_ignore_ascii_case("additive") {
            BlendMode2D::Additive
        } else {
            BlendMode2D::Alpha
        };
    }
    Ok(sh)
}

fn parse_c4(v: &Value) -> Option<[f32; 4]> {
    let a = v.as_array()?;
    if a.len() < 4 {
        return None;
    }
    Some([
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
        a[3].as_f64()? as f32,
    ])
}

fn load_sequence_from_args(rt: &EngineRuntime, args: &Value) -> Result<Sequence, String> {
    if let Some(script) = args.get("rhai_script").and_then(|v| v.as_str()) {
        return compile_rhai_sequence(script).map_err(|e| e.to_string());
    }
    if let Some(ron_str) = args.get("sequence_ron").and_then(|v| v.as_str()) {
        return Sequence::from_ron(ron_str).map_err(|e| e.to_string());
    }
    if let Some(seq_val) = args.get("sequence_json") {
        let seq: Sequence = serde_json::from_value(seq_val.clone()).map_err(|e| e.to_string())?;
        seq.validate().map_err(|e| e.to_string())?;
        return Ok(seq);
    }
    if let Some(path) = args.get("sequence_path").and_then(|v| v.as_str()) {
        let out_dir = optional_output_dir(args);
        let full = rt.resolve_generator_output_path(path, "sequences", out_dir)?;
        return Sequence::load_file(&full)
            .map_err(|e| format!("Failed to load sequence '{}': {e}", full.display()));
    }
    Err(String::from(
        "Provide one of: sequence_path, rhai_script, sequence_ron, or sequence_json",
    ))
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        String::from("clip")
    } else {
        cleaned
    }
}

pub(crate) fn handle_create_sequence(
    rt: &EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let seq = load_sequence_from_args(rt, args)?;
    let default_rel = format!("sequences/{}.seq.ron", sanitize_filename(&seq.name));
    let rel = args
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_rel);
    let out_dir = optional_output_dir(args);
    let full = rt.resolve_generator_output_path(rel, "sequences", out_dir)?;
    seq.save_file(&full).map_err(|e| e.to_string())?;

    Ok((
        json!({
            "path": rel,
            "saved_path": full.display().to_string(),
            "standalone": rt.world.project_root.is_none(),
            "name": seq.name,
            "fps": seq.fps,
            "duration": seq.duration,
            "width": seq.width,
            "height": seq.height,
            "looping": seq.looping,
            "tracks": seq.tracks.len(),
            "markers": seq.markers.len(),
        }),
        None,
    ))
}

pub(crate) fn handle_evaluate_sequence(
    rt: &mut EngineRuntime,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let seq = load_sequence_from_args(rt, args)?;
    let time_sec = args
        .get("time_sec")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let apply = args
        .get("apply")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let snapshot = if apply {
        None
    } else {
        Some(SceneBaseSnapshot::capture(&rt.world))
    };

    let res = (|| -> Result<(Value, Option<String>), String> {
        let project_root = rt.world.project_root.clone();
        let envelopes = if seq.has_audio_reactive_modifiers() {
            compute_audio_envelopes(
                &seq,
                project_root.as_deref(),
                seq.duration,
                seq.fps.max(30.0),
            )
            .map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        let fallback_snap = if snapshot.is_none() {
            Some(SceneBaseSnapshot::capture(&rt.world))
        } else {
            None
        };
        let eval_base = snapshot
            .as_ref()
            .or(fallback_snap.as_ref())
            .expect("snapshot available");
        let ctx = EvalContext::new(project_root.as_deref(), &envelopes);
        evaluate_sequence(&mut rt.world, eval_base, &seq, time_sec, &ctx)
            .map_err(|e| e.to_string())?;

        let active_camera = rt
            .world
            .ecs
            .query::<(&EntityMeta, &Camera)>()
            .iter()
            .find(|(_, cam)| cam.active)
            .map(|(meta, _)| meta.name.clone());

        let mut preview_saved: Option<String> = None;
        if let Some(preview_rel) = args.get("preview_path").and_then(|v| v.as_str()) {
            let out_dir = optional_output_dir(args);
            let preview_full = rt.resolve_generator_output_path(preview_rel, "videos", out_dir)?;
            let w = args
                .get("width")
                .and_then(|v| v.as_u64())
                .unwrap_or(seq.width as u64)
                .clamp(64, 4096) as u32;
            let h = args
                .get("height")
                .and_then(|v| v.as_u64())
                .unwrap_or(seq.height as u64)
                .clamp(64, 4096) as u32;
            let opts = RenderOptions {
                show_ui: true,
                ..Default::default()
            };
            let png_bytes = match gpu {
                Some((dev, queue, renderer)) => renderer
                    .render_to_png(dev, queue, &rt.world, w, h, opts)
                    .map_err(|e| e.to_string())?,
                None => {
                    let (dev, queue, mut renderer) =
                        SceneRenderer::new_headless().map_err(|e| e.to_string())?;
                    renderer
                        .render_to_png(&dev, &queue, &rt.world, w, h, opts)
                        .map_err(|e| e.to_string())?
                }
            };
            if let Some(parent) = preview_full.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&preview_full, png_bytes).map_err(|e| e.to_string())?;
            preview_saved = Some(preview_full.display().to_string());
        }

        Ok((
            json!({
                "name": seq.name,
                "time_sec": time_sec,
                "applied": apply,
                "active_camera": active_camera,
                "preview_path": preview_saved,
                "duration": seq.duration,
                "fps": seq.fps,
            }),
            None,
        ))
    })();

    if let Some(snap) = snapshot {
        snap.restore(&mut rt.world);
    }
    res
}

pub(crate) fn handle_export_video(
    rt: &mut EngineRuntime,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let seq = load_sequence_from_args(rt, args)?;
    let fmt_str = args
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("mp4");
    let format = VideoFormat::from_str_loose(fmt_str)
        .ok_or_else(|| format!("Unsupported video format '{fmt_str}'"))?;

    let stem = sanitize_filename(&seq.name);
    let default_rel = match format {
        VideoFormat::PngSequence => format!("videos/{stem}_frames"),
        other => format!("videos/{stem}.{}", other.extension()),
    };
    let rel = args
        .get("output_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_rel);
    let out_dir = optional_output_dir(args);
    let output_path: PathBuf = rt.resolve_generator_output_path(rel, "videos", out_dir)?;

    let width = args
        .get("width")
        .and_then(|v| v.as_u64())
        .unwrap_or(seq.width as u64)
        .clamp(2, 4096) as u32;
    let height = args
        .get("height")
        .and_then(|v| v.as_u64())
        .unwrap_or(seq.height as u64)
        .clamp(2, 4096) as u32;
    let fps = args
        .get("fps")
        .and_then(|v| v.as_f64())
        .map(|f| f as f32)
        .unwrap_or(seq.fps);
    let start_sec = args
        .get("start_sec")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let end_sec = args.get("end_sec").and_then(|v| v.as_f64()).map(|v| v as f32);
    let crf = args.get("crf").and_then(|v| v.as_u64()).unwrap_or(18) as u8;
    let motion_blur_samples = args
        .get("motion_blur_samples")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .clamp(1, 16) as u32;
    let shutter_angle_deg = args
        .get("shutter_angle_deg")
        .and_then(|v| v.as_f64())
        .unwrap_or(180.0) as f32;
    let sample_rate = args
        .get("sample_rate")
        .and_then(|v| v.as_u64())
        .unwrap_or(44_100) as u32;
    let transparent_bg = args
        .get("transparent_bg")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let cfg = VideoExportConfig {
        width,
        height,
        fps,
        start_sec,
        end_sec,
        format,
        output_path,
        crf,
        motion_blur_samples,
        shutter_angle_deg,
        sample_rate,
        transparent_bg,
    };

    let report = match gpu {
        Some((dev, queue, renderer)) => export_sequence_video_with_renderer(
            dev,
            queue,
            renderer,
            &mut rt.world,
            &seq,
            &cfg,
            |_, _| {},
        )
        .map_err(|e| e.to_string())?,
        None => export_sequence_video(&mut rt.world, &seq, &cfg, |_, _| {})
            .map_err(|e| e.to_string())?,
    };

    Ok((
        json!({
            "standalone": rt.world.project_root.is_none(),
            "output_path": report.output_path.display().to_string(),
            "audio_path": report.audio_path.map(|p| p.display().to_string()),
            "format": report.format.as_str(),
            "frames": report.frames,
            "fps": report.fps,
            "duration_sec": report.duration_sec,
            "width": report.width,
            "height": report.height,
            "has_audio": report.has_audio,
            "elapsed_ms": report.elapsed_ms,
            "ffmpeg_available": ffmpeg_available(),
        }),
        None,
    ))
}

pub(crate) fn video_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "create_sequence",
            "description": "Compile or save a deterministic animation/motion-design/3D-clip sequence (.seq.ron) from a Rhai timeline DSL script, RON, or JSON. Works standalone without an open game project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Output .seq.ron path (relative to project/output_dir, or absolute)" },
                    "output_dir": { "type": "string", "description": "Optional base directory for relative output paths" },
                    "rhai_script": { "type": "string", "description": "Rhai timeline builder script using sequence(), resolution(), track_pos(), track_prop(), env_track(), camera_cut(), spline_camera(), skeletal_clip(), audio_clip(), add_wiggle(), add_audio_reactive()" },
                    "sequence_ron": { "type": "string", "description": "Raw Sequence RON source" },
                    "sequence_json": { "type": "object", "description": "Structured Sequence object" }
                }
            }
        }),
        json!({
            "name": "evaluate_sequence",
            "description": "Deterministically evaluate a .seq.ron or rhai_script sequence at an exact timestamp t (scrubbing forward/backward without drift), optionally applying state or rendering a PNG frame preview.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sequence_path": { "type": "string" },
                    "rhai_script": { "type": "string" },
                    "sequence_ron": { "type": "string" },
                    "sequence_json": { "type": "object" },
                    "output_dir": { "type": "string" },
                    "time_sec": { "type": "number" },
                    "apply": { "type": "boolean", "description": "If false (default), restores scene after optional preview render; if true, keeps evaluated state active." },
                    "preview_path": { "type": "string", "description": "Optional PNG preview path to render at time_sec" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "export_video",
            "description": "Headless deterministic video/clip exporter for 2D/3D/motion sequences. Supports MP4 (H.264), WebM (VP9), animated GIF, and PNG image sequences with optional sub-frame motion blur and mixed .wav/.sfx.ron/.music.ron stereo audio.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sequence_path": { "type": "string" },
                    "rhai_script": { "type": "string" },
                    "sequence_ron": { "type": "string" },
                    "sequence_json": { "type": "object" },
                    "output_path": { "type": "string", "description": "Output file path (mp4/webm/gif) or directory (png_sequence)" },
                    "output_dir": { "type": "string", "description": "Optional base directory for relative paths (works standalone)" },
                    "format": { "type": "string", "enum": ["mp4", "webm", "gif", "png_sequence"] },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "fps": { "type": "number" },
                    "start_sec": { "type": "number" },
                    "end_sec": { "type": "number" },
                    "crf": { "type": "integer" },
                    "motion_blur_samples": { "type": "integer", "description": "1 = off, 2..=16 = linear sub-frame shutter accumulation" },
                    "shutter_angle_deg": { "type": "number", "description": "Default 180.0" },
                    "sample_rate": { "type": "integer" },
                    "transparent_bg": { "type": "boolean", "description": "2D alpha-capable export for PNG sequence/overlays" }
                }
            }
        }),
    ]
}

pub(crate) fn engine_api_video_section() -> Value {
    json!({
        "timeline_and_video": {
            "tools": ["create_sequence", "evaluate_sequence", "export_video"],
            "formats": ["mp4", "webm", "gif", "png_sequence"],
            "ffmpeg_available": ffmpeg_available(),
            "rhai_dsl_functions": [
                "sequence(name, fps, duration)",
                "resolution(w, h)",
                "looping(bool)",
                "marker(time, label)",
                "track_pos(entity, [[t, [x,y,z], interp], ...])",
                "track_rot(entity, keys)",
                "track_scale(entity, keys)",
                "track_prop(entity, prop_name, keys)",
                "env_track(scene_prop_name, keys)",
                "add_wiggle(track_name, freq, amp, seed)",
                "add_oscillate(track_name, freq, amp, phase)",
                "add_audio_reactive(track_name, clip_index, band, gain, bias)",
                "camera_cut(camera_name, start, end)",
                "spline_camera(camera_name, pos_keys, target_keys[, fov_keys])",
                "skeletal_clip(entity, clip_name, start, end, speed)",
                "audio_clip(path, start, volume)",
                "audio_clip_opts(path, #{ start, duration, trim_start, volume, fade_in, fade_out, looping })",
                "text_stagger(entities, start, step, duration, y_slide)"
            ],
            "shape2d_component": "2D vector Shape2D supports rect (corner_radius), circle, ring, polygon, star, polyline with animated fill_color, stroke_color, stroke_width, trim_start, trim_end, trim_offset."
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::{CameraMode, EntityData, Mesh3D, MeshKind, ViewMode};

    #[test]
    fn mcp_sequence_create_evaluate_and_export_png_sequence() {
        let mut rt = EngineRuntime::new_headless();
        rt.world.view_mode = ViewMode::Mode3D;

        let mut cam = EntityData::new_empty(0, "MainCam");
        cam.transform.position = [0.0, 2.0, 7.0];
        cam.transform.rotation_deg = [-12.0, 0.0, 0.0];
        cam.camera = Some(Camera {
            active: true,
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.5, 0.0],
            },
            ..Default::default()
        });
        rt.world.spawn_from_data(cam);

        let mut cube = EntityData::new_empty(0, "HeroCube");
        cube.transform.position = [-2.0, 0.5, 0.0];
        cube.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        rt.world.spawn_from_data(cube);

        let out_dir = std::env::temp_dir().join("flopr_mcp_video_test");
        let _ = fs::remove_dir_all(&out_dir);
        fs::create_dir_all(&out_dir).unwrap();

        let script = r#"
            sequence("McpDemo", 15, 0.4);
            resolution(160, 90);
            track_pos("HeroCube", [
                [0.0, [-2.0, 0.5, 0.0], "ease_in_out"],
                [0.4, [2.0, 1.0, 0.0], "linear"]
            ]);
            env_track("exposure", [[0.0, 1.0], [0.4, 1.3]]);
        "#;

        let created = rt.execute_tool(
            "create_sequence",
            &json!({
                "path": "demo.seq.ron",
                "output_dir": out_dir.display().to_string(),
                "rhai_script": script,
            }),
            None,
        );
        assert!(created.ok, "create_sequence failed: {:?}", created.error);
        assert_eq!(created.result["standalone"], true);
        assert!(out_dir.join("demo.seq.ron").exists());

        let eval = rt.execute_tool(
            "evaluate_sequence",
            &json!({
                "sequence_path": "demo.seq.ron",
                "output_dir": out_dir.display().to_string(),
                "time_sec": 0.2,
                "apply": false,
            }),
            None,
        );
        assert!(eval.ok, "evaluate_sequence failed: {:?}", eval.error);
        assert_eq!(eval.result["applied"], false);

        if SceneRenderer::new_headless().is_err() {
            let _ = fs::remove_dir_all(&out_dir);
            return;
        }

        let exported = rt.execute_tool(
            "export_video",
            &json!({
                "sequence_path": "demo.seq.ron",
                "output_dir": out_dir.display().to_string(),
                "output_path": "frames",
                "format": "png_sequence",
            }),
            None,
        );
        assert!(exported.ok, "export_video failed: {:?}", exported.error);
        assert_eq!(exported.result["frames"], 6);
        let f0 = fs::read(out_dir.join("frames/frame_00000.png")).unwrap();
        let f5 = fs::read(out_dir.join("frames/frame_00005.png")).unwrap();
        assert_ne!(f0, f5);

        let _ = fs::remove_dir_all(&out_dir);
    }
}
