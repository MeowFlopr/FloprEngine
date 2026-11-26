use flopr_sfx::buffer::{AudioBuffer, Rng};
use flopr_sfx::dsp::{self, FilterMode};
use flopr_sfx::envelope::CurveSpec;
use flopr_sfx::osc::{self, ModalMaterial, NoiseColor, WaveKind};
use flopr_sfx::spec::{EffectSpec, FilterSpec, SourceSpec};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstrumentPreset {
    ChipLead,
    ChipSquare25,
    ChipTriangleBass,
    ChipArp,
    FmElectricPiano,
    FmBass,
    FmBell,
    SynthSawLead,
    SynthPad,
    SynthSubBass,
    PluckGuitar,
    PluckHarp,
    StringsPad,
    Kick808,
    KickRetro,
    SnareModern,
    SnareRetro,
    HiHatClosed,
    HiHatOpen,
    Clap,
    Tom,
    Crash,
}

impl InstrumentPreset {
    pub const ALL: &'static [InstrumentPreset] = &[
        Self::ChipLead,
        Self::ChipSquare25,
        Self::ChipTriangleBass,
        Self::ChipArp,
        Self::FmElectricPiano,
        Self::FmBass,
        Self::FmBell,
        Self::SynthSawLead,
        Self::SynthPad,
        Self::SynthSubBass,
        Self::PluckGuitar,
        Self::PluckHarp,
        Self::StringsPad,
        Self::Kick808,
        Self::KickRetro,
        Self::SnareModern,
        Self::SnareRetro,
        Self::HiHatClosed,
        Self::HiHatOpen,
        Self::Clap,
        Self::Tom,
        Self::Crash,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ChipLead => "chip_lead",
            Self::ChipSquare25 => "chip_square25",
            Self::ChipTriangleBass => "chip_triangle_bass",
            Self::ChipArp => "chip_arp",
            Self::FmElectricPiano => "fm_electric_piano",
            Self::FmBass => "fm_bass",
            Self::FmBell => "fm_bell",
            Self::SynthSawLead => "synth_saw_lead",
            Self::SynthPad => "synth_pad",
            Self::SynthSubBass => "synth_sub_bass",
            Self::PluckGuitar => "pluck_guitar",
            Self::PluckHarp => "pluck_harp",
            Self::StringsPad => "strings_pad",
            Self::Kick808 => "kick_808",
            Self::KickRetro => "kick_retro",
            Self::SnareModern => "snare_modern",
            Self::SnareRetro => "snare_retro",
            Self::HiHatClosed => "hi_hat_closed",
            Self::HiHatOpen => "hi_hat_open",
            Self::Clap => "clap",
            Self::Tom => "tom",
            Self::Crash => "crash",
        }
    }

    pub fn from_name(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase();
        Self::ALL.iter().copied().find(|p| p.name() == key)
    }

    pub fn is_drum(self) -> bool {
        matches!(
            self,
            Self::Kick808
                | Self::KickRetro
                | Self::SnareModern
                | Self::SnareRetro
                | Self::HiHatClosed
                | Self::HiHatOpen
                | Self::Clap
                | Self::Tom
                | Self::Crash
        )
    }

    pub fn is_kick(self) -> bool {
        matches!(self, Self::Kick808 | Self::KickRetro)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum InstrumentSpec {
    Preset(InstrumentPreset),
    Custom {
        source: SourceSpec,
        amp_env: CurveSpec,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<FilterSpec>,
        #[serde(default)]
        velocity_filter_amt: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fx: Vec<EffectSpec>,
    },
}

impl Default for InstrumentSpec {
    fn default() -> Self {
        Self::Preset(InstrumentPreset::SynthSawLead)
    }
}

pub fn apply_music_fx(buf: &mut AudioBuffer, fx: &EffectSpec) {
    match fx {
        EffectSpec::Filter(f) => dsp::apply_svf(buf, f.mode, &f.cutoff, f.q, f.gain_db),
        EffectSpec::Distortion { mode, drive, mix } => {
            dsp::apply_distortion(buf, *mode, *drive, *mix);
        }
        EffectSpec::Bitcrush {
            bits,
            downsample,
            mix,
        } => {
            dsp::apply_bitcrush(buf, *bits, *downsample, *mix);
        }
        EffectSpec::Delay {
            delay_sec,
            feedback,
            damp,
            mix,
            ping_pong,
        } => {
            dsp::apply_delay(buf, *delay_sec, *feedback, *damp, *mix, *ping_pong);
        }
        EffectSpec::Reverb {
            room_size,
            damp,
            pre_delay_ms,
            mix,
        } => {
            dsp::apply_reverb(buf, *room_size, *damp, *pre_delay_ms, *mix);
        }
        EffectSpec::Chorus {
            rate_hz,
            depth_ms,
            mix,
        } => {
            dsp::apply_chorus(buf, *rate_hz, *depth_ms, *mix);
        }
        EffectSpec::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
        } => {
            dsp::apply_compressor(
                buf,
                *threshold_db,
                *ratio,
                *attack_ms,
                *release_ms,
                *makeup_db,
            );
        }
    }
}

fn apply_envelope(buf: &mut AudioBuffer, env: &CurveSpec) {
    let n = buf.len();
    let samples = env.sample(n, buf.sample_rate);
    for (i, &e) in samples.iter().enumerate().take(n) {
        buf.left[i] *= e;
        buf.right[i] *= e;
    }
}

fn scale_buffer(buf: &mut AudioBuffer, gain: f32) {
    for s in &mut buf.left {
        *s *= gain;
    }
    for s in &mut buf.right {
        *s *= gain;
    }
}

pub fn render_note(
    spec: &InstrumentSpec,
    freq_hz: f32,
    note_dur_sec: f32,
    velocity: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    let vel = velocity.clamp(0.05, 1.0);
    let gate = note_dur_sec.clamp(0.02, 16.0);
    match spec {
        InstrumentSpec::Preset(preset) => {
            render_preset_note(*preset, freq_hz, gate, vel, sample_rate, rng)
        }
        InstrumentSpec::Custom {
            source,
            amp_env,
            filter,
            velocity_filter_amt,
            fx,
        } => {
            let release_tail = match amp_env {
                CurveSpec::Adsr { release, .. } => release.clamp(0.0, 2.5),
                _ => 0.0,
            };
            let dur = (gate + release_tail).clamp(0.02, 18.0);
            let ratio = (freq_hz / 440.0).clamp(0.05, 16.0);
            let mut buf = match source {
                SourceSpec::Osc {
                    wave,
                    freq,
                    duty,
                    voices,
                    detune_cents,
                    stereo_spread,
                    sub_gain,
                } => osc::render_osc(
                    *wave,
                    &freq.scale_values(ratio),
                    duty,
                    *voices,
                    *detune_cents,
                    *stereo_spread,
                    *sub_gain,
                    dur,
                    sample_rate,
                    rng,
                ),
                SourceSpec::Noise {
                    color,
                    lfsr_rate_hz,
                    lfsr_short,
                    stereo,
                } => osc::render_noise(*color, *lfsr_rate_hz, *lfsr_short, *stereo, dur, sample_rate, rng),
                SourceSpec::Fm {
                    carrier_freq,
                    mod_ratio,
                    mod_index,
                    feedback,
                    stereo_detune_cents,
                } => osc::render_fm(
                    &carrier_freq.scale_values(ratio),
                    *mod_ratio,
                    mod_index,
                    *feedback,
                    *stereo_detune_cents,
                    dur,
                    sample_rate,
                ),
                SourceSpec::Modal {
                    material,
                    base_freq,
                    decay,
                    damping,
                    brightness,
                    exciter_ms,
                } => osc::render_modal(
                    *material,
                    (*base_freq * ratio).clamp(25.0, 10_000.0),
                    *decay,
                    *damping,
                    *brightness,
                    *exciter_ms,
                    dur,
                    sample_rate,
                    rng,
                ),
                SourceSpec::Pluck {
                    freq,
                    decay,
                    damping,
                    pick_position,
                    brightness,
                } => osc::render_pluck(
                    (*freq * ratio).clamp(35.0, 6_000.0),
                    *decay,
                    *damping,
                    *pick_position,
                    *brightness,
                    dur,
                    sample_rate,
                    rng,
                ),
                SourceSpec::Arpeggio {
                    wave,
                    notes_hz,
                    step_sec,
                    duty,
                    note_decay,
                    stereo_spread,
                } => {
                    let scaled: Vec<f32> = notes_hz.iter().map(|f| f * ratio).collect();
                    osc::render_arpeggio(
                        *wave,
                        &scaled,
                        *step_sec,
                        *duty,
                        *note_decay,
                        *stereo_spread,
                        dur,
                        sample_rate,
                    )
                }
            };

            apply_envelope(&mut buf, amp_env);
            if let Some(f) = filter {
                let cut_scale = (1.0 + velocity_filter_amt * (vel - 0.5)).clamp(0.3, 2.5);
                dsp::apply_svf(
                    &mut buf,
                    f.mode,
                    &f.cutoff.scale_values(cut_scale),
                    f.q,
                    f.gain_db,
                );
            }
            for effect in fx {
                apply_music_fx(&mut buf, effect);
            }
            scale_buffer(&mut buf, vel);
            buf.apply_declick(0.002, 0.004);
            buf
        }
    }
}

fn render_preset_note(
    preset: InstrumentPreset,
    freq_hz: f32,
    gate: f32,
    vel: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    match preset {
        InstrumentPreset::ChipLead => {
            let rel = 0.06;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Square,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Linear {
                    start: 0.45,
                    end: 0.25,
                },
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.004,
                    decay: 0.08,
                    sustain: 0.72,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.52 * vel);
            buf.apply_declick(0.002, 0.004);
            buf
        }
        InstrumentPreset::ChipSquare25 => {
            let rel = 0.05;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Square,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.25),
                2,
                4.0,
                0.25,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.003,
                    decay: 0.09,
                    sustain: 0.58,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.48 * vel);
            buf.apply_declick(0.002, 0.004);
            buf
        }
        InstrumentPreset::ChipTriangleBass => {
            let rel = 0.03;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Triangle,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.25,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.003,
                    decay: 0.06,
                    sustain: 0.85,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.78 * vel);
            buf.apply_declick(0.002, 0.004);
            buf
        }
        InstrumentPreset::ChipArp => {
            let rel = 0.03;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Square,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.18),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 7.5,
                },
            );
            scale_buffer(&mut buf, 0.45 * vel);
            buf.apply_declick(0.001, 0.003);
            buf
        }
        InstrumentPreset::FmElectricPiano => {
            let rel = 0.25;
            let dur = gate + rel;
            let mut buf = osc::render_fm(
                &CurveSpec::Constant(freq_hz),
                2.0,
                &CurveSpec::Exp {
                    start: 2.6 * vel + 0.5,
                    end: 0.25,
                },
                0.08,
                5.0,
                dur,
                sample_rate,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.004,
                    decay: 0.28,
                    sustain: 0.45,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.62 * vel);
            buf.apply_declick(0.002, 0.005);
            buf
        }
        InstrumentPreset::FmBass => {
            let rel = 0.05;
            let dur = gate + rel;
            let mut buf = osc::render_fm(
                &CurveSpec::Constant(freq_hz),
                1.0,
                &CurveSpec::Exp {
                    start: 3.4 * vel + 0.8,
                    end: 0.4,
                },
                0.22,
                2.0,
                dur,
                sample_rate,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.003,
                    decay: 0.14,
                    sustain: 0.62,
                    release: rel,
                },
            );
            dsp::apply_svf(
                &mut buf,
                FilterMode::Lowpass,
                &CurveSpec::Constant((freq_hz * 6.0).clamp(400.0, 4200.0)),
                0.9,
                0.0,
            );
            scale_buffer(&mut buf, 0.78 * vel);
            buf.apply_declick(0.002, 0.004);
            buf
        }
        InstrumentPreset::FmBell => {
            let dur = (gate + 0.65).clamp(0.25, 4.0);
            let mut buf = osc::render_fm(
                &CurveSpec::Constant(freq_hz),
                3.5,
                &CurveSpec::Exp {
                    start: 3.8,
                    end: 0.2,
                },
                0.05,
                8.0,
                dur,
                sample_rate,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.003,
                    decay_rate: 3.8,
                },
            );
            scale_buffer(&mut buf, 0.55 * vel);
            buf.apply_declick(0.002, 0.006);
            buf
        }
        InstrumentPreset::SynthSawLead => {
            let rel = 0.12;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Saw,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                3,
                9.0,
                0.45,
                0.15,
                dur,
                sample_rate,
                rng,
            );
            let cutoff_top = (2200.0 + 3800.0 * vel).min(9000.0);
            dsp::apply_svf(
                &mut buf,
                FilterMode::Lowpass,
                &CurveSpec::Exp {
                    start: cutoff_top,
                    end: (freq_hz * 3.5).clamp(500.0, 2600.0),
                },
                1.4,
                0.0,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.012,
                    decay: 0.14,
                    sustain: 0.68,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.58 * vel);
            buf.apply_declick(0.002, 0.005);
            buf
        }
        InstrumentPreset::SynthPad => {
            let rel = 0.45;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Saw,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                5,
                14.0,
                0.75,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut buf,
                FilterMode::Lowpass,
                &CurveSpec::Linear {
                    start: 700.0 + 900.0 * vel,
                    end: 1400.0 + 1200.0 * vel,
                },
                0.85,
                0.0,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: (gate * 0.35).clamp(0.08, 0.45),
                    decay: 0.25,
                    sustain: 0.78,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.46 * vel);
            buf.apply_declick(0.005, 0.01);
            buf
        }
        InstrumentPreset::SynthSubBass => {
            let rel = 0.06;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Sine,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            let mut saw = osc::render_osc(
                WaveKind::Saw,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut saw,
                FilterMode::Lowpass,
                &CurveSpec::Constant((freq_hz * 3.0).clamp(180.0, 750.0)),
                1.1,
                0.0,
            );
            buf.mix_at(&saw, 0.0, 0.38, 0.0);
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.005,
                    decay: 0.1,
                    sustain: 0.85,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.82 * vel);
            buf.apply_declick(0.002, 0.005);
            buf
        }
        InstrumentPreset::PluckGuitar => {
            let dur = (gate + 0.4).clamp(0.25, 3.0);
            let mut buf = osc::render_pluck(
                freq_hz,
                0.994,
                0.28,
                0.28,
                (0.45 + 0.45 * vel).clamp(0.2, 0.95),
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: 0.002,
                    decay: 0.25,
                    sustain: 0.65,
                    release: 0.2,
                },
            );
            scale_buffer(&mut buf, 0.72 * vel);
            buf.apply_declick(0.001, 0.005);
            buf
        }
        InstrumentPreset::PluckHarp => {
            let dur = (gate + 0.7).clamp(0.35, 3.5);
            let mut buf = osc::render_pluck(
                freq_hz,
                0.996,
                0.16,
                0.42,
                (0.55 + 0.38 * vel).clamp(0.3, 0.96),
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 2.2,
                },
            );
            scale_buffer(&mut buf, 0.68 * vel);
            buf.apply_declick(0.001, 0.006);
            buf
        }
        InstrumentPreset::StringsPad => {
            let rel = 0.5;
            let dur = gate + rel;
            let mut buf = osc::render_osc(
                WaveKind::Saw,
                &CurveSpec::Constant(freq_hz),
                &CurveSpec::Constant(0.5),
                6,
                16.0,
                0.8,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut buf,
                FilterMode::Lowpass,
                &CurveSpec::Constant(1800.0 + 1600.0 * vel),
                0.7,
                0.0,
            );
            dsp::apply_chorus(&mut buf, 1.2, 2.2, 0.3);
            apply_envelope(
                &mut buf,
                &CurveSpec::Adsr {
                    attack: (gate * 0.4).clamp(0.12, 0.55),
                    decay: 0.2,
                    sustain: 0.85,
                    release: rel,
                },
            );
            scale_buffer(&mut buf, 0.45 * vel);
            buf.apply_declick(0.005, 0.01);
            buf
        }
        InstrumentPreset::Kick808 => {
            let dur = 0.34;
            let mut buf = osc::render_osc(
                WaveKind::Sine,
                &CurveSpec::Exp {
                    start: 145.0,
                    end: 46.0,
                },
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            let mut click = osc::render_noise(
                NoiseColor::White,
                14_000.0,
                false,
                false,
                0.018,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut click,
                FilterMode::Bandpass,
                &CurveSpec::Constant(1600.0),
                1.2,
                0.0,
            );
            apply_envelope(
                &mut click,
                &CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 120.0,
                },
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 9.5,
                },
            );
            buf.mix_at(&click, 0.0, 0.35, 0.0);
            dsp::apply_distortion(&mut buf, dsp::DistortionMode::SoftClip, 1.35, 0.45);
            scale_buffer(&mut buf, 0.95 * vel);
            buf.apply_declick(0.0005, 0.005);
            buf
        }
        InstrumentPreset::KickRetro => {
            let dur = 0.16;
            let mut buf = osc::render_osc(
                WaveKind::Triangle,
                &CurveSpec::Exp {
                    start: 190.0,
                    end: 42.0,
                },
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 18.0,
                },
            );
            scale_buffer(&mut buf, 0.92 * vel);
            buf.apply_declick(0.0005, 0.004);
            buf
        }
        InstrumentPreset::SnareModern => {
            let dur = 0.24;
            let mut body = osc::render_osc(
                WaveKind::Triangle,
                &CurveSpec::Exp {
                    start: 220.0,
                    end: 135.0,
                },
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                0.12,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut body,
                &CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 24.0,
                },
            );
            let mut noise =
                osc::render_noise(NoiseColor::White, 14_000.0, false, true, dur, sample_rate, rng);
            dsp::apply_svf(
                &mut noise,
                FilterMode::Highpass,
                &CurveSpec::Constant(1400.0),
                0.8,
                0.0,
            );
            apply_envelope(
                &mut noise,
                &CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 14.0,
                },
            );
            let mut out = AudioBuffer::silence(noise.len(), sample_rate);
            out.mix_at(&body, 0.0, 0.72 * vel, 0.0);
            out.mix_at(&noise, 0.0, 0.65 * vel, 0.0);
            out.apply_declick(0.0005, 0.005);
            out
        }
        InstrumentPreset::SnareRetro => {
            let dur = 0.16;
            let mut noise = osc::render_noise(
                NoiseColor::Lfsr,
                9_000.0,
                false,
                false,
                dur,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut noise,
                FilterMode::Bandpass,
                &CurveSpec::Constant(1800.0),
                0.7,
                0.0,
            );
            apply_envelope(
                &mut noise,
                &CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 20.0,
                },
            );
            scale_buffer(&mut noise, 0.62 * vel);
            noise.apply_declick(0.0005, 0.004);
            noise
        }
        InstrumentPreset::HiHatClosed => {
            let dur = 0.075;
            let mut buf =
                osc::render_noise(NoiseColor::White, 14_000.0, false, true, dur, sample_rate, rng);
            dsp::apply_svf(
                &mut buf,
                FilterMode::Highpass,
                &CurveSpec::Constant(6500.0),
                1.1,
                0.0,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 48.0,
                },
            );
            scale_buffer(&mut buf, 0.42 * vel);
            buf.apply_declick(0.0005, 0.003);
            buf
        }
        InstrumentPreset::HiHatOpen => {
            let dur = 0.34;
            let mut buf =
                osc::render_noise(NoiseColor::White, 14_000.0, false, true, dur, sample_rate, rng);
            dsp::apply_svf(
                &mut buf,
                FilterMode::Highpass,
                &CurveSpec::Constant(5800.0),
                1.0,
                0.0,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 9.0,
                },
            );
            scale_buffer(&mut buf, 0.42 * vel);
            buf.apply_declick(0.0005, 0.006);
            buf
        }
        InstrumentPreset::Clap => {
            let dur = 0.22;
            let mut out = AudioBuffer::silence((dur * sample_rate as f32) as usize, sample_rate);
            for burst in 0..3 {
                let mut n = osc::render_noise(
                    NoiseColor::White,
                    14_000.0,
                    false,
                    true,
                    0.04,
                    sample_rate,
                    rng,
                );
                dsp::apply_svf(
                    &mut n,
                    FilterMode::Bandpass,
                    &CurveSpec::Constant(1900.0),
                    1.1,
                    0.0,
                );
                apply_envelope(
                    &mut n,
                    &CurveSpec::Percussive {
                        attack: 0.0005,
                        decay_rate: 45.0,
                    },
                );
                out.mix_at(&n, burst as f32 * 0.011, 0.65 * vel, 0.0);
            }
            let mut tail =
                osc::render_noise(NoiseColor::White, 14_000.0, false, true, 0.18, sample_rate, rng);
            dsp::apply_svf(
                &mut tail,
                FilterMode::Bandpass,
                &CurveSpec::Constant(1600.0),
                0.9,
                0.0,
            );
            apply_envelope(
                &mut tail,
                &CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 16.0,
                },
            );
            out.mix_at(&tail, 0.025, 0.55 * vel, 0.0);
            out.apply_declick(0.0005, 0.005);
            out
        }
        InstrumentPreset::Tom => {
            let dur = 0.26;
            let base = freq_hz.clamp(65.0, 260.0);
            let mut buf = osc::render_osc(
                WaveKind::Sine,
                &CurveSpec::Exp {
                    start: base * 1.65,
                    end: base,
                },
                &CurveSpec::Constant(0.5),
                1,
                0.0,
                0.0,
                0.0,
                dur,
                sample_rate,
                rng,
            );
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 11.0,
                },
            );
            scale_buffer(&mut buf, 0.78 * vel);
            buf.apply_declick(0.0005, 0.005);
            buf
        }
        InstrumentPreset::Crash => {
            let dur = 0.85;
            let mut buf =
                osc::render_noise(NoiseColor::Pink, 14_000.0, false, true, dur, sample_rate, rng);
            let mut metal = osc::render_modal(
                ModalMaterial::Metal,
                620.0,
                0.65,
                0.2,
                1.6,
                6.0,
                dur,
                sample_rate,
                rng,
            );
            dsp::apply_svf(
                &mut buf,
                FilterMode::Highpass,
                &CurveSpec::Constant(4200.0),
                0.8,
                0.0,
            );
            dsp::apply_svf(
                &mut metal,
                FilterMode::Highpass,
                &CurveSpec::Constant(3000.0),
                0.8,
                0.0,
            );
            buf.mix_at(&metal, 0.0, 0.35, 0.0);
            apply_envelope(
                &mut buf,
                &CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 3.6,
                },
            );
            scale_buffer(&mut buf, 0.45 * vel);
            buf.apply_declick(0.001, 0.01);
            buf
        }
    }
}
