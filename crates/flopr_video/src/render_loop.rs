use crate::audio_mix::{compute_audio_envelopes, mix_sequence_audio};
use crate::encode::FrameSink;
use crate::{VideoError, VideoExportConfig, VideoExportReport, VideoFormat};
use flopr_core::components::{Camera, ViewMode};
use flopr_core::world::EngineWorld;
use flopr_render::{RenderOptions, SceneRenderer};
use flopr_timeline::{EvalContext, SceneBaseSnapshot, Sequence, evaluate_sequence};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn path(&self) -> Option<&PathBuf> {
        self.0.as_ref()
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn srgb_u8_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut arr = [0.0f32; 256];
        for (i, slot) in arr.iter_mut().enumerate() {
            let s = i as f32 / 255.0;
            *slot = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
        }
        arr
    })
}

fn linear_to_srgb_u8(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

pub fn export_sequence_video<F>(
    world: &mut EngineWorld,
    seq: &Sequence,
    config: &VideoExportConfig,
    progress_cb: F,
) -> Result<VideoExportReport, VideoError>
where
    F: FnMut(u32, u32),
{
    let (device, queue, mut renderer) = SceneRenderer::new_headless()?;
    export_sequence_video_with_renderer(
        &device,
        &queue,
        &mut renderer,
        world,
        seq,
        config,
        progress_cb,
    )
}

pub fn export_sequence_video_with_renderer<F>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut SceneRenderer,
    world: &mut EngineWorld,
    seq: &Sequence,
    config: &VideoExportConfig,
    mut progress_cb: F,
) -> Result<VideoExportReport, VideoError>
where
    F: FnMut(u32, u32),
{
    let started = Instant::now();
    seq.validate()?;
    let (start_sec, end_sec) = config.validate(seq.duration)?;
    let export_dur = end_sec - start_sec;
    let total_frames = ((export_dur * config.fps).round().max(1.0)) as u32;

    let base = SceneBaseSnapshot::capture(world);
    let result = export_inner(
        device,
        queue,
        renderer,
        world,
        &base,
        seq,
        config,
        start_sec,
        end_sec,
        export_dur,
        total_frames,
        &mut progress_cb,
        started,
    );
    // Always restore scene world even if encoding or rendering fails mid-export.
    base.restore(world);
    result
}

#[allow(clippy::too_many_arguments)]
fn export_inner<F>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut SceneRenderer,
    world: &mut EngineWorld,
    base: &SceneBaseSnapshot,
    seq: &Sequence,
    config: &VideoExportConfig,
    start_sec: f32,
    end_sec: f32,
    export_dur: f32,
    total_frames: u32,
    progress_cb: &mut F,
    started: Instant,
) -> Result<VideoExportReport, VideoError>
where
    F: FnMut(u32, u32),
{
    let project_root = world.project_root.clone();
    let envelopes = if seq.has_audio_reactive_modifiers() {
        compute_audio_envelopes(seq, project_root.as_deref(), seq.duration, config.fps.max(30.0))?
    } else {
        Vec::new()
    };

    let mixed_audio = mix_sequence_audio(
        seq,
        project_root.as_deref(),
        start_sec,
        end_sec,
        config.sample_rate,
    )?;

    let mut report_audio_path: Option<PathBuf> = None;
    let mut temp_ffmpeg_audio = TempFileGuard(None);
    if let Some(audio) = &mixed_audio {
        match config.format {
            VideoFormat::PngSequence => {
                std::fs::create_dir_all(&config.output_path)?;
                let wav_path = config.output_path.join("audio.wav");
                audio.save_wav(&wav_path).map_err(|e| VideoError::Audio(e.to_string()))?;
                report_audio_path = Some(wav_path);
            }
            VideoFormat::Mp4 | VideoFormat::WebM => {
                let tmp_name = format!(
                    ".flopr_tmp_audio_{}.wav",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0)
                );
                let wav_path = config
                    .output_path
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join(tmp_name);
                if let Some(p) = wav_path.parent()
                    && !p.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(p)?;
                }
                let guard = TempFileGuard::new(wav_path.clone());
                audio.save_wav(&wav_path).map_err(|e| VideoError::Audio(e.to_string()))?;
                temp_ffmpeg_audio = guard;
            }
            VideoFormat::Gif => {}
        }
    }

    let mut sink = FrameSink::open(config, temp_ffmpeg_audio.path().map(|p| p.as_path()))?;
    let capture = renderer.create_video_capture_target(device, config.width, config.height);
    renderer.warmup_world_textures(device, queue, world);

    let options = RenderOptions {
        show_ui: true,
        ..Default::default()
    };

    let eval_ctx = EvalContext::new(project_root.as_deref(), &envelopes);
    let dt = 1.0_f64 / config.fps as f64;
    let mb_samples = config.motion_blur_samples.clamp(1, 16);
    let shutter_fraction = (config.shutter_angle_deg.clamp(0.0, 360.0) / 360.0) as f64;
    let px_bytes = (config.width * config.height * 4) as usize;
    let mut frame_rgba = Vec::with_capacity(px_bytes);
    let mut sub_rgba = Vec::with_capacity(px_bytes);
    let mut accum = if mb_samples > 1 {
        vec![0.0f32; px_bytes]
    } else {
        Vec::new()
    };
    let srgb_lut = srgb_u8_to_linear_lut();

    for frame_idx in 0..total_frames {
        let base_t = start_sec as f64 + (frame_idx as f64) * dt;
        if mb_samples <= 1 {
            evaluate_sequence(world, base, seq, base_t as f32, &eval_ctx)?;
            apply_transparent_bg_if_needed(world, config.transparent_bg);
            renderer.render_to_rgba_into(
                device,
                queue,
                world,
                &capture,
                options.clone(),
                &mut frame_rgba,
            )?;
        } else {
            accum.fill(0.0);
            for s in 0..mb_samples {
                let offset_norm = ((s as f64 + 0.5) / mb_samples as f64) - 0.5;
                let sub_t = (base_t + offset_norm * shutter_fraction * dt).max(0.0) as f32;
                evaluate_sequence(world, base, seq, sub_t, &eval_ctx)?;
                apply_transparent_bg_if_needed(world, config.transparent_bg);
                renderer.render_to_rgba_into(
                    device,
                    queue,
                    world,
                    &capture,
                    options.clone(),
                    &mut sub_rgba,
                )?;
                for (i, chunk) in sub_rgba.chunks_exact(4).enumerate() {
                    let b = i * 4;
                    accum[b] += srgb_lut[chunk[0] as usize];
                    accum[b + 1] += srgb_lut[chunk[1] as usize];
                    accum[b + 2] += srgb_lut[chunk[2] as usize];
                    accum[b + 3] += chunk[3] as f32 / 255.0;
                }
            }
            frame_rgba.resize(px_bytes, 0);
            let inv = 1.0 / mb_samples as f32;
            for i in 0..(config.width * config.height) as usize {
                let b = i * 4;
                frame_rgba[b] = linear_to_srgb_u8(accum[b] * inv);
                frame_rgba[b + 1] = linear_to_srgb_u8(accum[b + 1] * inv);
                frame_rgba[b + 2] = linear_to_srgb_u8(accum[b + 2] * inv);
                frame_rgba[b + 3] = ((accum[b + 3] * inv).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        sink.write_frame(&frame_rgba)?;
        progress_cb(frame_idx + 1, total_frames);
    }

    sink.finish()?;

    Ok(VideoExportReport {
        output_path: config.output_path.clone(),
        audio_path: report_audio_path,
        format: config.format,
        frames: total_frames,
        fps: config.fps,
        duration_sec: export_dur,
        width: config.width,
        height: config.height,
        has_audio: mixed_audio.is_some(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

fn apply_transparent_bg_if_needed(world: &mut EngineWorld, transparent_bg: bool) {
    if !transparent_bg || world.view_mode != ViewMode::Mode2D {
        return;
    }
    for cam in world.ecs.query_mut::<&mut Camera>() {
        if cam.active {
            cam.clear_color[3] = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::components::{CameraMode, EntityData, MeshKind};
    use flopr_sfx::SfxSpec;
    use flopr_timeline::{AudioClipSpan, EntityProperty, Interpolation, Keyframe, PropertyTarget, Track, TrackKind, TrackValue};

    fn make_animated_3d_world() -> EngineWorld {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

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
        world.spawn_from_data(cam);

        let mut cube = EntityData::new_empty(0, "HeroCube");
        cube.transform.position = [-2.0, 0.5, 0.0];
        cube.mesh = Some(flopr_core::Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        world.spawn_from_data(cube);
        world
    }

    fn make_motion_sequence(audio_path: Option<String>) -> Sequence {
        let mut tracks = vec![Track {
            name: "MoveCube".into(),
            enabled: true,
            muted: false,
            kind: TrackKind::Property {
                target: PropertyTarget::Entity {
                    entity: "HeroCube".into(),
                    property: EntityProperty::Position,
                },
                keyframes: vec![
                    Keyframe {
                        time: 0.0,
                        value: TrackValue::Vec3([-2.0, 0.5, 0.0]),
                        interp: Interpolation::ease_in_out(),
                    },
                    Keyframe {
                        time: 0.4,
                        value: TrackValue::Vec3([2.0, 1.0, 0.0]),
                        interp: Interpolation::Linear,
                    },
                ],
                modifiers: vec![],
            },
        }];
        if let Some(path) = audio_path {
            tracks.push(Track {
                name: "Sfx".into(),
                enabled: true,
                muted: false,
                kind: TrackKind::Audio {
                    clips: vec![AudioClipSpan {
                        path,
                        start: 0.0,
                        duration: Some(0.4),
                        trim_start: 0.0,
                        volume: 0.8,
                        fade_in: 0.01,
                        fade_out: 0.05,
                        looping: false,
                    }],
                },
            });
        }
        Sequence {
            name: "ClipTest".into(),
            fps: 15.0,
            duration: 0.4,
            width: 160,
            height: 90,
            tracks,
            ..Default::default()
        }
    }

    #[test]
    fn headless_png_sequence_gif_motion_blur_and_mp4_export() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = make_animated_3d_world();
        let root = std::env::temp_dir().join("flopr_video_headless_export_test");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let sfx_path = root.join("beep.sfx.ron");
        std::fs::write(
            &sfx_path,
            SfxSpec::from_preset(flopr_sfx::PresetKind::Coin)
                .to_ron_pretty()
                .unwrap(),
        )
        .unwrap();
        let seq = make_motion_sequence(Some(sfx_path.to_string_lossy().to_string()));

        // 1. PNG sequence with synchronized audio.wav
        let png_dir = root.join("frames");
        let cfg_png = VideoExportConfig {
            width: 160,
            height: 90,
            fps: 15.0,
            format: VideoFormat::PngSequence,
            output_path: png_dir.clone(),
            ..Default::default()
        };
        let rep_png = export_sequence_video_with_renderer(
            &device,
            &queue,
            &mut renderer,
            &mut world,
            &seq,
            &cfg_png,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(rep_png.frames, 6);
        assert!(rep_png.has_audio);
        assert!(png_dir.join("audio.wav").exists());
        let f0 = std::fs::read(png_dir.join("frame_00000.png")).unwrap();
        let f5 = std::fs::read(png_dir.join("frame_00005.png")).unwrap();
        assert_ne!(f0, f5, "animated cube must move across exported frames");

        // World must be restored back to initial Cube position [-2.0, 0.5, 0.0]
        let restored_pos = world
            .ecs
            .query::<(&flopr_core::EntityMeta, &flopr_core::Transform)>()
            .iter()
            .find(|(m, _)| m.name == "HeroCube")
            .unwrap()
            .1
            .position;
        assert_eq!(restored_pos, [-2.0, 0.5, 0.0]);

        // 2. Motion blur + pure-Rust GIF export
        let gif_path = root.join("clip.gif");
        let cfg_gif = VideoExportConfig {
            width: 160,
            height: 90,
            fps: 15.0,
            format: VideoFormat::Gif,
            output_path: gif_path.clone(),
            motion_blur_samples: 4,
            shutter_angle_deg: 180.0,
            ..Default::default()
        };
        let rep_gif = export_sequence_video_with_renderer(
            &device,
            &queue,
            &mut renderer,
            &mut world,
            &seq,
            &cfg_gif,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(rep_gif.frames, 6);
        let gif_bytes = std::fs::read(&gif_path).unwrap();
        assert!(gif_bytes.starts_with(b"GIF89a"), "expected valid GIF89a header");

        // 3. MP4 export via ffmpeg if available
        if crate::ffmpeg_available() {
            let mp4_path = root.join("clip.mp4");
            let cfg_mp4 = VideoExportConfig {
                width: 160,
                height: 90,
                fps: 15.0,
                format: VideoFormat::Mp4,
                output_path: mp4_path.clone(),
                ..Default::default()
            };
            let rep_mp4 = export_sequence_video_with_renderer(
                &device,
                &queue,
                &mut renderer,
                &mut world,
                &seq,
                &cfg_mp4,
                |_, _| {},
            )
            .unwrap();
            assert!(rep_mp4.has_audio);
            let meta = std::fs::metadata(&mp4_path).unwrap();
            assert!(meta.len() > 512, "mp4 too small: {}", meta.len());
        }

        let _ = std::fs::remove_dir_all(&root);
    }
}
