//! Stateless deterministic timeline/sequencer crate for motion design, 2D animations, and 3D clips.
//!
//! Evaluates `SceneState = f(SceneBaseSnapshot, Sequence, t)` so scrubbing and offline rendering are exact.

pub mod curve;
pub mod eval;
pub mod rhai_dsl;
pub mod tracks;

pub use curve::{
    AudioBand, AudioEnvelope, Interpolation, Keyframe, TrackModifier, TrackValue, eval_spring,
    sample_scalar_keyframes, sample_track_value, sample_vec3_keyframes, solve_cubic_bezier,
};
pub use eval::{EvalContext, SceneBaseSnapshot, evaluate_sequence};
pub use rhai_dsl::compile_rhai_sequence;
pub use tracks::{
    AudioClipSpan, CameraCutClip, EntityProperty, PropertyTarget, SceneProperty, SkeletalClipSpan,
    Track, TrackKind,
};

use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TimelineError {
    #[error("RON serialize error: {0}")]
    RonSer(#[from] ron::Error),
    #[error("RON deserialize error: {0}")]
    RonDe(#[from] ron::error::SpannedError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Rhai sequence error: {0}")]
    Rhai(String),
    #[error("Invalid sequence: {0}")]
    InvalidSequence(String),
    #[error("Sub-sequence recursion depth exceeded at '{0}'")]
    SubSequenceRecursion(String),
}

fn default_fps() -> f32 {
    30.0
}

fn default_duration() -> f32 {
    5.0
}

fn default_width() -> u32 {
    1280
}

fn default_height() -> u32 {
    720
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineMarker {
    pub time: f32,
    pub label: String,
    #[serde(default = "default_marker_color")]
    pub color: [f32; 4],
}

fn default_marker_color() -> [f32; 4] {
    [1.0, 0.78, 0.25, 1.0]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sequence {
    pub name: String,
    #[serde(default = "default_fps")]
    pub fps: f32,
    #[serde(default = "default_duration")]
    pub duration: f32,
    #[serde(default)]
    pub looping: bool,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<TimelineMarker>,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            name: String::from("Sequence"),
            fps: default_fps(),
            duration: default_duration(),
            looping: false,
            width: default_width(),
            height: default_height(),
            tracks: Vec::new(),
            markers: Vec::new(),
        }
    }
}

impl Sequence {
    pub fn from_ron(src: &str) -> Result<Self, TimelineError> {
        let seq: Self = ron::from_str(src)?;
        seq.validate()?;
        Ok(seq)
    }

    pub fn from_json(src: &str) -> Result<Self, TimelineError> {
        let seq: Self = serde_json::from_str(src)?;
        seq.validate()?;
        Ok(seq)
    }

    pub fn to_ron_pretty(&self) -> Result<String, TimelineError> {
        let cfg = ron::ser::PrettyConfig::default().depth_limit(6);
        Ok(ron::ser::to_string_pretty(self, cfg)?)
    }

    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, TimelineError> {
        let src = std::fs::read_to_string(path)?;
        Self::from_ron(&src)
    }

    pub fn save_file(&self, path: impl AsRef<Path>) -> Result<(), TimelineError> {
        self.validate()?;
        let p = path.as_ref();
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, self.to_ron_pretty()?)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), TimelineError> {
        if !self.fps.is_finite() || self.fps <= 0.0 || self.fps > 240.0 {
            return Err(TimelineError::InvalidSequence(format!(
                "fps {} must be in (0, 240]",
                self.fps
            )));
        }
        if !self.duration.is_finite() || self.duration <= 0.0 {
            return Err(TimelineError::InvalidSequence(format!(
                "duration {} must be > 0",
                self.duration
            )));
        }
        if self.width < 2 || self.height < 2 {
            return Err(TimelineError::InvalidSequence(format!(
                "resolution {}x{} must be at least 2x2",
                self.width, self.height
            )));
        }
        Ok(())
    }

    pub fn total_frames(&self) -> u32 {
        (self.duration * self.fps).ceil().max(1.0) as u32
    }

    pub fn has_audio_reactive_modifiers(&self) -> bool {
        self.tracks.iter().any(|t| {
            t.enabled
                && !t.muted
                && matches!(
                    &t.kind,
                    TrackKind::Property { modifiers, .. }
                        if modifiers.iter().any(|m| matches!(m, TrackModifier::AudioReactive { .. }))
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_ron_round_trip_and_minimal_legacy_defaults() {
        let seq = Sequence::default();
        let ron_str = seq.to_ron_pretty().unwrap();
        let decoded = Sequence::from_ron(&ron_str).unwrap();
        assert_eq!(seq, decoded);

        let minimal = r#"(name: "Minimal")"#;
        let min_seq = Sequence::from_ron(minimal).unwrap();
        assert_eq!(min_seq.name, "Minimal");
        assert!((min_seq.fps - 30.0).abs() < 1e-5);
        assert_eq!(min_seq.width, 1280);
        assert_eq!(min_seq.height, 720);
    }
}
