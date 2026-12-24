use crate::{EngineRuntime, apply_scene_settings_patch, encode_base64};
use flopr_core::{EntityMeta, Light3D, LightKind3D};
use flopr_render::{RenderOptions, SceneRenderer};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

pub(crate) fn tool_definition_compare_lighting() -> Value {
    json!({
        "name": "compare_lighting",
        "description": "Render 2-4 lighting/env3d variants side-by-side non-destructively at the same camera pose.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "variants": { "type": "array", "minItems": 2, "maxItems": 4, "items": { "type": ["string", "object"] } },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "columns": { "type": "integer" },
                "show_ui": { "type": "boolean" },
                "output_path": { "type": "string" }
            }
        }
    })
}

fn stamp_strip_label(img: &mut RgbaImage, x0: u32, y0: u32, width: u32, bar_h: u32, index: usize, r_hint: [u8; 3]) {
    for y in y0..(y0 + bar_h).min(img.height()) {
        for x in x0..(x0 + width).min(img.width()) {
            img.put_pixel(x, y, Rgba([22, 24, 30, 255]));
        }
    }
    let swatch_w = 14u32.min(width.saturating_sub(8));
    for y in (y0 + 3)..(y0 + bar_h.saturating_sub(3)).min(img.height()) {
        for x in (x0 + 4)..(x0 + 4 + swatch_w).min(img.width()) {
            img.put_pixel(x, y, Rgba([r_hint[0], r_hint[1], r_hint[2], 255]));
        }
    }
    for pip in 0..=(index as u32) {
        let px0 = x0 + 8 + swatch_w + pip * 10;
        if px0 + 6 <= x0 + width {
            for y in (y0 + 5)..(y0 + bar_h.saturating_sub(5)).min(img.height()) {
                for x in px0..(px0 + 6) {
                    img.put_pixel(x, y, Rgba([230, 234, 242, 255]));
                }
            }
        }
    }
}

fn luma_stats(img: &RgbaImage) -> (f32, f32, f32, f32, f32) {
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;
    let mut dark = 0usize;
    let mut crushed = 0usize;
    let mut clipped = 0usize;
    let n = (img.width() * img.height()).max(1) as f64;
    for px in img.pixels() {
        let y = 0.2126 * px.0[0] as f64 + 0.7152 * px.0[1] as f64 + 0.0722 * px.0[2] as f64;
        sum += y;
        sum_sq += y * y;
        if y < 32.0 {
            dark += 1;
        }
        if y < 5.0 {
            crushed += 1;
        }
        if y > 245.0 {
            clipped += 1;
        }
    }
    let mean = sum / n;
    let stdev = (sum_sq / n - mean * mean).max(0.0).sqrt();
    (
        mean as f32,
        stdev as f32,
        (dark as f64 / n) as f32,
        (crushed as f64 / n) as f32,
        (clipped as f64 / n) as f32,
    )
}

pub(crate) fn execute_compare_lighting(
    runtime: &mut EngineRuntime,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let Some((device, queue, renderer)) = gpu else {
        return Ok((
            json!({
                "status": "unverified",
                "verified": false,
                "error": "GPU renderer unavailable for compare_lighting"
            }),
            None,
        ));
    };

    let default_variants = vec![
        json!("studio"),
        json!("daylight_interior"),
        json!("twilight_practical"),
        json!("overcast_exterior"),
    ];
    let raw_variants = args
        .get("variants")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
        .cloned()
        .unwrap_or(default_variants);
    if raw_variants.len() < 2 || raw_variants.len() > 4 {
        return Err(String::from("compare_lighting requires 2 to 4 variants"));
    }

    let tile_w = args.get("width").and_then(|v| v.as_u64()).unwrap_or(512).clamp(128, 1280) as u32;
    let tile_h = args.get("height").and_then(|v| v.as_u64()).unwrap_or(288).clamp(96, 720) as u32;
    let cols = args.get("columns").and_then(|v| v.as_u64()).unwrap_or(2).clamp(1, 4) as u32;
    let show_ui = args.get("show_ui").and_then(|v| v.as_bool()).unwrap_or(false);

    // Save state cleanly for guaranteed non-destructive restore.
    let saved_env = runtime.world.env3d.clone();
    let saved_viewport = runtime.world.viewport_size;
    let saved_lights: Vec<(u64, Light3D)> = runtime
        .world
        .ecs
        .query::<(&EntityMeta, &Light3D)>()
        .iter()
        .map(|(m, l)| (m.id, *l))
        .collect();

    let rows = (raw_variants.len() as u32).div_ceil(cols);
    let bar_h = 18u32;
    let mut sheet = RgbaImage::new(tile_w * cols, (tile_h + bar_h) * rows);
    let mut reports = Vec::with_capacity(raw_variants.len());

    let run_res: Result<(), String> = (|| {
        runtime.world.viewport_size = [tile_w, tile_h];
        for (idx, var) in raw_variants.iter().enumerate() {
            runtime.world.env3d = saved_env.clone();
            for &(id, orig_l) in &saved_lights {
                if let Some(&ent) = runtime.world.id_to_entity.get(&id)
                    && let Ok(mut l) = runtime.world.ecs.get::<&mut Light3D>(ent)
                {
                    *l = orig_l;
                }
            }

            let (label, env_patch, light_mul) = if let Some(s) = var.as_str() {
                (s.to_string(), json!({ "preset": s }), 1.0f32)
            } else if let Some(obj) = var.as_object() {
                let lbl = obj
                    .get("name")
                    .or_else(|| obj.get("preset"))
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("variant_{}", idx + 1));
                let ep = if let Some(inner) = obj.get("env3d") {
                    inner.clone()
                } else {
                    Value::Object(obj.clone())
                };
                let lm = obj
                    .get("light_multiplier")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0)
                    .clamp(0.0, 10.0) as f32;
                (lbl, ep, lm)
            } else {
                return Err(String::from("Each variant must be a preset string or object"));
            };

            apply_scene_settings_patch(&mut runtime.world, &json!({ "env3d": env_patch }));
            if (light_mul - 1.0).abs() > 1e-4 {
                for l in runtime.world.ecs.query::<&mut Light3D>().iter() {
                    if !matches!(l.kind, LightKind3D::Directional) {
                        l.intensity *= light_mul;
                    }
                }
            }

            let png = renderer
                .render_to_png(
                    device,
                    queue,
                    &runtime.world,
                    tile_w,
                    tile_h,
                    RenderOptions {
                        show_grid: false,
                        show_colliders: false,
                        show_camera_bounds: false,
                        show_ui,
                        ..Default::default()
                    },
                )
                .map_err(|e| e.to_string())?;
            let tile_img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
            let (mean_luma, stdev_luma, shadow_frac, crushed_frac, highlight_frac) =
                luma_stats(&tile_img);

            let gx = (idx as u32) % cols;
            let gy = (idx as u32) / cols;
            let x0 = gx * tile_w;
            let y0 = gy * (tile_h + bar_h);
            let sc = runtime.world.env3d.sun_color;
            stamp_strip_label(
                &mut sheet,
                x0,
                y0,
                tile_w,
                bar_h,
                idx,
                [
                    (sc[0] * 255.0).clamp(0.0, 255.0) as u8,
                    (sc[1] * 255.0).clamp(0.0, 255.0) as u8,
                    (sc[2] * 255.0).clamp(0.0, 255.0) as u8,
                ],
            );
            image::imageops::overlay(&mut sheet, &tile_img, x0 as i64, (y0 + bar_h) as i64);

            let e = &runtime.world.env3d;
            let sky_luma = 0.2126 * e.sky_top_color[0] + 0.7152 * e.sky_top_color[1] + 0.0722 * e.sky_top_color[2];
            reports.push(json!({
                "index": idx,
                "name": label,
                "sky_mode": format!("{:?}", e.sky_mode),
                "sun_direction": e.sun_direction,
                "sun_color": e.sun_color,
                "sun_intensity": e.sun_intensity,
                "ambient_intensity": e.ambient_intensity,
                "ibl_intensity": e.ibl_intensity,
                "ibl_probe_active": !e.hdri_path.as_deref().unwrap_or("").is_empty() || e.ibl_intensity > 0.01,
                "ibl_sky_luma": (sky_luma * e.ibl_intensity * 100.0).round() / 100.0,
                "fog_enabled": e.fog_enabled,
                "fog_density": e.fog_density,
                "exposure": e.exposure,
                "tonemap": format!("{:?}", e.tonemap),
                "mean_luma": (mean_luma * 100.0).round() / 100.0,
                "contrast_stdev": (stdev_luma * 100.0).round() / 100.0,
                "shadow_fraction": (shadow_frac * 1000.0).round() / 1000.0,
                "crushed_black_pct": (crushed_frac * 10000.0).round() / 100.0,
                "clipped_highlight_fraction": (highlight_frac * 1000.0).round() / 1000.0,
                "clipped_white_pct": (highlight_frac * 10000.0).round() / 100.0,
                "ssr_enabled": e.ssr_enabled,
                "contact_shadows": e.contact_shadows,
                "fxaa_enabled": e.fxaa_enabled,
                "lighting_preset": e.lighting_preset,
            }));
        }
        Ok(())
    })();

    // Always restore original world state even on failure.
    runtime.world.env3d = saved_env;
    runtime.world.viewport_size = saved_viewport;
    for (id, orig_l) in saved_lights {
        if let Some(&ent) = runtime.world.id_to_entity.get(&id)
            && let Ok(mut l) = runtime.world.ecs.get::<&mut Light3D>(ent)
        {
            *l = orig_l;
        }
    }
    run_res?;

    let mut sheet_bytes = Vec::new();
    PngEncoder::new(&mut sheet_bytes)
        .write_image(sheet.as_raw(), sheet.width(), sheet.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    let (saved_path, sheet_b64) = if let Some(out) = args.get("output_path").and_then(|v| v.as_str()) {
        let p = PathBuf::from(out);
        if let Some(par) = p.parent() {
            let _ = fs::create_dir_all(par);
        }
        fs::write(&p, &sheet_bytes).map_err(|e| e.to_string())?;
        (Some(p.display().to_string()), encode_base64(&sheet_bytes))
    } else {
        (None, crate::write_temp_png_and_encode("lighting_compare", &sheet_bytes)?)
    };

    Ok((
        json!({
            "status": "ok",
            "verified": true,
            "tile_size": [tile_w, tile_h],
            "sheet_size": [sheet.width(), sheet.height()],
            "tick": runtime.world.tick,
            "output_path": saved_path,
            "variants": reports,
        }),
        Some(sheet_b64),
    ))
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use flopr_render::SceneRenderer;
    use serde_json::json;

    #[test]
    fn compare_lighting_is_non_destructive_and_unverified_without_gpu() {
        let mut rt = EngineRuntime::new_headless();
        rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None);
        rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Cam", "position": [0, 1.5, 4.0], "camera": { "mode": "perspective3d", "target": [0, 0.5, 0], "active": true } }),
            None,
        );
        rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Box", "mesh": { "kind": "cube" }, "material3d": { "preset": "concrete" } }),
            None,
        );

        let no_gpu = rt.execute_tool("compare_lighting", &json!({}), None);
        assert!(no_gpu.ok);
        assert_eq!(no_gpu.result["status"].as_str(), Some("unverified"));

        let Ok((dev, q, mut ren)) = SceneRenderer::new_headless() else {
            return;
        };
        let orig_env = rt.world.env3d.clone();
        let orig_vp = rt.world.viewport_size;
        let out_file = std::env::temp_dir().join("flopr_s4_light_cmp.png");
        let _ = std::fs::remove_file(&out_file);
        let cmp = rt.execute_tool(
            "compare_lighting",
            &json!({
                "variants": ["studio", "daylight_interior", "twilight_practical", "overcast_exterior"],
                "width": 256,
                "height": 144,
                "output_path": out_file.display().to_string()
            }),
            Some((&dev, &q, &mut ren)),
        );
        assert!(cmp.ok, "{:?}", cmp.error);
        assert_eq!(cmp.result["status"].as_str(), Some("ok"));
        assert_eq!(cmp.result["variants"].as_array().unwrap().len(), 4);
        let first_v = &cmp.result["variants"][0];
        assert!(first_v.get("mean_luma").is_some());
        assert!(first_v.get("clipped_white_pct").is_some());
        assert!(first_v.get("crushed_black_pct").is_some());
        assert!(out_file.is_file());
        assert_eq!(rt.world.env3d, orig_env);
        assert_eq!(rt.world.viewport_size, orig_vp);
        let _ = std::fs::remove_file(&out_file);
    }

    #[test]
    fn lighting_preset_and_exposure_metrics_work() {
        let mut rt = EngineRuntime::new_headless();
        rt.execute_tool(
            "set_scene_settings",
            &json!({ "env3d": { "lighting_preset": "neon_rain" } }),
            None,
        );
        assert_eq!(rt.world.env3d.lighting_preset.as_deref(), Some("neon_rain"));
        assert!(rt.world.env3d.ssr_enabled);
        assert!(rt.world.env3d.contact_shadows);
        assert!(rt.world.env3d.fxaa_enabled);
    }
}
