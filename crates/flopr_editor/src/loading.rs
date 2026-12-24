//! Asynchronous Hub cover preview pipeline with disk cache and staged project loading.

use crate::config::{EditorSettings, path_dedup_key};
use crate::hub::HubState;
use crate::locale::tr;
use flopr_core::EngineWorld;
use flopr_render::{PendingRgbaCapture, RenderOptions, SceneRenderer, VideoCaptureTarget};
use image::{ImageEncoder, codecs::png::PngEncoder};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

const PREVIEW_WIDTH: u32 = 640;
const PREVIEW_HEIGHT: u32 = 360;

enum PreviewWorkerCmd {
    Prepare {
        project_path: PathBuf,
        cache_dir: PathBuf,
        force_refresh: bool,
    },
    SavePng {
        project_path: PathBuf,
        cache_dir: PathBuf,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    SaveBlank {
        project_path: PathBuf,
        cache_dir: PathBuf,
    },
}

enum PreviewWorkerEvent {
    ReadyRgba {
        path: PathBuf,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    NeedsRender {
        path: PathBuf,
        world: Box<EngineWorld>,
        cache_dir: PathBuf,
    },
    Blank,
}

struct ActivePreviewCapture {
    path: PathBuf,
    cache_dir: PathBuf,
    pending: PendingRgbaCapture,
}

pub(crate) struct HubPreviewPipeline {
    cmd_tx: Sender<PreviewWorkerCmd>,
    evt_rx: Receiver<PreviewWorkerEvent>,
    ready_to_render: VecDeque<(PathBuf, Box<EngineWorld>, PathBuf)>,
    active_capture: Option<ActivePreviewCapture>,
    rgba_scratch: Vec<u8>,
    worker_inflight: usize,
    cache_dir: PathBuf,
}

impl HubPreviewPipeline {
    pub(crate) fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<PreviewWorkerCmd>();
        let (evt_tx, evt_rx) = mpsc::channel::<PreviewWorkerEvent>();
        std::thread::Builder::new()
            .name(String::from("flopr-hub-preview"))
            .spawn(move || preview_worker_loop(cmd_rx, evt_tx))
            .expect("spawn hub preview worker");
        Self {
            cmd_tx,
            evt_rx,
            ready_to_render: VecDeque::new(),
            active_capture: None,
            rgba_scratch: Vec::new(),
            worker_inflight: 0,
            cache_dir: EditorSettings::preview_cache_dir(),
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.worker_inflight > 0
            || !self.ready_to_render.is_empty()
            || self.active_capture.is_some()
    }

    pub(crate) fn cancel_gpu_work(&mut self) {
        self.ready_to_render.clear();
        self.active_capture = None;
    }

    pub(crate) fn enqueue_pending(&mut self, hub: &mut HubState) {
        let (paths, force_refresh) = hub.drain_pending_previews();
        for project_path in paths {
            if self
                .cmd_tx
                .send(PreviewWorkerCmd::Prepare {
                    project_path,
                    cache_dir: self.cache_dir.clone(),
                    force_refresh,
                })
                .is_ok()
            {
                self.worker_inflight += 1;
            }
        }
    }

    pub(crate) fn tick(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene_renderer: &mut SceneRenderer,
        preview_capture: &mut Option<VideoCaptureTarget>,
        egui_ctx: &egui::Context,
        hub: &mut HubState,
    ) {
        self.enqueue_pending(hub);

        while let Ok(evt) = self.evt_rx.try_recv() {
            self.worker_inflight = self.worker_inflight.saturating_sub(1);
            match evt {
                PreviewWorkerEvent::ReadyRgba {
                    path,
                    width,
                    height,
                    rgba,
                } => {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width as usize, height as usize],
                        &rgba,
                    );
                    hub.finish_preview(egui_ctx, path, image);
                }
                PreviewWorkerEvent::NeedsRender {
                    path,
                    world,
                    cache_dir,
                } => {
                    self.ready_to_render.push_back((path, world, cache_dir));
                }
                PreviewWorkerEvent::Blank => {}
            }
        }

        if let (Some(active), Some(capture)) =
            (self.active_capture.as_ref(), preview_capture.as_ref())
            && let Some(res) = scene_renderer.poll_rgba_capture(
                device,
                capture,
                &active.pending,
                &mut self.rgba_scratch,
            )
        {
            let active = self.active_capture.take().unwrap();
            if res.is_ok() && !is_uniform_rgba(&self.rgba_scratch) {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [capture.width() as usize, capture.height() as usize],
                    &self.rgba_scratch,
                );
                hub.finish_preview(egui_ctx, active.path.clone(), image);
                let rgba = std::mem::take(&mut self.rgba_scratch);
                let _ = self.cmd_tx.send(PreviewWorkerCmd::SavePng {
                    project_path: active.path,
                    cache_dir: active.cache_dir,
                    width: capture.width(),
                    height: capture.height(),
                    rgba,
                });
            } else {
                let _ = self.cmd_tx.send(PreviewWorkerCmd::SaveBlank {
                    project_path: active.path,
                    cache_dir: active.cache_dir,
                });
            }
        }

        if self.active_capture.is_none()
            && let Some((path, mut world, cache_dir)) = self.ready_to_render.pop_front()
        {
            world.viewport_size = [PREVIEW_WIDTH, PREVIEW_HEIGHT];
            let capture = preview_capture.get_or_insert_with(|| {
                scene_renderer.create_video_capture_target(device, PREVIEW_WIDTH, PREVIEW_HEIGHT)
            });
            // INVARIANT: Preview worlds can share relative asset paths (e.g. `assets/hero.glb`),
            // so clear 3D/tilemap caches before capturing another project's start scene.
            scene_renderer.clear_scene_caches();
            let pending = scene_renderer.start_rgba_capture(
                device,
                queue,
                &world,
                capture,
                RenderOptions::default(),
            );
            self.active_capture = Some(ActivePreviewCapture {
                path,
                cache_dir,
                pending,
            });
        }
    }
}

fn preview_worker_loop(cmd_rx: Receiver<PreviewWorkerCmd>, evt_tx: Sender<PreviewWorkerEvent>) {
    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            PreviewWorkerCmd::Prepare {
                project_path,
                cache_dir,
                force_refresh,
            } => {
                let evt = prepare_project_preview(&project_path, &cache_dir, force_refresh);
                if evt_tx.send(evt).is_err() {
                    break;
                }
            }
            PreviewWorkerCmd::SavePng {
                project_path,
                cache_dir,
                width,
                height,
                rgba,
            } => {
                save_preview_png(&project_path, &cache_dir, width, height, &rgba);
            }
            PreviewWorkerCmd::SaveBlank {
                project_path,
                cache_dir,
            } => {
                save_preview_blank(&project_path, &cache_dir);
            }
        }
    }
}

fn prepare_project_preview(
    project_path: &Path,
    cache_dir: &Path,
    force_refresh: bool,
) -> PreviewWorkerEvent {
    let (png_path, blank_path) = preview_cache_paths(cache_dir, project_path);
    if !force_refresh && let Some(src_mtime) = preview_source_mtime(project_path) {
        if file_is_fresh(&png_path, src_mtime)
            && let Ok(bytes) = fs::read(&png_path)
            && let Ok(img) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        {
            let rgba = img.into_rgba8();
            let (width, height) = rgba.dimensions();
            if width > 0 && height > 0 {
                return PreviewWorkerEvent::ReadyRgba {
                    path: project_path.to_path_buf(),
                    width,
                    height,
                    rgba: rgba.into_raw(),
                };
            }
        }
        if file_is_fresh(&blank_path, src_mtime) {
            return PreviewWorkerEvent::Blank;
        }
    }

    let mut world = EngineWorld::new();
    if world.open_project(project_path).is_ok() {
        PreviewWorkerEvent::NeedsRender {
            path: project_path.to_path_buf(),
            world: Box::new(world),
            cache_dir: cache_dir.to_path_buf(),
        }
    } else {
        PreviewWorkerEvent::Blank
    }
}

fn save_preview_png(
    project_path: &Path,
    cache_dir: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) {
    if fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    let (png_path, blank_path) = preview_cache_paths(cache_dir, project_path);
    let _ = fs::remove_file(&blank_path);
    let mut png_bytes = Vec::new();
    if PngEncoder::new(&mut png_bytes)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .is_err()
    {
        return;
    }
    let tmp = png_path.with_extension("png.tmp");
    if fs::write(&tmp, &png_bytes).is_ok() {
        let _ = fs::rename(&tmp, &png_path);
    }
}

fn save_preview_blank(project_path: &Path, cache_dir: &Path) {
    if fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    let (png_path, blank_path) = preview_cache_paths(cache_dir, project_path);
    let _ = fs::remove_file(&png_path);
    let _ = fs::write(&blank_path, []);
}

fn preview_cache_paths(cache_dir: &Path, project_path: &Path) -> (PathBuf, PathBuf) {
    let key = path_dedup_key(project_path);
    let hash = fnv1a_64(key.as_bytes());
    let stem = format!("{hash:016x}");
    (
        cache_dir.join(format!("{stem}.png")),
        cache_dir.join(format!("{stem}.blank")),
    )
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn preview_source_mtime(project_path: &Path) -> Option<SystemTime> {
    let manifest_path = project_path.join("project.ron");
    let mut latest = fs::metadata(&manifest_path).ok()?.modified().ok()?;
    if let Ok(cfg) = EngineWorld::peek_project_config_dir(project_path) {
        let scene_path = project_path.join(&cfg.start_scene);
        if let Ok(scene_mtime) = fs::metadata(scene_path).and_then(|m| m.modified())
            && scene_mtime > latest
        {
            latest = scene_mtime;
        }
    }
    Some(latest)
}

fn file_is_fresh(cache_file: &Path, source_mtime: SystemTime) -> bool {
    fs::metadata(cache_file)
        .and_then(|m| m.modified())
        .is_ok_and(|cached| cached >= source_mtime)
}

fn is_uniform_rgba(rgba: &[u8]) -> bool {
    let Some(first) = rgba.get(0..4) else {
        return true;
    };
    rgba.chunks_exact(4).all(|px| px == first)
}

pub(crate) struct LoadedProjectPayload {
    pub(crate) world: Box<EngineWorld>,
    pub(crate) first_sequence: Option<PathBuf>,
}

pub(crate) enum ProjectOpenStage {
    LoadingWorld(Receiver<Result<LoadedProjectPayload, String>>),
    CompileScripts { first_sequence: Option<PathBuf> },
    Warmup2D { first_sequence: Option<PathBuf> },
    Warmup3D { first_sequence: Option<PathBuf> },
    Finalize { first_sequence: Option<PathBuf> },
}

pub(crate) struct ProjectOpenTask {
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    pub(crate) stage: ProjectOpenStage,
    pub(crate) progress: f32,
}

impl ProjectOpenTask {
    pub(crate) fn start(path: PathBuf, label: String) -> Self {
        let (tx, rx) = mpsc::channel();
        let path_clone = path.clone();
        std::thread::Builder::new()
            .name(String::from("flopr-project-open"))
            .spawn(move || {
                let res = load_project_payload(&path_clone);
                let _ = tx.send(res);
            })
            .expect("spawn project loader thread");
        Self {
            path,
            label,
            stage: ProjectOpenStage::LoadingWorld(rx),
            progress: 0.14,
        }
    }

    pub(crate) fn stage_label(&self) -> &'static str {
        match &self.stage {
            ProjectOpenStage::LoadingWorld(_) => tr("Loading project & scene..."),
            ProjectOpenStage::CompileScripts { .. } => tr("Compiling scripts..."),
            ProjectOpenStage::Warmup2D { .. } => tr("Preparing 2D & UI textures..."),
            ProjectOpenStage::Warmup3D { .. } => tr("Preparing 3D meshes & materials..."),
            ProjectOpenStage::Finalize { .. } => tr("Finalizing editor..."),
        }
    }
}

fn load_project_payload(path: &Path) -> Result<LoadedProjectPayload, String> {
    let mut world = Box::new(EngineWorld::new());
    world.open_project(path).map_err(|e| e.to_string())?;
    let first_sequence = find_first_sequence_path(path);
    Ok(LoadedProjectPayload {
        world,
        first_sequence,
    })
}

pub(crate) fn find_first_sequence_path(project_root: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(project_root.join("sequences")).ok()?;
    let mut seq_files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("ron"))
        .collect();
    seq_files.sort();
    seq_files.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn uniform_rgba_detects_blank_and_textured_frames() {
        assert!(is_uniform_rgba(&[]));
        assert!(is_uniform_rgba(&[10, 20, 30, 255, 10, 20, 30, 255]));
        assert!(!is_uniform_rgba(&[10, 20, 30, 255, 11, 20, 30, 255]));
    }

    #[test]
    fn disk_preview_cache_hits_when_fresh_and_invalidates_on_scene_update() {
        let base = std::env::temp_dir().join(format!(
            "flopr_preview_cache_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let proj = base.join("demo_proj");
        let scenes = proj.join("scenes");
        let cache = base.join("cache");
        fs::create_dir_all(&scenes).unwrap();

        let cfg = flopr_core::ProjectConfig::default();
        fs::write(
            proj.join("project.ron"),
            ron::ser::to_string_pretty(&cfg, Default::default()).unwrap(),
        )
        .unwrap();
        let scene_path = proj.join(&cfg.start_scene);
        fs::create_dir_all(scene_path.parent().unwrap()).unwrap();
        let scene = flopr_core::SceneData::default();
        fs::write(
            &scene_path,
            ron::ser::to_string_pretty(&scene, Default::default()).unwrap(),
        )
        .unwrap();

        std::thread::sleep(Duration::from_millis(25));
        save_preview_png(&proj, &cache, 2, 2, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);

        match prepare_project_preview(&proj, &cache, false) {
            PreviewWorkerEvent::ReadyRgba { width, height, .. } => {
                assert_eq!((width, height), (2, 2));
            }
            _ => panic!("expected warm cache hit"),
        }

        match prepare_project_preview(&proj, &cache, true) {
            PreviewWorkerEvent::NeedsRender { .. } => {}
            _ => panic!("expected force_refresh to bypass disk cache"),
        }

        std::thread::sleep(Duration::from_millis(25));
        fs::write(
            &scene_path,
            ron::ser::to_string_pretty(&scene, Default::default()).unwrap(),
        )
        .unwrap();
        match prepare_project_preview(&proj, &cache, false) {
            PreviewWorkerEvent::NeedsRender { .. } => {}
            _ => panic!("expected stale cache after scene modification"),
        }

        let _ = fs::remove_dir_all(&base);
    }
}
