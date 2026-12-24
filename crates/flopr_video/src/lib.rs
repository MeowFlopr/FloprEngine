//! Headless deterministic video & synchronized audio exporter for `flopr_timeline` sequences.

pub mod audio_mix;
pub mod encode;
pub mod render_loop;

pub use audio_mix::{
    collect_audio_clips, compute_audio_envelopes, decode_wav_bytes, mix_sequence_audio,
    resample_linear,
};
pub use encode::{ffmpeg_available, hidden_command};
pub use render_loop::{export_sequence_video, export_sequence_video_with_renderer};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VideoError {
    #[error("Timeline error: {0}")]
    Timeline(#[from] flopr_timeline::TimelineError),
    #[error("Render error: {0}")]
    Render(#[from] flopr_render::RenderError),
    #[error("Audio error: {0}")]
    Audio(String),
    #[error("Image encoding error: {0}")]
    Image(#[from] image::ImageError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ffmpeg executable not found: {0}")]
    FfmpegNotFound(String),
    #[error("ffmpeg encoding failed: {0}")]
    FfmpegFailed(String),
    #[error("Invalid export config: {0}")]
    InvalidConfig(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VideoFormat {
    PngSequence,
    Gif,
    #[default]
    Mp4,
    WebM,
}

impl VideoFormat {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "png_sequence" | "png" | "frames" => Some(Self::PngSequence),
            "gif" => Some(Self::Gif),
            "mp4" | "h264" => Some(Self::Mp4),
            "webm" | "vp9" => Some(Self::WebM),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PngSequence => "png_sequence",
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
            Self::WebM => "webm",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::PngSequence => "",
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
            Self::WebM => "webm",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoExportConfig {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub start_sec: f32,
    pub end_sec: Option<f32>,
    pub format: VideoFormat,
    pub output_path: PathBuf,
    pub crf: u8,
    pub motion_blur_samples: u32,
    pub shutter_angle_deg: f32,
    pub sample_rate: u32,
    pub transparent_bg: bool,
}

impl Default for VideoExportConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30.0,
            start_sec: 0.0,
            end_sec: None,
            format: VideoFormat::Mp4,
            output_path: PathBuf::from("output.mp4"),
            crf: 18,
            motion_blur_samples: 1,
            shutter_angle_deg: 180.0,
            sample_rate: 44100,
            transparent_bg: false,
        }
    }
}

impl VideoExportConfig {
    pub fn validate(&self, seq_duration: f32) -> Result<(f32, f32), VideoError> {
        if self.width < 2 || self.height < 2 {
            return Err(VideoError::InvalidConfig(format!(
                "resolution {}x{} must be at least 2x2",
                self.width, self.height
            )));
        }
        if !self.fps.is_finite() || self.fps <= 0.0 || self.fps > 240.0 {
            return Err(VideoError::InvalidConfig(format!(
                "fps {} must be in (0, 240]",
                self.fps
            )));
        }
        let start = self.start_sec.max(0.0);
        let end = self.end_sec.unwrap_or(seq_duration).min(seq_duration.max(start));
        if end <= start {
            return Err(VideoError::InvalidConfig(format!(
                "export range [{start}..{end}] must have end > start"
            )));
        }
        if self.sample_rate < 8000 || self.sample_rate > 192_000 {
            return Err(VideoError::InvalidConfig(format!(
                "sample_rate {} out of range",
                self.sample_rate
            )));
        }
        Ok((start, end))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoExportReport {
    pub output_path: PathBuf,
    pub audio_path: Option<PathBuf>,
    pub format: VideoFormat,
    pub frames: u32,
    pub fps: f32,
    pub duration_sec: f32,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    pub elapsed_ms: u64,
}
