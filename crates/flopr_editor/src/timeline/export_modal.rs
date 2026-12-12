use crate::config::{pick_folder_dialog, save_file_dialog};
use crate::locale::tr;
use crate::timeline::TimelineAction;
use flopr_timeline::Sequence;
use flopr_video::{VideoExportConfig, VideoFormat, ffmpeg_available};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct ExportVideoModalState {
    pub open: bool,
    pub format: VideoFormat,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub use_full_range: bool,
    pub start_sec: f32,
    pub end_sec: f32,
    pub crf: u8,
    pub motion_blur_samples: u32,
    pub shutter_angle_deg: f32,
    pub transparent_bg: bool,
    pub output_path: String,
    pub last_report: Option<String>,
    pub last_error: Option<String>,
}

impl Default for ExportVideoModalState {
    fn default() -> Self {
        Self {
            open: false,
            format: VideoFormat::Mp4,
            width: 1280,
            height: 720,
            fps: 30.0,
            use_full_range: true,
            start_sec: 0.0,
            end_sec: 5.0,
            crf: 18,
            motion_blur_samples: 1,
            shutter_angle_deg: 180.0,
            transparent_bg: false,
            output_path: String::from("exports/clip.mp4"),
            last_report: None,
            last_error: None,
        }
    }
}

impl ExportVideoModalState {
    pub fn open_for_sequence(&mut self, seq: &Sequence, project_root: Option<&Path>, exports_dir: &str) {
        self.open = true;
        self.width = seq.width;
        self.height = seq.height;
        self.fps = seq.fps;
        self.start_sec = 0.0;
        self.end_sec = seq.duration;
        self.last_error = None;
        self.sync_default_output_path(seq, project_root, exports_dir);
    }

    pub fn sync_default_output_path(&mut self, seq: &Sequence, project_root: Option<&Path>, exports_dir: &str) {
        let stem: String = seq
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let stem = if stem.is_empty() { String::from("clip") } else { stem };
        let base_dir = project_root
            .map(|r| r.join("exports"))
            .unwrap_or_else(|| PathBuf::from(exports_dir).join("videos"));
        let path = match self.format {
            VideoFormat::PngSequence => base_dir.join(format!("{stem}_frames")),
            other => base_dir.join(format!("{stem}.{}", other.extension())),
        };
        self.output_path = path.display().to_string();
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        seq: &Sequence,
        project_root: Option<&Path>,
        exports_dir: &str,
    ) -> TimelineAction {
        if !self.open {
            return TimelineAction::None;
        }

        let mut action = TimelineAction::None;
        let mut open = self.open;
        let has_ffmpeg = ffmpeg_available();

        egui::Window::new(tr("Export Video / Image Sequence"))
            .id(egui::Id::unique("flopr_export_video_modal"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .min_width(440.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Format:"));
                    for (fmt, label) in [
                        (VideoFormat::Mp4, "MP4 (H.264)"),
                        (VideoFormat::WebM, "WebM (VP9)"),
                        (VideoFormat::Gif, "GIF"),
                        (VideoFormat::PngSequence, tr("PNG Sequence")),
                    ] {
                        if ui.selectable_label(self.format == fmt, label).clicked() {
                            self.format = fmt;
                            self.sync_default_output_path(seq, project_root, exports_dir);
                        }
                    }
                });

                if matches!(self.format, VideoFormat::Mp4 | VideoFormat::WebM) && !has_ffmpeg {
                    ui.colored_label(
                        egui::Color32::from_rgb(245, 175, 70),
                        tr("ffmpeg not found on PATH — use PNG Sequence or GIF, or install ffmpeg."),
                    );
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Resolution:"));
                    for (w, h, lbl) in [
                        (1920, 1080, "1080p"),
                        (1280, 720, "720p"),
                        (1080, 1920, "9:16"),
                        (1080, 1080, "1:1"),
                    ] {
                        if ui
                            .selectable_label(self.width == w && self.height == h, lbl)
                            .clicked()
                        {
                            self.width = w;
                            self.height = h;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.width).range(64..=3840).prefix("W: "));
                    ui.add(egui::DragValue::new(&mut self.height).range(64..=3840).prefix("H: "));
                    ui.add(
                        egui::DragValue::new(&mut self.fps)
                            .range(1.0..=120.0)
                            .speed(1.0)
                            .prefix("FPS: "),
                    );
                });

                ui.checkbox(&mut self.use_full_range, tr("Full Sequence Duration"));
                if !self.use_full_range {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.start_sec)
                                .range(0.0..=seq.duration)
                                .speed(0.05)
                                .prefix(tr("Start: ")),
                        );
                        ui.add(
                            egui::DragValue::new(&mut self.end_sec)
                                .range(0.05..=seq.duration)
                                .speed(0.05)
                                .prefix(tr("End: ")),
                        );
                    });
                }

                ui.horizontal(|ui| {
                    ui.label(tr("Motion Blur Samples:"));
                    for s in [1u32, 2, 4, 8, 16] {
                        if ui
                            .selectable_label(self.motion_blur_samples == s, format!("{s}x"))
                            .clicked()
                        {
                            self.motion_blur_samples = s;
                        }
                    }
                    if self.motion_blur_samples > 1 {
                        ui.add(
                            egui::DragValue::new(&mut self.shutter_angle_deg)
                                .range(15.0..=360.0)
                                .speed(5.0)
                                .prefix(tr("Shutter: ")),
                        );
                    }
                });

                if matches!(self.format, VideoFormat::Mp4 | VideoFormat::WebM) {
                    let mut crf_u32 = self.crf as u32;
                    if ui
                        .add(egui::Slider::new(&mut crf_u32, 10..=36).text(tr("Quality (CRF)")))
                        .changed()
                    {
                        self.crf = crf_u32 as u8;
                    }
                }
                if matches!(self.format, VideoFormat::PngSequence) {
                    ui.checkbox(&mut self.transparent_bg, tr("Transparent 2D Alpha"));
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Output:"));
                    ui.add(egui::TextEdit::singleline(&mut self.output_path).desired_width(250.0));
                    if ui.button(tr("Browse")).clicked() {
                        let base = PathBuf::from(exports_dir);
                        if self.format == VideoFormat::PngSequence {
                            if let Some(dir) = pick_folder_dialog(Some(exports_dir)) {
                                self.output_path = dir.display().to_string();
                            }
                        } else {
                            let ext = self.format.extension();
                            if let Some(file) = save_file_dialog(
                                &base,
                                &format!("{stem}.{ext}", stem = seq.name),
                                ext,
                                &[ext],
                            ) {
                                self.output_path = file.display().to_string();
                            }
                        }
                    }
                });

                if let Some(err) = &self.last_error {
                    ui.colored_label(egui::Color32::from_rgb(235, 95, 95), err);
                }
                if let Some(rep) = &self.last_report {
                    ui.colored_label(egui::Color32::from_rgb(100, 220, 145), rep);
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let can_run = !matches!(self.format, VideoFormat::Mp4 | VideoFormat::WebM) || has_ffmpeg;
                    if ui
                        .add_enabled(
                            can_run,
                            egui::Button::new(tr("Render Export"))
                                .fill(egui::Color32::from_rgb(56, 130, 210)),
                        )
                        .clicked()
                    {
                        self.last_error = None;
                        self.last_report = None;
                        let start = if self.use_full_range { 0.0 } else { self.start_sec };
                        let end = if self.use_full_range { None } else { Some(self.end_sec) };
                        action = TimelineAction::ExportVideo(VideoExportConfig {
                            width: self.width,
                            height: self.height,
                            fps: self.fps,
                            start_sec: start,
                            end_sec: end,
                            format: self.format,
                            output_path: PathBuf::from(self.output_path.trim()),
                            crf: self.crf,
                            motion_blur_samples: self.motion_blur_samples,
                            shutter_angle_deg: self.shutter_angle_deg,
                            sample_rate: 44_100,
                            transparent_bg: self.transparent_bg,
                        });
                    }
                    if ui.button(tr("Close")).clicked() {
                        self.open = false;
                    }
                });
            });

        if !open {
            self.open = false;
        }
        action
    }
}
