//! Procedural tracker/sequencer music generator with harmonic scales, instrument synthesis, delay/reverb sends, and `.music.ron` presets.

pub mod instrument;
pub mod presets;
pub mod render;
pub mod spec;
pub mod theory;

pub use instrument::{InstrumentPreset, InstrumentSpec};
pub use render::{MAX_MUSIC_DURATION_SEC, RenderedMusic, render_spec};
pub use spec::{
    DelaySendSpec, MusicPresetKind, MusicPresetSpec, MusicSpec, NoteEvent, NoteInput,
    ReverbSendSpec, SectionSpec, TrackSpec,
};
pub use theory::{ScaleKind, chord_midis, midi_to_hz, parse_note_midi, scale_midi};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MusicError {
    #[error("Invalid sample rate {0} Hz")]
    InvalidSampleRate(u32),
    #[error("Invalid BPM {0}")]
    InvalidBpm(f32),
    #[error("Invalid duration {0}s")]
    InvalidDuration(f32),
    #[error("Invalid note '{0}'")]
    InvalidNote(String),
    #[error("Unknown section '{0}'")]
    UnknownSection(String),
    #[error("MusicSpec has no preset, sections, or tracks")]
    EmptySpec,
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn builtin_presets() -> &'static [&'static str] {
    &[
        "chiptune_action",
        "chiptune_adventure",
        "dungeon_ambient",
        "boss_synth",
        "cozy_town",
        "sci_fi_exploration",
        "lo_fi_menu",
        "dark_horror",
    ]
}

pub fn builtin_instruments() -> Vec<&'static str> {
    InstrumentPreset::ALL.iter().map(|p| p.name()).collect()
}

pub fn render_preset(kind: MusicPresetKind, seed: u64) -> Result<RenderedMusic, MusicError> {
    let spec = MusicSpec::from_preset(kind, seed);
    render_spec(&spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn note_parsing_and_scales_work() {
        assert_eq!(parse_note_midi("C4").unwrap(), 60);
        assert_eq!(parse_note_midi("A4").unwrap(), 69);
        assert!((midi_to_hz(69) - 440.0).abs() < 0.01);
        assert_eq!(parse_note_midi("F#3").unwrap(), 54);
        assert_eq!(parse_note_midi("Bb2").unwrap(), 46);
        assert_eq!(scale_midi(60, ScaleKind::Major, 2), 64);
        assert_eq!(scale_midi(60, ScaleKind::NaturalMinor, 2), 63);
    }

    #[test]
    fn all_presets_render_cleanly_and_loop_seamlessly() {
        for &kind in MusicPresetKind::ALL {
            let mut spec = MusicSpec::from_preset(kind, 2026);
            if let Some(p) = &mut spec.preset {
                p.bars = Some(2);
            }
            let rendered = render_spec(&spec).unwrap();
            let b = &rendered.buffer;
            assert!(!b.is_empty(), "{:?}: empty", kind);
            assert!(
                b.left.iter().all(|s| s.is_finite()) && b.right.iter().all(|s| s.is_finite()),
                "{:?}: non-finite",
                kind
            );
            assert!(rendered.peak > 0.25 && rendered.peak <= 1.0, "{:?}: peak {}", kind, rendered.peak);
            assert!(rendered.rms > 0.02, "{:?}: rms {}", kind, rendered.rms);
            assert!(b.dc_offset().abs() < 0.03, "{:?}: dc {}", kind, b.dc_offset());

            let diff_l = (b.left[0] - b.left[b.len() - 1]).abs();
            let diff_r = (b.right[0] - b.right[b.len() - 1]).abs();
            assert!(
                diff_l < 0.08 && diff_r < 0.08,
                "{:?}: loop discontinuity ({diff_l}, {diff_r})",
                kind
            );
        }
    }

    #[test]
    fn custom_tracker_patterns_drum_grid_and_ron_roundtrip() {
        let mut grid = HashMap::new();
        grid.insert(String::from("kick_808"), String::from("X...x...X...x..."));
        grid.insert(String::from("snare_modern"), String::from("....X.......X..."));
        grid.insert(String::from("hi_hat_closed"), String::from("x.x.x.x.x.x.x.x."));

        let spec = MusicSpec {
            sample_rate: 22_050,
            bpm: 120.0,
            steps_per_beat: 4,
            beats_per_bar: 4,
            swing: 0.1,
            seed: 42,
            seamless_loop: true,
            preset: None,
            tracks: vec![
                TrackSpec {
                    name: Some(String::from("melody")),
                    instrument: InstrumentSpec::Preset(InstrumentPreset::FmElectricPiano),
                    gain: 0.7,
                    reverb_send: 0.3,
                    delay_send: 0.25,
                    notes: vec![
                        NoteEvent {
                            step: 0.0,
                            note: NoteInput::Name(String::from("C4")),
                            duration_steps: 4.0,
                            velocity: 0.9,
                        },
                        NoteEvent {
                            step: 4.0,
                            note: NoteInput::Name(String::from("E4")),
                            duration_steps: 4.0,
                            velocity: 0.85,
                        },
                        NoteEvent {
                            step: 8.0,
                            note: NoteInput::Name(String::from("G4")),
                            duration_steps: 4.0,
                            velocity: 0.9,
                        },
                        NoteEvent {
                            step: 12.0,
                            note: NoteInput::Midi(72),
                            duration_steps: 4.0,
                            velocity: 0.95,
                        },
                    ],
                    ..Default::default()
                },
                TrackSpec {
                    name: Some(String::from("drums")),
                    gain: 0.8,
                    drum_grid: Some(grid),
                    ..Default::default()
                },
            ],
            sections: Vec::new(),
            arrangement: Vec::new(),
            reverb: Some(ReverbSendSpec::default()),
            delay: Some(DelaySendSpec::default()),
            master_fx: Vec::new(),
            normalize_target: 0.85,
        };

        let ron = spec.to_ron_pretty().unwrap();
        let parsed = MusicSpec::from_ron(&ron).unwrap();
        assert_eq!(spec, parsed);

        let r1 = render_spec(&parsed).unwrap();
        let r2 = render_spec(&parsed).unwrap();
        assert_eq!(r1.buffer, r2.buffer);
        assert_eq!(r1.bars, 1);
        assert!((r1.buffer.duration() - 2.0).abs() < 0.002);
    }
}
