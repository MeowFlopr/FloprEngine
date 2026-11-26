use crate::MusicError;
use crate::instrument::InstrumentSpec;
use crate::presets::expand_music_preset;
use crate::theory::{ScaleKind, parse_note_midi};
use flopr_sfx::buffer::{DEFAULT_SAMPLE_RATE, Rng};
use flopr_sfx::spec::EffectSpec;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicPresetKind {
    ChiptuneAction,
    ChiptuneAdventure,
    DungeonAmbient,
    BossSynth,
    CozyTown,
    SciFiExploration,
    LoFiMenu,
    DarkHorror,
}

impl MusicPresetKind {
    pub const ALL: &'static [MusicPresetKind] = &[
        Self::ChiptuneAction,
        Self::ChiptuneAdventure,
        Self::DungeonAmbient,
        Self::BossSynth,
        Self::CozyTown,
        Self::SciFiExploration,
        Self::LoFiMenu,
        Self::DarkHorror,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ChiptuneAction => "chiptune_action",
            Self::ChiptuneAdventure => "chiptune_adventure",
            Self::DungeonAmbient => "dungeon_ambient",
            Self::BossSynth => "boss_synth",
            Self::CozyTown => "cozy_town",
            Self::SciFiExploration => "sci_fi_exploration",
            Self::LoFiMenu => "lo_fi_menu",
            Self::DarkHorror => "dark_horror",
        }
    }

    pub fn from_name(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase();
        Self::ALL.iter().copied().find(|p| p.name() == key)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicPresetSpec {
    pub kind: MusicPresetKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<ScaleKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<u32>,
    #[serde(default = "default_energy")]
    pub energy: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NoteInput {
    Midi(u8),
    Name(String),
}

impl NoteInput {
    pub fn to_midi(&self) -> Result<u8, MusicError> {
        match self {
            Self::Midi(m) => {
                if *m <= 127 {
                    Ok(*m)
                } else {
                    Err(MusicError::InvalidNote(m.to_string()))
                }
            }
            Self::Name(s) => parse_note_midi(s),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteEvent {
    pub step: f32,
    pub note: NoteInput,
    #[serde(default = "default_note_dur")]
    pub duration_steps: f32,
    #[serde(default = "default_velocity")]
    pub velocity: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub instrument: InstrumentSpec,
    #[serde(default = "default_one")]
    pub gain: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub reverb_send: f32,
    #[serde(default)]
    pub delay_send: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highpass_hz: Option<f32>,
    #[serde(default)]
    pub sidechain_amount: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NoteEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drum_grid: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<EffectSpec>,
}

impl Default for TrackSpec {
    fn default() -> Self {
        Self {
            name: None,
            enabled: true,
            instrument: InstrumentSpec::default(),
            gain: 1.0,
            pan: 0.0,
            reverb_send: 0.0,
            delay_send: 0.0,
            highpass_hz: None,
            sidechain_amount: 0.0,
            notes: Vec::new(),
            drum_grid: None,
            fx: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionSpec {
    pub name: String,
    #[serde(default = "default_bars")]
    pub bars: u32,
    #[serde(default)]
    pub tracks: Vec<TrackSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReverbSendSpec {
    #[serde(default = "default_room")]
    pub room_size: f32,
    #[serde(default = "default_damp")]
    pub damp: f32,
    #[serde(default = "default_predelay")]
    pub pre_delay_ms: f32,
    #[serde(default = "default_return")]
    pub return_gain: f32,
}

impl Default for ReverbSendSpec {
    fn default() -> Self {
        Self {
            room_size: default_room(),
            damp: default_damp(),
            pre_delay_ms: default_predelay(),
            return_gain: default_return(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelaySendSpec {
    #[serde(default = "default_sync_steps")]
    pub sync_steps: f32,
    #[serde(default = "default_feedback")]
    pub feedback: f32,
    #[serde(default = "default_damp")]
    pub damp: f32,
    #[serde(default = "default_true")]
    pub ping_pong: bool,
    #[serde(default = "default_delay_return")]
    pub return_gain: f32,
}

impl Default for DelaySendSpec {
    fn default() -> Self {
        Self {
            sync_steps: default_sync_steps(),
            feedback: default_feedback(),
            damp: default_damp(),
            ping_pong: true,
            return_gain: default_delay_return(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicSpec {
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_bpm")]
    pub bpm: f32,
    #[serde(default = "default_steps_per_beat")]
    pub steps_per_beat: u32,
    #[serde(default = "default_beats_per_bar")]
    pub beats_per_bar: u32,
    #[serde(default)]
    pub swing: f32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_true")]
    pub seamless_loop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<MusicPresetSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangement: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb: Option<ReverbSendSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<DelaySendSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub master_fx: Vec<EffectSpec>,
    #[serde(default = "default_normalize_target")]
    pub normalize_target: f32,
}

impl Default for MusicSpec {
    fn default() -> Self {
        Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            bpm: default_bpm(),
            steps_per_beat: default_steps_per_beat(),
            beats_per_bar: default_beats_per_bar(),
            swing: 0.0,
            seed: default_seed(),
            seamless_loop: true,
            preset: None,
            tracks: Vec::new(),
            sections: Vec::new(),
            arrangement: Vec::new(),
            reverb: None,
            delay: None,
            master_fx: Vec::new(),
            normalize_target: default_normalize_target(),
        }
    }
}

impl MusicSpec {
    pub fn from_preset(kind: MusicPresetKind, seed: u64) -> Self {
        Self {
            seed,
            preset: Some(MusicPresetSpec {
                kind,
                bpm: None,
                root: None,
                scale: None,
                bars: None,
                energy: 0.75,
            }),
            ..Default::default()
        }
    }

    pub fn expand(&self) -> Result<Self, MusicError> {
        let mut out = self.clone();
        if let Some(preset) = &self.preset {
            let mut rng = Rng::new(self.seed ^ 0x464C_4F50_524D_5553);
            let generated = expand_music_preset(preset, self.sample_rate, &mut rng)?;
            if out.tracks.is_empty() && out.sections.is_empty() {
                out.bpm = preset.bpm.unwrap_or(generated.bpm);
                out.steps_per_beat = generated.steps_per_beat;
                out.beats_per_bar = generated.beats_per_bar;
                out.swing = if self.swing > 0.0 {
                    self.swing
                } else {
                    generated.swing
                };
                out.sections = generated.sections;
                out.arrangement = generated.arrangement;
                if out.reverb.is_none() {
                    out.reverb = generated.reverb;
                }
                if out.delay.is_none() {
                    out.delay = generated.delay;
                }
                if out.master_fx.is_empty() {
                    out.master_fx = generated.master_fx;
                }
            }
            out.preset = None;
        }
        if out.tracks.is_empty() && out.sections.is_empty() {
            return Err(MusicError::EmptySpec);
        }
        Ok(out)
    }

    pub fn to_ron_pretty(&self) -> Result<String, MusicError> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| MusicError::Serialization(e.to_string()))
    }

    pub fn from_ron(input: &str) -> Result<Self, MusicError> {
        ron::from_str(input).map_err(|e| MusicError::Serialization(e.to_string()))
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_energy() -> f32 {
    0.75
}

fn default_note_dur() -> f32 {
    1.0
}

fn default_velocity() -> f32 {
    0.8
}

fn default_bars() -> u32 {
    4
}

fn default_room() -> f32 {
    0.58
}

fn default_damp() -> f32 {
    0.42
}

fn default_predelay() -> f32 {
    12.0
}

fn default_return() -> f32 {
    0.35
}

fn default_sync_steps() -> f32 {
    3.0
}

fn default_feedback() -> f32 {
    0.35
}

fn default_delay_return() -> f32 {
    0.28
}

fn default_sample_rate() -> u32 {
    DEFAULT_SAMPLE_RATE
}

fn default_bpm() -> f32 {
    120.0
}

fn default_steps_per_beat() -> u32 {
    4
}

fn default_beats_per_bar() -> u32 {
    4
}

fn default_seed() -> u64 {
    1337
}

fn default_normalize_target() -> f32 {
    0.86
}
