use crate::SfxError;
use crate::buffer::{DEFAULT_SAMPLE_RATE, Rng};
use crate::dsp::{DistortionMode, FilterMode};
use crate::envelope::CurveSpec;
use crate::osc::{ModalMaterial, NoiseColor, WaveKind};
use crate::presets::expand_preset;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SfxStyle {
    #[default]
    Modern,
    Retro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceKind {
    Grass,
    #[default]
    Stone,
    Metal,
    Wood,
    Dirt,
    Snow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetKind {
    Laser,
    Explosion,
    Jump,
    Coin,
    Hit,
    Powerup,
    UiClick,
    UiConfirm,
    UiCancel,
    Footstep,
    Sword,
    Gunshot,
    Magic,
    Glitch,
    Pickup,
    Whoosh,
}

impl PresetKind {
    pub const ALL: &'static [PresetKind] = &[
        Self::Laser,
        Self::Explosion,
        Self::Jump,
        Self::Coin,
        Self::Hit,
        Self::Powerup,
        Self::UiClick,
        Self::UiConfirm,
        Self::UiCancel,
        Self::Footstep,
        Self::Sword,
        Self::Gunshot,
        Self::Magic,
        Self::Glitch,
        Self::Pickup,
        Self::Whoosh,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Laser => "laser",
            Self::Explosion => "explosion",
            Self::Jump => "jump",
            Self::Coin => "coin",
            Self::Hit => "hit",
            Self::Powerup => "powerup",
            Self::UiClick => "ui_click",
            Self::UiConfirm => "ui_confirm",
            Self::UiCancel => "ui_cancel",
            Self::Footstep => "footstep",
            Self::Sword => "sword",
            Self::Gunshot => "gunshot",
            Self::Magic => "magic",
            Self::Glitch => "glitch",
            Self::Pickup => "pickup",
            Self::Whoosh => "whoosh",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresetSpec {
    pub kind: PresetKind,
    #[serde(default)]
    pub style: SfxStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_hz: Option<f32>,
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default)]
    pub metallic: bool,
    #[serde(default)]
    pub surface: SurfaceKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceSpec {
    Osc {
        #[serde(default)]
        wave: WaveKind,
        freq: CurveSpec,
        #[serde(default = "default_half_curve")]
        duty: CurveSpec,
        #[serde(default = "default_u32_one")]
        voices: u32,
        #[serde(default)]
        detune_cents: f32,
        #[serde(default)]
        stereo_spread: f32,
        #[serde(default)]
        sub_gain: f32,
    },
    Noise {
        #[serde(default)]
        color: NoiseColor,
        #[serde(default = "default_lfsr_rate")]
        lfsr_rate_hz: f32,
        #[serde(default)]
        lfsr_short: bool,
        #[serde(default = "default_true")]
        stereo: bool,
    },
    Fm {
        carrier_freq: CurveSpec,
        #[serde(default = "default_one")]
        mod_ratio: f32,
        mod_index: CurveSpec,
        #[serde(default)]
        feedback: f32,
        #[serde(default)]
        stereo_detune_cents: f32,
    },
    Modal {
        #[serde(default)]
        material: ModalMaterial,
        base_freq: f32,
        #[serde(default = "default_modal_decay")]
        decay: f32,
        #[serde(default = "default_modal_damping")]
        damping: f32,
        #[serde(default = "default_one")]
        brightness: f32,
        #[serde(default = "default_exciter_ms")]
        exciter_ms: f32,
    },
    Pluck {
        freq: f32,
        #[serde(default = "default_pluck_decay")]
        decay: f32,
        #[serde(default = "default_pluck_damping")]
        damping: f32,
        #[serde(default = "default_pick_pos")]
        pick_position: f32,
        #[serde(default = "default_pluck_brightness")]
        brightness: f32,
    },
    Arpeggio {
        #[serde(default)]
        wave: WaveKind,
        notes_hz: Vec<f32>,
        #[serde(default = "default_arp_step")]
        step_sec: f32,
        #[serde(default = "default_half")]
        duty: f32,
        #[serde(default)]
        note_decay: f32,
        #[serde(default)]
        stereo_spread: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilterSpec {
    #[serde(default)]
    pub mode: FilterMode,
    pub cutoff: CurveSpec,
    #[serde(default = "default_q")]
    pub q: f32,
    #[serde(default)]
    pub gain_db: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectSpec {
    Filter(FilterSpec),
    Distortion {
        #[serde(default)]
        mode: DistortionMode,
        #[serde(default = "default_drive")]
        drive: f32,
        #[serde(default = "default_one")]
        mix: f32,
    },
    Bitcrush {
        #[serde(default = "default_bits")]
        bits: u8,
        #[serde(default = "default_u32_one")]
        downsample: u32,
        #[serde(default = "default_one")]
        mix: f32,
    },
    Delay {
        #[serde(default = "default_delay_sec")]
        delay_sec: f32,
        #[serde(default = "default_feedback")]
        feedback: f32,
        #[serde(default = "default_damp")]
        damp: f32,
        #[serde(default = "default_mix")]
        mix: f32,
        #[serde(default)]
        ping_pong: bool,
    },
    Reverb {
        #[serde(default = "default_room_size")]
        room_size: f32,
        #[serde(default = "default_damp")]
        damp: f32,
        #[serde(default = "default_predelay")]
        pre_delay_ms: f32,
        #[serde(default = "default_reverb_mix")]
        mix: f32,
    },
    Chorus {
        #[serde(default = "default_chorus_rate")]
        rate_hz: f32,
        #[serde(default = "default_chorus_depth")]
        depth_ms: f32,
        #[serde(default = "default_mix")]
        mix: f32,
    },
    Compressor {
        #[serde(default = "default_comp_thresh")]
        threshold_db: f32,
        #[serde(default = "default_comp_ratio")]
        ratio: f32,
        #[serde(default = "default_comp_atk")]
        attack_ms: f32,
        #[serde(default = "default_comp_rel")]
        release_ms: f32,
        #[serde(default)]
        makeup_db: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub offset_sec: f32,
    pub duration: f32,
    #[serde(default = "default_one")]
    pub gain: f32,
    #[serde(default)]
    pub pan: f32,
    pub source: SourceSpec,
    pub amp_env: CurveSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<FilterSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<EffectSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SfxSpec {
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub variation: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<PresetSpec>,
    #[serde(default)]
    pub layers: Vec<LayerSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub master_fx: Vec<EffectSpec>,
    #[serde(default = "default_normalize_target")]
    pub normalize_target: f32,
    #[serde(default = "default_true")]
    pub soft_limit: bool,
}

impl Default for SfxSpec {
    fn default() -> Self {
        Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            seed: 1337,
            variation: 0.0,
            preset: None,
            layers: Vec::new(),
            master_fx: Vec::new(),
            normalize_target: 0.78,
            soft_limit: true,
        }
    }
}

impl SfxSpec {
    pub fn from_preset(kind: PresetKind) -> Self {
        Self {
            preset: Some(PresetSpec {
                kind,
                style: SfxStyle::Modern,
                duration: None,
                pitch_hz: None,
                intensity: 1.0,
                metallic: false,
                surface: SurfaceKind::Stone,
            }),
            ..Default::default()
        }
    }

    pub fn from_preset_styled(kind: PresetKind, style: SfxStyle, seed: u64) -> Self {
        let mut s = Self::from_preset(kind);
        s.seed = seed;
        if let Some(p) = &mut s.preset {
            p.style = style;
        }
        s
    }

    pub fn expand(&self) -> Result<Self, SfxError> {
        let mut out = self.clone();
        if let Some(preset) = &self.preset {
            let mut rng = Rng::new(self.seed ^ 0x464C_4F50_5253_4658);
            let (mut p_layers, mut p_fx) = expand_preset(preset, &mut rng);
            p_layers.extend(self.layers.clone());
            p_fx.extend(self.master_fx.clone());
            out.preset = None;
            out.layers = p_layers;
            out.master_fx = p_fx;
        }
        if out.layers.is_empty() {
            return Err(SfxError::EmptySpec);
        }
        Ok(out)
    }

    pub fn mutate(&self, new_seed: u64, amount: f32) -> Result<Self, SfxError> {
        let mut expanded = self.expand()?;
        expanded.seed = new_seed;
        let amt = amount.clamp(0.0, 1.0);
        if amt <= 1e-5 {
            return Ok(expanded);
        }
        let mut rng = Rng::new(new_seed ^ 0x9E37_79B9_7F4A_7C15);

        for layer in &mut expanded.layers {
            let pitch_factor = 1.0 + rng.next_signed() * 0.14 * amt;
            let dur_factor = (1.0 + rng.next_signed() * 0.16 * amt).clamp(0.65, 1.45);
            layer.duration = (layer.duration * dur_factor).max(0.008);
            if layer.offset_sec > 0.002 {
                layer.offset_sec =
                    (layer.offset_sec * (1.0 + rng.next_signed() * 0.15 * amt)).max(0.0);
            }
            layer.pan = (layer.pan + rng.next_signed() * 0.2 * amt).clamp(-1.0, 1.0);

            match &mut layer.source {
                SourceSpec::Osc {
                    freq, detune_cents, ..
                } => {
                    *freq = freq.scale_values(pitch_factor);
                    if *detune_cents > 0.0 {
                        *detune_cents =
                            (*detune_cents * (1.0 + rng.next_signed() * 0.3 * amt)).max(0.0);
                    }
                }
                SourceSpec::Noise { lfsr_rate_hz, .. } => {
                    *lfsr_rate_hz = (*lfsr_rate_hz * pitch_factor).clamp(200.0, 44_100.0);
                }
                SourceSpec::Fm {
                    carrier_freq,
                    mod_index,
                    ..
                } => {
                    *carrier_freq = carrier_freq.scale_values(pitch_factor);
                    *mod_index =
                        mod_index.scale_values(1.0 + rng.next_signed() * 0.25 * amt);
                }
                SourceSpec::Modal {
                    base_freq,
                    decay,
                    brightness,
                    ..
                } => {
                    *base_freq = (*base_freq * pitch_factor).clamp(30.0, 10_000.0);
                    *decay = (*decay * dur_factor).clamp(0.015, 4.0);
                    *brightness =
                        (*brightness * (1.0 + rng.next_signed() * 0.25 * amt)).clamp(0.1, 2.0);
                }
                SourceSpec::Pluck {
                    freq, brightness, ..
                } => {
                    *freq = (*freq * pitch_factor).clamp(40.0, 6000.0);
                    *brightness =
                        (*brightness * (1.0 + rng.next_signed() * 0.2 * amt)).clamp(0.1, 0.99);
                }
                SourceSpec::Arpeggio {
                    notes_hz, step_sec, ..
                } => {
                    for n in notes_hz.iter_mut() {
                        *n = (*n * pitch_factor).clamp(20.0, 12_000.0);
                    }
                    *step_sec = (*step_sec * dur_factor).clamp(0.012, 0.5);
                }
            }

            if let Some(f) = &mut layer.filter {
                let cut_factor = 1.0 + rng.next_signed() * 0.22 * amt;
                f.cutoff = f.cutoff.scale_values(cut_factor);
            }
        }

        Ok(expanded)
    }

    pub fn to_ron_pretty(&self) -> Result<String, SfxError> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| SfxError::Serialization(e.to_string()))
    }

    pub fn from_ron(input: &str) -> Result<Self, SfxError> {
        ron::from_str(input).map_err(|e| SfxError::Serialization(e.to_string()))
    }
}

fn default_one() -> f32 {
    1.0
}

fn default_half() -> f32 {
    0.5
}

fn default_half_curve() -> CurveSpec {
    CurveSpec::Constant(0.5)
}

fn default_u32_one() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn default_lfsr_rate() -> f32 {
    14_000.0
}

fn default_modal_decay() -> f32 {
    0.35
}

fn default_modal_damping() -> f32 {
    0.35
}

fn default_exciter_ms() -> f32 {
    4.0
}

fn default_pluck_decay() -> f32 {
    0.992
}

fn default_pluck_damping() -> f32 {
    0.25
}

fn default_pick_pos() -> f32 {
    0.28
}

fn default_pluck_brightness() -> f32 {
    0.65
}

fn default_arp_step() -> f32 {
    0.055
}

fn default_q() -> f32 {
    0.707
}

fn default_drive() -> f32 {
    1.8
}

fn default_bits() -> u8 {
    8
}

fn default_delay_sec() -> f32 {
    0.12
}

fn default_feedback() -> f32 {
    0.35
}

fn default_damp() -> f32 {
    0.4
}

fn default_mix() -> f32 {
    0.35
}

fn default_room_size() -> f32 {
    0.55
}

fn default_predelay() -> f32 {
    10.0
}

fn default_reverb_mix() -> f32 {
    0.25
}

fn default_chorus_rate() -> f32 {
    1.5
}

fn default_chorus_depth() -> f32 {
    2.5
}

fn default_comp_thresh() -> f32 {
    -14.0
}

fn default_comp_ratio() -> f32 {
    3.5
}

fn default_comp_atk() -> f32 {
    2.0
}

fn default_comp_rel() -> f32 {
    60.0
}

fn default_sample_rate() -> u32 {
    DEFAULT_SAMPLE_RATE
}

fn default_seed() -> u64 {
    1337
}

fn default_normalize_target() -> f32 {
    0.78
}
