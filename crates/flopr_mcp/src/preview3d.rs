use flopr_core::{
    Animator3D, Camera, CameraMode, EngineWorld, EntityData, Environment3D, Light3D, LightKind3D,
    Material3D, Mesh3D, MeshKind, TonemapMode3D, ViewMode, rotation_deg_looking_at,
};
use flopr_render::{RenderOptions, SceneRenderer};
use image::{GenericImageView, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder, imageops};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub(crate) struct PreviewOptions3D {
    pub dual_angle: bool,
    pub toon_steps: Option<u8>,
    pub diffuse_wrap: Option<f32>,
    pub rim_strength: Option<f32>,
    pub outline_width: Option<f32>,
    pub tonemap: Option<TonemapMode3D>,
    pub reference_path: Option<PathBuf>,
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn spawn_directional_light(
    pw: &mut EngineWorld,
    name: &str,
    dir: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    cast_shadows: bool,
) {
    let mut ent = EntityData::new_empty(0, name);
    ent.transform.rotation_deg = rotation_deg_looking_at([0.0, 0.0, 0.0], dir, [0.0, 1.0, 0.0]);
    ent.light3d = Some(Light3D {
        kind: LightKind3D::Directional,
        color,
        intensity,
        cast_shadows,
        enabled: true,
        ..Default::default()
    });
    pw.spawn_from_data(ent);
}

fn setup_preview_world(
    world: &EngineWorld,
    rel: &str,
    spec_name: &str,
    opts: &PreviewOptions3D,
) -> (EngineWorld, u64, u64) {
    let mut pw = EngineWorld::new();
    pw.project_root = world.project_root.clone();
    pw.view_mode = ViewMode::Mode3D;
    pw.env3d = Environment3D::from_preset("studio").unwrap_or_default();
    pw.env3d.tonemap = opts.tonemap.unwrap_or(TonemapMode3D::AgX);
    pw.post_process.bloom_threshold = 1.05;
    pw.post_process.bloom_intensity = 0.22;

    let (sun_dir, sun_col, sun_int) = (
        pw.env3d.sun_direction,
        pw.env3d.sun_color,
        pw.env3d.sun_intensity,
    );
    spawn_directional_light(
        &mut pw,
        "StudioKeyLight",
        sun_dir,
        sun_col,
        sun_int,
        true,
    );
    spawn_directional_light(
        &mut pw,
        "StudioFillLight",
        [0.60, -0.30, -0.74],
        [0.76, 0.85, 1.0],
        0.60,
        false,
    );
    spawn_directional_light(
        &mut pw,
        "StudioRimLight",
        [-0.20, -0.42, 0.88],
        [0.92, 0.95, 1.0],
        0.90,
        false,
    );

    let mut cam_ent = EntityData::new_empty(0, "PreviewCam");
    cam_ent.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 42.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    let cam_id = pw.spawn_from_data(cam_ent);

    let mut model_ent = EntityData::new_empty(0, spec_name);
    model_ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(rel.to_string()),
        ..Default::default()
    });
    if opts.toon_steps.is_some_and(|s| s > 0)
        || opts.diffuse_wrap.is_some_and(|w| w > 0.0)
        || opts.rim_strength.is_some_and(|r| r > 0.0)
        || opts.outline_width.is_some_and(|w| w > 0.0)
    {
        model_ent.material3d = Some(Material3D {
            toon_steps: opts.toon_steps.unwrap_or(0),
            diffuse_wrap: opts.diffuse_wrap.unwrap_or(0.0),
            rim_strength: opts.rim_strength.unwrap_or(0.0),
            outline_width: opts.outline_width.unwrap_or(0.0),
            ..Default::default()
        });
    }
    let model_id = pw.spawn_from_data(model_ent);
    (pw, cam_id, model_id)
}

fn set_cam_orbit(
    pw: &mut EngineWorld,
    cam_id: u64,
    center: [f32; 3],
    dir: [f32; 3],
    dist: f32,
    fov_deg: f32,
) {
    let n = normalize3(dir);
    let pos = [
        center[0] + n[0] * dist,
        center[1] + n[1] * dist,
        center[2] + n[2] * dist,
    ];
    if let Some(&ent) = pw.id_to_entity.get(&cam_id) {
        if let Ok(mut tr) = pw.ecs.get::<&mut flopr_core::Transform>(ent) {
            tr.position = pos;
        }
        if let Ok(mut cam) = pw.ecs.get::<&mut Camera>(ent) {
            cam.mode = CameraMode::Perspective3D {
                fov_deg,
                target: center,
            };
        }
    }
}

fn compose_grid(
    frames: &[Vec<u8>],
    cols: u32,
    rows: u32,
    cell_w: u32,
    cell_h: u32,
) -> Result<Vec<u8>, String> {
    let total_w = cell_w * cols;
    let total_h = cell_h * rows;
    let mut canvas = RgbaImage::from_pixel(total_w, total_h, Rgba([24, 27, 34, 255]));
    for (idx, bytes) in frames.iter().take((cols * rows) as usize).enumerate() {
        let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * cell_w;
        let oy = row * cell_h;
        let (iw, ih) = img.dimensions();
        for y in 0..ih.min(cell_h) {
            for x in 0..iw.min(cell_w) {
                let p = img.get_pixel(x, y);
                canvas.put_pixel(ox + x, oy + y, p);
            }
        }
    }
    let divider = Rgba([38, 42, 52, 255]);
    for c in 1..cols {
        let x0 = (c * cell_w).saturating_sub(1);
        let x1 = (c * cell_w).min(total_w.saturating_sub(1));
        for y in 0..total_h {
            canvas.put_pixel(x0, y, divider);
            canvas.put_pixel(x1, y, divider);
        }
    }
    for r in 1..rows {
        let y0 = (r * cell_h).saturating_sub(1);
        let y1 = (r * cell_h).min(total_h.saturating_sub(1));
        for x in 0..total_w {
            canvas.put_pixel(x, y0, divider);
            canvas.put_pixel(x, y1, divider);
        }
    }
    let mut out = Vec::new();
    let enc = PngEncoder::new(&mut out);
    enc.write_image(
        canvas.as_raw(),
        total_w,
        total_h,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|e| e.to_string())?;
    Ok(out)
}

fn load_reference_cell(path: &Path, cell_w: u32, cell_h: u32) -> Result<Vec<u8>, String> {
    let img = image::open(path)
        .map_err(|e| format!("Failed to read reference_path '{}': {e}", path.display()))?;
    let (iw, ih) = img.dimensions();
    let max_w = cell_w.saturating_sub(16).max(1);
    let max_h = cell_h.saturating_sub(16).max(1);
    let scale = (max_w as f32 / iw.max(1) as f32).min(max_h as f32 / ih.max(1) as f32);
    let nw = ((iw as f32 * scale).round() as u32).clamp(1, max_w);
    let nh = ((ih as f32 * scale).round() as u32).clamp(1, max_h);
    let resized = imageops::resize(&img.to_rgba8(), nw, nh, imageops::FilterType::Lanczos3);
    let mut canvas = RgbaImage::from_pixel(cell_w, cell_h, Rgba([130, 138, 152, 255]));
    let ox = (cell_w - nw) / 2;
    let oy = (cell_h - nh) / 2;
    imageops::overlay(&mut canvas, &resized, ox as i64, oy as i64);
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(
            canvas.as_raw(),
            cell_w,
            cell_h,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn compute_closeup_framing(aabb_min: [f32; 3], aabb_max: [f32; 3]) -> ([f32; 3], f32, f32) {
    let size_x = (aabb_max[0] - aabb_min[0]).max(0.05);
    let size_y = (aabb_max[1] - aabb_min[1]).max(0.05);
    let size_z = (aabb_max[2] - aabb_min[2]).max(0.05);
    let cx = (aabb_min[0] + aabb_max[0]) * 0.5;
    let cy = (aabb_min[1] + aabb_max[1]) * 0.5;
    let cz = (aabb_min[2] + aabb_max[2]) * 0.5;
    let is_tall = size_y > size_x.max(size_z) * 1.15;
    let (focus_center, focus_extent, depth_pad) = if is_tall {
        let y_lo = aabb_max[1] - size_y * 0.46;
        let fcy = (y_lo + aabb_max[1]) * 0.5;
        let fhy = (aabb_max[1] - y_lo) * 0.5;
        let fhx = (size_x * 0.5).min(fhy * 1.25).max(0.08);
        let fhz = (size_z * 0.5).min(fhy * 1.15).max(0.08);
        ([cx, fcy, cz], fhy.max(fhx * 0.95), fhz)
    } else {
        let fcy = cy + size_y * 0.08;
        let fhx = size_x * 0.38;
        let fhy = size_y * 0.38;
        let fhz = size_z * 0.36;
        ([cx, fcy, cz], fhy.max(fhx * 0.92), fhz)
    };
    let fov_deg = 34.0_f32;
    let dist = (focus_extent.max(0.10) / (fov_deg.to_radians() * 0.5).tan()) * 1.40 + depth_pad;
    (focus_center, dist, fov_deg)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_model3d_preview(
    world: &EngineWorld,
    rel: &str,
    spec_name: &str,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    preview_mode: &str,
    preview_anim: Option<&str>,
    anim_duration: Option<f32>,
    preview_opts: PreviewOptions3D,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Vec<u8>, &'static str), String> {
    let center = [
        (aabb_min[0] + aabb_max[0]) * 0.5,
        (aabb_min[1] + aabb_max[1]) * 0.5,
        (aabb_min[2] + aabb_max[2]) * 0.5,
    ];
    let hx = (aabb_max[0] - aabb_min[0]) * 0.5;
    let hy = (aabb_max[1] - aabb_min[1]) * 0.5;
    let hz = (aabb_max[2] - aabb_min[2]) * 0.5;
    let radius = (hx * hx + hy * hy + hz * hz).sqrt().max(0.25);
    let base_fov = 42.0_f32;
    let turnaround_dist = (radius / (base_fov.to_radians() * 0.5).sin()) * 1.08;

    let (mut pw, cam_id, model_id) = setup_preview_world(world, rel, spec_name, &preview_opts);
    pw.env3d.shadow_distance = (2.4 * (turnaround_dist + radius)).clamp(3.0, 90.0);

    let mut owned_gpu = match gpu {
        Some((d, q, r)) => Err((d, q, r)),
        None => Ok(SceneRenderer::new_headless().map_err(|e| e.to_string())?),
    };

    let mode_norm = preview_mode.trim().to_ascii_lowercase();
    let character_sheet = mode_norm == "character_sheet";
    let character_sheet_full = mode_norm == "character_sheet_full";
    let head_sheet = mode_norm == "head_sheet";
    let sheet_like = character_sheet || character_sheet_full || head_sheet;
    let turnaround_mode = matches!(mode_norm.as_str(), "" | "turnaround" | "single");
    if sheet_like || turnaround_mode {
        let mut floor = EntityData::new_empty(0, "StudioFloor");
        let s = (radius * 6.5).max(3.5);
        floor.transform.position = [center[0], aabb_min[1] - 0.002, center[2]];
        floor.transform.scale = [s, 1.0, s];
        floor.mesh = Some(Mesh3D {
            kind: MeshKind::Plane,
            cast_shadows: false,
            receive_shadows: true,
            ..Default::default()
        });
        floor.material3d = Some(Material3D {
            base_color: [0.34, 0.37, 0.42, 1.0],
            metallic: 0.0,
            roughness: 0.92,
            ..Default::default()
        });
        pw.spawn_from_data(floor);
    }
    let mut render_frame = |pw: &EngineWorld, w: u32, h: u32| -> Result<Vec<u8>, String> {
        let opts = RenderOptions {
            show_grid: !sheet_like,
            ..Default::default()
        };
        match &mut owned_gpu {
            Err((d, q, r)) => r.render_to_png(d, q, pw, w, h, opts).map_err(|e| e.to_string()),
            Ok((d, q, r)) => r.render_to_png(d, q, pw, w, h, opts).map_err(|e| e.to_string()),
        }
    };

    if mode_norm == "closeup" || sheet_like {
        if let Some(clip) = preview_anim
            && let Some(&ent) = pw.id_to_entity.get(&model_id)
        {
            let _ = pw.ecs.insert_one(
                ent,
                Animator3D {
                    current_clip: clip.to_string(),
                    playing: true,
                    looping: true,
                    speed: 1.0,
                    ..Default::default()
                },
            );
        }
        let (c_center, c_dist, c_fov) = compute_closeup_framing(aabb_min, aabb_max);
        let ref_cell = preview_opts
            .reference_path
            .as_deref()
            .map(|p| load_reference_cell(p, 512, 512))
            .transpose()?;

        if head_sheet {
            let head_shots = [
                (c_center, [0.0, 0.0, 1.0], c_dist, c_fov),
                (c_center, [1.0, 0.0, 0.0], c_dist, c_fov),
                (c_center, [0.65, 0.12, 0.75], c_dist, c_fov),
                (c_center, [0.0, 0.05, -1.0], c_dist, c_fov),
            ];
            let mut cells = Vec::with_capacity(6);
            if let Some(rc) = ref_cell {
                cells.push(rc);
                for (target, dir, dist, fov) in head_shots {
                    set_cam_orbit(&mut pw, cam_id, target, dir, dist, fov);
                    cells.push(render_frame(&pw, 512, 512)?);
                }
                set_cam_orbit(&mut pw, cam_id, center, [0.68, 0.28, 0.92], turnaround_dist * 1.12, base_fov);
                cells.push(render_frame(&pw, 512, 512)?);
                return Ok((compose_grid(&cells, 3, 2, 512, 512)?, "head_sheet"));
            }
            for (target, dir, dist, fov) in head_shots {
                set_cam_orbit(&mut pw, cam_id, target, dir, dist, fov);
                cells.push(render_frame(&pw, 512, 512)?);
            }
            return Ok((compose_grid(&cells, 2, 2, 512, 512)?, "head_sheet"));
        }

        if character_sheet_full || (character_sheet && ref_cell.is_some()) {
            let front = [0.0, 0.0, 1.0];
            let mut cells = Vec::with_capacity(6);
            let mut shots = vec![
                (c_center, front, c_dist, c_fov),
                (c_center, [1.0, 0.0, 0.0], c_dist, c_fov),
                (center, front, turnaround_dist, base_fov),
                (center, [1.0, 0.0, 0.0], turnaround_dist, base_fov),
            ];
            if let Some(rc) = ref_cell {
                cells.push(rc);
                shots.push((center, [0.68, 0.28, 0.92], turnaround_dist * 1.12, base_fov));
            } else {
                shots.push((center, [0.0, 0.14, -1.0], turnaround_dist, base_fov));
                shots.push((center, [0.68, 0.28, 0.92], turnaround_dist * 1.12, base_fov));
            }
            for (target, dir, dist, fov) in shots {
                set_cam_orbit(&mut pw, cam_id, target, dir, dist, fov);
                cells.push(render_frame(&pw, 512, 512)?);
            }
            let mode_name = if character_sheet_full {
                "character_sheet_full"
            } else {
                "character_sheet"
            };
            return Ok((compose_grid(&cells, 3, 2, 512, 512)?, mode_name));
        }

        if character_sheet {
            let front = [0.0, 0.0, 1.0];
            let shots = [
                (c_center, front, c_dist, c_fov),
                (center, front, turnaround_dist, base_fov),
                (center, [1.0, 0.0, 0.0], turnaround_dist, base_fov),
                (center, [0.68, 0.28, 0.92], turnaround_dist * 1.12, base_fov),
            ];
            let mut cells = Vec::with_capacity(shots.len());
            for (target, dir, dist, fov) in shots {
                set_cam_orbit(&mut pw, cam_id, target, dir, dist, fov);
                cells.push(render_frame(&pw, 512, 512)?);
            }
            return Ok((compose_grid(&cells, 2, 2, 512, 512)?, "character_sheet"));
        }
        let closeup_angles = [
            [0.0, 0.05, 1.0],
            [0.48, 0.14, 0.87],
            [-0.48, 0.14, 0.87],
            [-0.25, 0.20, -0.95],
        ];
        let mut cells = Vec::with_capacity(6);
        let has_ref = ref_cell.is_some();
        if let Some(rc) = ref_cell {
            cells.push(rc);
        }
        for dir in closeup_angles {
            set_cam_orbit(&mut pw, cam_id, c_center, dir, c_dist, c_fov);
            cells.push(render_frame(&pw, 512, 512)?);
        }
        if has_ref {
            set_cam_orbit(&mut pw, cam_id, center, [0.68, 0.28, 0.92], turnaround_dist * 1.12, base_fov);
            cells.push(render_frame(&pw, 512, 512)?);
            return Ok((compose_grid(&cells, 3, 2, 512, 512)?, "closeup"));
        }
        let png = compose_grid(&cells, 2, 2, 512, 512)?;
        return Ok((png, "closeup"));
    }

    let is_dual_anim = mode_norm == "anim_strip_dual"
        || (preview_opts.dual_angle && (preview_anim.is_some() || mode_norm == "anim_strip"));
    let want_anim_strip = is_dual_anim || preview_anim.is_some() || mode_norm == "anim_strip";

    if want_anim_strip {
        let clip_name = preview_anim.unwrap_or("").to_string();
        let dur = anim_duration.unwrap_or(1.0).max(0.05);
        let anim_dist = (radius / (base_fov.to_radians() * 0.5).sin()) * 1.04;
        if let Some(&ent) = pw.id_to_entity.get(&model_id) {
            let _ = pw.ecs.insert_one(
                ent,
                Animator3D {
                    current_clip: clip_name,
                    playing: true,
                    looping: true,
                    speed: 1.0,
                    ..Default::default()
                },
            );
        }
        let phases = [0.0_f32, 0.25, 0.5, 0.75];
        if is_dual_anim {
            let mut cells = Vec::with_capacity(8);
            for dir in [[0.68, 0.24, 0.88], [0.96, 0.16, 0.22]] {
                set_cam_orbit(&mut pw, cam_id, center, dir, anim_dist, base_fov);
                for frac in phases {
                    if let Some(&ent) = pw.id_to_entity.get(&model_id)
                        && let Ok(mut anim) = pw.ecs.get::<&mut Animator3D>(ent)
                    {
                        anim.time = dur * frac;
                    }
                    cells.push(render_frame(&pw, 512, 512)?);
                }
            }
            let png = compose_grid(&cells, 4, 2, 512, 512)?;
            return Ok((png, "anim_strip"));
        }
        set_cam_orbit(
            &mut pw,
            cam_id,
            center,
            [0.72, 0.26, 0.86],
            anim_dist,
            base_fov,
        );
        let mut cells = Vec::with_capacity(4);
        for frac in phases {
            if let Some(&ent) = pw.id_to_entity.get(&model_id)
                && let Ok(mut anim) = pw.ecs.get::<&mut Animator3D>(ent)
            {
                anim.time = dur * frac;
            }
            cells.push(render_frame(&pw, 512, 512)?);
        }
        let png = compose_grid(&cells, 2, 2, 512, 512)?;
        return Ok((png, "anim_strip"));
    }

    if mode_norm == "single" {
        set_cam_orbit(
            &mut pw,
            cam_id,
            center,
            [0.75, 0.38, 0.85],
            turnaround_dist,
            base_fov,
        );
        let png = render_frame(&pw, 768, 768)?;
        return Ok((png, "single"));
    }

    let angles = [
        [0.75, 0.40, 0.85],
        [0.0, 0.14, 1.0],
        [1.0, 0.18, 0.0],
        [-0.55, 0.35, -0.85],
    ];
    let mut cells = Vec::with_capacity(6);
    if let Some(ref_path) = preview_opts.reference_path.as_deref() {
        cells.push(load_reference_cell(ref_path, 512, 512)?);
        for dir in angles {
            set_cam_orbit(&mut pw, cam_id, center, dir, turnaround_dist, base_fov);
            cells.push(render_frame(&pw, 512, 512)?);
        }
        let (c_center, c_dist, c_fov) = compute_closeup_framing(aabb_min, aabb_max);
        set_cam_orbit(&mut pw, cam_id, c_center, [0.0, 0.04, 1.0], c_dist, c_fov);
        cells.push(render_frame(&pw, 512, 512)?);
        return Ok((compose_grid(&cells, 3, 2, 512, 512)?, "turnaround"));
    }
    for dir in angles {
        set_cam_orbit(&mut pw, cam_id, center, dir, turnaround_dist, base_fov);
        cells.push(render_frame(&pw, 512, 512)?);
    }
    let png = compose_grid(&cells, 2, 2, 512, 512)?;
    Ok((png, "turnaround"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    #[test]
    fn closeup_framing_targets_upper_portion_on_tall_models() {
        let (center, dist, fov) =
            compute_closeup_framing([-0.55, 0.0, -0.25], [0.55, 1.70, 0.25]);
        assert!(center[1] > 1.25 && center[1] < 1.40, "center={center:?}");
        assert!(dist > 1.0 && dist < 2.6, "dist={dist}");
        assert!((fov - 34.0).abs() < 1e-4);
    }

    #[test]
    fn preview_modes_render_expected_resolutions_when_gpu_available() {
        let Ok((d, q, mut r)) = SceneRenderer::new_headless() else {
            return;
        };
        let dir = std::env::temp_dir().join("flopr_preview3d_res_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets/models")).unwrap();
        let spec: flopr_mesh::spec::Model3DSpec = serde_json::from_value(serde_json::json!({
            "name": "PreviewTestChar",
            "parts": [
                {
                    "name": "body",
                    "geometry": {
                        "SubdivBox": {
                            "size": [0.45, 1.6, 0.3],
                            "subdivisions": 1
                        }
                    }
                }
            ]
        }))
        .unwrap();
        let compiled = flopr_mesh::compile_spec(&spec).unwrap();
        std::fs::write(dir.join("assets/models/test.glb"), &compiled.glb_bytes).unwrap();
        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let (turn_png, turn_mode) = render_model3d_preview(
            &world,
            "assets/models/test.glb",
            "PreviewTestChar",
            compiled.aabb_min,
            compiled.aabb_max,
            "turnaround",
            None,
            None,
            PreviewOptions3D::default(),
            Some((&d, &q, &mut r)),
        )
        .unwrap();
        assert_eq!(turn_mode, "turnaround");
        assert_eq!(
            image::load_from_memory(&turn_png).unwrap().dimensions(),
            (1024, 1024)
        );

        let (close_png, close_mode) = render_model3d_preview(
            &world,
            "assets/models/test.glb",
            "PreviewTestChar",
            compiled.aabb_min,
            compiled.aabb_max,
            "closeup",
            None,
            None,
            PreviewOptions3D {
                toon_steps: Some(4),
                rim_strength: Some(0.6),
                ..Default::default()
            },
            Some((&d, &q, &mut r)),
        )
        .unwrap();
        assert_eq!(close_mode, "closeup");
        assert_eq!(
            image::load_from_memory(&close_png).unwrap().dimensions(),
            (1024, 1024)
        );

        let (character_png, character_mode) = render_model3d_preview(
            &world,
            "assets/models/test.glb",
            "PreviewTestChar",
            compiled.aabb_min,
            compiled.aabb_max,
            "character_sheet",
            None,
            None,
            PreviewOptions3D::default(),
            Some((&d, &q, &mut r)),
        )
        .unwrap();
        assert_eq!(character_mode, "character_sheet");
        assert_eq!(
            image::load_from_memory(&character_png).unwrap().dimensions(),
            (1024, 1024)
        );

        let (dual_png, dual_mode) = render_model3d_preview(
            &world,
            "assets/models/test.glb",
            "PreviewTestChar",
            compiled.aabb_min,
            compiled.aabb_max,
            "anim_strip",
            Some(""),
            Some(1.0),
            PreviewOptions3D {
                dual_angle: true,
                ..Default::default()
            },
            Some((&d, &q, &mut r)),
        )
        .unwrap();
        assert_eq!(dual_mode, "anim_strip");
        assert_eq!(
            image::load_from_memory(&dual_png).unwrap().dimensions(),
            (2048, 1024)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
