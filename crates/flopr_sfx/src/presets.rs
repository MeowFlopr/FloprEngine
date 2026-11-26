use crate::buffer::Rng;
use crate::dsp::{DistortionMode, FilterMode};
use crate::envelope::CurveSpec;
use crate::osc::{ModalMaterial, NoiseColor, WaveKind};
use crate::spec::{
    EffectSpec, FilterSpec, LayerSpec, PresetKind, PresetSpec, SfxStyle, SourceSpec, SurfaceKind,
};

fn layer(
    name: &str,
    offset_sec: f32,
    duration: f32,
    gain: f32,
    source: SourceSpec,
    amp_env: CurveSpec,
) -> LayerSpec {
    LayerSpec {
        name: Some(String::from(name)),
        enabled: true,
        offset_sec,
        duration,
        gain,
        pan: 0.0,
        source,
        amp_env,
        filter: None,
        fx: Vec::new(),
    }
}

fn filter(mode: FilterMode, cutoff: CurveSpec, q: f32) -> FilterSpec {
    FilterSpec {
        mode,
        cutoff,
        q,
        gain_db: 0.0,
    }
}

pub fn expand_preset(spec: &PresetSpec, rng: &mut Rng) -> (Vec<LayerSpec>, Vec<EffectSpec>) {
    let intensity = spec.intensity.clamp(0.1, 2.0);
    let pitch_mul = spec
        .pitch_hz
        .map(|p| (p / default_base_pitch(spec.kind)).clamp(0.25, 4.0))
        .unwrap_or(1.0);
    let dur_scale = spec
        .duration
        .map(|d| (d / default_duration(spec.kind, spec.style)).clamp(0.35, 3.0))
        .unwrap_or(1.0);

    match (spec.kind, spec.style) {
        (PresetKind::Laser, SfxStyle::Modern) => {
            let dur = 0.24 * dur_scale;
            let f_hi = 1550.0 * pitch_mul;
            let f_lo = 135.0 * pitch_mul;

            let mut zap = layer(
                "zap_transient",
                0.0,
                0.045 * dur_scale,
                0.65 * intensity,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Exp {
                        start: f_hi * 1.6,
                        end: f_hi * 0.5,
                    },
                    mod_ratio: 1.5,
                    mod_index: CurveSpec::Exp {
                        start: 5.5 * intensity,
                        end: 0.2,
                    },
                    feedback: 0.35,
                    stereo_detune_cents: 8.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 75.0 / dur_scale,
                },
            );
            zap.filter = Some(filter(
                FilterMode::Highpass,
                CurveSpec::Constant(350.0),
                0.8,
            ));

            let mut beam = layer(
                "beam_body",
                0.0,
                dur,
                0.85,
                SourceSpec::Osc {
                    wave: WaveKind::Saw,
                    freq: CurveSpec::Exp {
                        start: f_hi,
                        end: f_lo,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 3,
                    detune_cents: 14.0,
                    stereo_spread: 0.35,
                    sub_gain: 0.28,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 14.0 / dur_scale,
                },
            );
            beam.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 5400.0,
                    end: 420.0,
                },
                1.6,
            ));

            let sub = layer(
                "sub_punch",
                0.0,
                dur * 0.65,
                0.55,
                SourceSpec::Osc {
                    wave: WaveKind::Sine,
                    freq: CurveSpec::Exp {
                        start: 240.0 * pitch_mul,
                        end: 58.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 22.0 / dur_scale,
                },
            );

            let fx = vec![
                EffectSpec::Distortion {
                    mode: DistortionMode::Tanh,
                    drive: 1.45 * intensity,
                    mix: 0.6,
                },
                EffectSpec::Reverb {
                    room_size: 0.32,
                    damp: 0.45,
                    pre_delay_ms: 4.0,
                    mix: 0.16,
                },
            ];
            (vec![zap, beam, sub], fx)
        }
        (PresetKind::Laser, SfxStyle::Retro) => {
            let dur = 0.20 * dur_scale;
            let mut main = layer(
                "pulse_beam",
                0.0,
                dur,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Square,
                    freq: CurveSpec::Exp {
                        start: 1350.0 * pitch_mul,
                        end: 140.0 * pitch_mul,
                    },
                    duty: CurveSpec::Linear {
                        start: 0.18,
                        end: 0.5,
                    },
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 16.0 / dur_scale,
                },
            );
            main.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 6000.0,
                    end: 900.0,
                },
                1.1,
            ));

            let bite = layer(
                "lfsr_bite",
                0.0,
                0.03 * dur_scale,
                0.35,
                SourceSpec::Noise {
                    color: NoiseColor::Lfsr,
                    lfsr_rate_hz: 11_000.0,
                    lfsr_short: true,
                    stereo: false,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 80.0,
                },
            );

            let fx = vec![EffectSpec::Bitcrush {
                bits: 8,
                downsample: 2,
                mix: 0.45,
            }];
            (vec![main, bite], fx)
        }

        (PresetKind::Explosion, SfxStyle::Modern) => {
            let dur = 0.95 * dur_scale;
            let mut sub = layer(
                "sub_boom",
                0.0,
                dur * 0.85,
                0.95,
                SourceSpec::Osc {
                    wave: WaveKind::Sine,
                    freq: CurveSpec::Exp {
                        start: 120.0 * pitch_mul,
                        end: 28.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.003,
                    decay_rate: 5.2 / dur_scale,
                },
            );
            sub.fx.push(EffectSpec::Distortion {
                mode: DistortionMode::Tanh,
                drive: 2.2 * intensity,
                mix: 0.75,
            });

            let mut blast = layer(
                "blast_body",
                0.0,
                dur,
                0.95,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.004,
                    decay_rate: 3.6 / dur_scale,
                },
            );
            blast.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 3800.0,
                    end: 170.0,
                },
                1.35,
            ));

            let mut crack = layer(
                "initial_crack",
                0.0,
                0.075 * dur_scale,
                0.85 * intensity,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 16_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.0008,
                    decay_rate: 48.0 / dur_scale,
                },
            );
            crack.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Exp {
                    start: 3400.0,
                    end: 900.0,
                },
                0.9,
            ));

            let mut debris = layer(
                "debris_tail",
                0.025 * dur_scale,
                dur * 0.9,
                0.55,
                SourceSpec::Noise {
                    color: NoiseColor::Brown,
                    lfsr_rate_hz: 8000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.015,
                    decay_rate: 3.2 / dur_scale,
                },
            );
            debris.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Exp {
                    start: 950.0,
                    end: 160.0,
                },
                1.1,
            ));

            let fx = vec![
                EffectSpec::Compressor {
                    threshold_db: -12.0,
                    ratio: 4.0,
                    attack_ms: 1.5,
                    release_ms: 80.0,
                    makeup_db: 3.0,
                },
                EffectSpec::Distortion {
                    mode: DistortionMode::SoftClip,
                    drive: 1.5 * intensity,
                    mix: 0.4,
                },
                EffectSpec::Reverb {
                    room_size: 0.65,
                    damp: 0.45,
                    pre_delay_ms: 8.0,
                    mix: 0.25,
                },
            ];
            (vec![sub, blast, crack, debris], fx)
        }
        (PresetKind::Explosion, SfxStyle::Retro) => {
            let dur = 0.75 * dur_scale;
            let mut lfsr = layer(
                "lfsr_blast",
                0.0,
                dur,
                0.9,
                SourceSpec::Noise {
                    color: NoiseColor::Lfsr,
                    lfsr_rate_hz: 9000.0,
                    lfsr_short: false,
                    stereo: false,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 4.5 / dur_scale,
                },
            );
            lfsr.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 3600.0,
                    end: 280.0,
                },
                1.1,
            ));

            let boom = layer(
                "retro_boom",
                0.0,
                dur * 0.55,
                0.7,
                SourceSpec::Osc {
                    wave: WaveKind::Triangle,
                    freq: CurveSpec::Exp {
                        start: 110.0 * pitch_mul,
                        end: 32.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 6.5 / dur_scale,
                },
            );

            let fx = vec![EffectSpec::Bitcrush {
                bits: 7,
                downsample: 3,
                mix: 0.65,
            }];
            (vec![lfsr, boom], fx)
        }

        (PresetKind::Jump, SfxStyle::Modern) => {
            let dur = 0.22 * dur_scale;
            let mut air = layer(
                "air_pop",
                0.0,
                0.04 * dur_scale,
                0.35,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 65.0,
                },
            );
            air.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Exp {
                    start: 500.0,
                    end: 1800.0,
                },
                1.2,
            ));

            let mut sweep = layer(
                "jump_tone",
                0.0,
                dur,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Saw,
                    freq: CurveSpec::Pow {
                        start: 175.0 * pitch_mul,
                        end: 590.0 * pitch_mul,
                        power: 0.65,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 2,
                    detune_cents: 9.0,
                    stereo_spread: 0.25,
                    sub_gain: 0.35,
                },
                CurveSpec::Adsr {
                    attack: 0.006,
                    decay: 0.05 * dur_scale,
                    sustain: 0.65,
                    release: 0.08 * dur_scale,
                },
            );
            sweep.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 700.0,
                    end: 4200.0,
                },
                1.1,
            ));

            let fx = vec![EffectSpec::Reverb {
                room_size: 0.25,
                damp: 0.5,
                pre_delay_ms: 4.0,
                mix: 0.12,
            }];
            (vec![air, sweep], fx)
        }
        (PresetKind::Jump, SfxStyle::Retro) => {
            let dur = 0.20 * dur_scale;
            let body = layer(
                "square_jump",
                0.0,
                dur,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Square,
                    freq: CurveSpec::Exp {
                        start: 165.0 * pitch_mul,
                        end: 620.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.35),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Adsr {
                    attack: 0.004,
                    decay: 0.04,
                    sustain: 0.72,
                    release: 0.06,
                },
            );
            (vec![body], Vec::new())
        }

        (PresetKind::Coin, SfxStyle::Modern) => {
            let n1 = 987.77 * pitch_mul;
            let n2 = 1318.51 * pitch_mul;
            let step = 0.072 * dur_scale;

            let clink = layer(
                "coin_clink",
                0.0,
                0.09 * dur_scale,
                0.45,
                SourceSpec::Modal {
                    material: ModalMaterial::Coin,
                    base_freq: n1 * 2.0,
                    decay: 0.08 * dur_scale,
                    damping: 0.2,
                    brightness: 1.35,
                    exciter_ms: 2.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 28.0 / dur_scale,
                },
            );

            let bell1 = layer(
                "bell_note1",
                0.0,
                step * 1.4,
                0.8,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Constant(n1),
                    mod_ratio: 2.0,
                    mod_index: CurveSpec::Exp {
                        start: 2.8,
                        end: 0.25,
                    },
                    feedback: 0.1,
                    stereo_detune_cents: 6.0,
                },
                CurveSpec::Percussive {
                    attack: 0.0015,
                    decay_rate: 14.0 / dur_scale,
                },
            );

            let bell2 = layer(
                "bell_note2",
                step,
                0.34 * dur_scale,
                0.9,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Constant(n2),
                    mod_ratio: 2.0,
                    mod_index: CurveSpec::Exp {
                        start: 3.2,
                        end: 0.15,
                    },
                    feedback: 0.12,
                    stereo_detune_cents: 10.0,
                },
                CurveSpec::Percussive {
                    attack: 0.0015,
                    decay_rate: 9.5 / dur_scale,
                },
            );

            let shimmer = layer(
                "coin_shimmer",
                step,
                0.28 * dur_scale,
                0.32,
                SourceSpec::Osc {
                    wave: WaveKind::Triangle,
                    freq: CurveSpec::Constant(n2 * 2.0),
                    duty: CurveSpec::Constant(0.5),
                    voices: 2,
                    detune_cents: 7.0,
                    stereo_spread: 0.4,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.003,
                    decay_rate: 12.0 / dur_scale,
                },
            );

            let fx = vec![EffectSpec::Reverb {
                room_size: 0.42,
                damp: 0.3,
                pre_delay_ms: 6.0,
                mix: 0.2,
            }];
            (vec![clink, bell1, bell2, shimmer], fx)
        }
        (PresetKind::Coin, SfxStyle::Retro) => {
            let n1 = 987.77 * pitch_mul;
            let n2 = 1318.51 * pitch_mul;
            let step = 0.075 * dur_scale;
            let s1 = layer(
                "retro_coin_1",
                0.0,
                step + 0.01,
                0.85,
                SourceSpec::Osc {
                    wave: WaveKind::Square,
                    freq: CurveSpec::Constant(n1),
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 10.0 / dur_scale,
                },
            );
            let s2 = layer(
                "retro_coin_2",
                step,
                0.28 * dur_scale,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Square,
                    freq: CurveSpec::Constant(n2),
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 7.5 / dur_scale,
                },
            );
            (vec![s1, s2], Vec::new())
        }

        (PresetKind::Hit, SfxStyle::Modern) => {
            let dur = 0.19 * dur_scale;
            let mut snap = layer(
                "hit_snap",
                0.0,
                0.025 * dur_scale,
                0.8 * intensity,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 16_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 110.0,
                },
            );
            snap.filter = Some(filter(
                FilterMode::Highpass,
                CurveSpec::Constant(1400.0),
                0.8,
            ));

            let mut punch = layer(
                "hit_punch",
                0.0,
                dur,
                0.95,
                SourceSpec::Osc {
                    wave: WaveKind::Triangle,
                    freq: CurveSpec::Exp {
                        start: 280.0 * pitch_mul,
                        end: 48.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.45,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 18.0 / dur_scale,
                },
            );
            punch.fx.push(EffectSpec::Distortion {
                mode: DistortionMode::Tanh,
                drive: 2.6 * intensity,
                mix: 0.85,
            });

            let texture = if spec.metallic {
                layer(
                    "hit_metal",
                    0.0,
                    dur * 1.4,
                    0.75,
                    SourceSpec::Modal {
                        material: ModalMaterial::Metal,
                        base_freq: 380.0 * pitch_mul,
                        decay: 0.22 * dur_scale,
                        damping: 0.3,
                        brightness: 1.2,
                        exciter_ms: 3.0,
                    },
                    CurveSpec::Percussive {
                        attack: 0.001,
                        decay_rate: 10.0 / dur_scale,
                    },
                )
            } else {
                let mut smack = layer(
                    "hit_smack",
                    0.0,
                    0.09 * dur_scale,
                    0.7,
                    SourceSpec::Noise {
                        color: NoiseColor::Pink,
                        lfsr_rate_hz: 12_000.0,
                        lfsr_short: false,
                        stereo: true,
                    },
                    CurveSpec::Percussive {
                        attack: 0.001,
                        decay_rate: 32.0 / dur_scale,
                    },
                );
                smack.filter = Some(filter(
                    FilterMode::Bandpass,
                    CurveSpec::Exp {
                        start: 1600.0,
                        end: 420.0,
                    },
                    1.1,
                ));
                smack
            };

            let fx = vec![EffectSpec::Compressor {
                threshold_db: -10.0,
                ratio: 4.5,
                attack_ms: 0.8,
                release_ms: 45.0,
                makeup_db: 3.5,
            }];
            (vec![snap, punch, texture], fx)
        }
        (PresetKind::Hit, SfxStyle::Retro) => {
            let dur = 0.16 * dur_scale;
            let body = layer(
                "retro_punch",
                0.0,
                dur,
                0.85,
                SourceSpec::Osc {
                    wave: WaveKind::Square,
                    freq: CurveSpec::Exp {
                        start: 300.0 * pitch_mul,
                        end: 55.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.4),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 22.0 / dur_scale,
                },
            );
            let burst = layer(
                "retro_noise",
                0.0,
                0.06 * dur_scale,
                0.65,
                SourceSpec::Noise {
                    color: NoiseColor::Lfsr,
                    lfsr_rate_hz: 10_000.0,
                    lfsr_short: spec.metallic,
                    stereo: false,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 40.0,
                },
            );
            (
                vec![body, burst],
                vec![EffectSpec::Bitcrush {
                    bits: 7,
                    downsample: 2,
                    mix: 0.5,
                }],
            )
        }

        (PresetKind::Powerup, SfxStyle::Modern) => {
            let dur = 0.52 * dur_scale;
            let notes: Vec<f32> = [523.25, 659.25, 783.99, 987.77, 1174.66, 1567.98]
                .iter()
                .map(|&f| f * pitch_mul)
                .collect();

            let mut arp = layer(
                "arp_lead",
                0.0,
                dur,
                0.8,
                SourceSpec::Arpeggio {
                    wave: WaveKind::Saw,
                    notes_hz: notes,
                    step_sec: 0.065 * dur_scale,
                    duty: 0.5,
                    note_decay: 4.5,
                    stereo_spread: 0.45,
                },
                CurveSpec::Adsr {
                    attack: 0.008,
                    decay: 0.08 * dur_scale,
                    sustain: 0.78,
                    release: 0.16 * dur_scale,
                },
            );
            arp.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 1600.0,
                    end: 6500.0,
                },
                1.2,
            ));

            let shimmer = layer(
                "fm_pad",
                0.04 * dur_scale,
                dur * 0.92,
                0.55,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Exp {
                        start: 523.25 * pitch_mul,
                        end: 1046.5 * pitch_mul,
                    },
                    mod_ratio: 2.0,
                    mod_index: CurveSpec::Exp {
                        start: 2.5,
                        end: 0.4,
                    },
                    feedback: 0.15,
                    stereo_detune_cents: 12.0,
                },
                CurveSpec::Adsr {
                    attack: 0.04,
                    decay: 0.1,
                    sustain: 0.6,
                    release: 0.18 * dur_scale,
                },
            );

            let fx = vec![
                EffectSpec::Delay {
                    delay_sec: 0.095,
                    feedback: 0.35,
                    damp: 0.35,
                    mix: 0.25,
                    ping_pong: true,
                },
                EffectSpec::Reverb {
                    room_size: 0.55,
                    damp: 0.35,
                    pre_delay_ms: 8.0,
                    mix: 0.25,
                },
            ];
            (vec![arp, shimmer], fx)
        }
        (PresetKind::Powerup, SfxStyle::Retro) => {
            let dur = 0.42 * dur_scale;
            let notes: Vec<f32> = [330.0, 392.0, 523.25, 659.25, 783.99, 1046.50]
                .iter()
                .map(|&f| f * pitch_mul)
                .collect();
            let arp = layer(
                "retro_arp",
                0.0,
                dur,
                0.9,
                SourceSpec::Arpeggio {
                    wave: WaveKind::Square,
                    notes_hz: notes,
                    step_sec: 0.06 * dur_scale,
                    duty: 0.25,
                    note_decay: 3.0,
                    stereo_spread: 0.0,
                },
                CurveSpec::Adsr {
                    attack: 0.004,
                    decay: 0.04,
                    sustain: 0.8,
                    release: 0.1 * dur_scale,
                },
            );
            (vec![arp], Vec::new())
        }

        (PresetKind::UiClick, SfxStyle::Modern) => {
            let dur = 0.038 * dur_scale;
            let wood = layer(
                "wood_tap",
                0.0,
                dur,
                0.85,
                SourceSpec::Modal {
                    material: ModalMaterial::Wood,
                    base_freq: 1150.0 * pitch_mul,
                    decay: 0.03 * dur_scale,
                    damping: 0.45,
                    brightness: 1.1,
                    exciter_ms: 2.0,
                },
                CurveSpec::Percussive {
                    attack: 0.0008,
                    decay_rate: 70.0 / dur_scale,
                },
            );
            let tick = layer(
                "sine_tick",
                0.0,
                0.018 * dur_scale,
                0.5,
                SourceSpec::Osc {
                    wave: WaveKind::Sine,
                    freq: CurveSpec::Exp {
                        start: 1900.0 * pitch_mul,
                        end: 850.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.0008,
                    decay_rate: 120.0,
                },
            );
            (vec![wood, tick], Vec::new())
        }
        (PresetKind::UiClick, SfxStyle::Retro) => {
            let tick = layer(
                "retro_tick",
                0.0,
                0.025 * dur_scale,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Triangle,
                    freq: CurveSpec::Exp {
                        start: 1800.0 * pitch_mul,
                        end: 750.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 95.0,
                },
            );
            (vec![tick], Vec::new())
        }

        (PresetKind::UiConfirm, style) => {
            let wave = if style == SfxStyle::Retro {
                WaveKind::Square
            } else {
                WaveKind::Triangle
            };
            let n1 = 523.25 * pitch_mul;
            let n2 = 783.99 * pitch_mul;
            let l1 = layer(
                "confirm_1",
                0.0,
                0.08 * dur_scale,
                0.75,
                SourceSpec::Osc {
                    wave,
                    freq: CurveSpec::Constant(n1),
                    duty: CurveSpec::Constant(0.35),
                    voices: if style == SfxStyle::Modern { 2 } else { 1 },
                    detune_cents: 6.0,
                    stereo_spread: 0.25,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 18.0,
                },
            );
            let l2 = layer(
                "confirm_2",
                0.055 * dur_scale,
                0.18 * dur_scale,
                0.9,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Constant(n2),
                    mod_ratio: 2.0,
                    mod_index: CurveSpec::Exp {
                        start: if style == SfxStyle::Modern { 1.6 } else { 0.4 },
                        end: 0.1,
                    },
                    feedback: 0.0,
                    stereo_detune_cents: if style == SfxStyle::Modern { 8.0 } else { 0.0 },
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 11.0 / dur_scale,
                },
            );
            let fx = if style == SfxStyle::Modern {
                vec![EffectSpec::Reverb {
                    room_size: 0.3,
                    damp: 0.4,
                    pre_delay_ms: 4.0,
                    mix: 0.16,
                }]
            } else {
                Vec::new()
            };
            (vec![l1, l2], fx)
        }

        (PresetKind::UiCancel, style) => {
            let n1 = 440.0 * pitch_mul;
            let n2 = 311.13 * pitch_mul;
            let wave = if style == SfxStyle::Retro {
                WaveKind::Square
            } else {
                WaveKind::Triangle
            };
            let mut l1 = layer(
                "cancel_1",
                0.0,
                0.075 * dur_scale,
                0.75,
                SourceSpec::Osc {
                    wave,
                    freq: CurveSpec::Constant(n1),
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 20.0,
                },
            );
            let mut l2 = layer(
                "cancel_2",
                0.055 * dur_scale,
                0.15 * dur_scale,
                0.85,
                SourceSpec::Osc {
                    wave,
                    freq: CurveSpec::Linear {
                        start: n2,
                        end: n2 * 0.92,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 15.0 / dur_scale,
                },
            );
            l1.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Constant(2400.0),
                0.707,
            ));
            l2.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 2200.0,
                    end: 700.0,
                },
                0.8,
            ));
            (vec![l1, l2], Vec::new())
        }

        (PresetKind::Footstep, _) => {
            expand_footstep(spec.surface, spec.style, pitch_mul, dur_scale, intensity, rng)
        }

        (PresetKind::Sword, style) => {
            let dur = 0.28 * dur_scale;
            let mut whoosh = layer(
                "blade_air",
                0.0,
                dur,
                0.85,
                SourceSpec::Noise {
                    color: if style == SfxStyle::Retro {
                        NoiseColor::Lfsr
                    } else {
                        NoiseColor::Pink
                    },
                    lfsr_rate_hz: 13_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Adsr {
                    attack: 0.018 * dur_scale,
                    decay: 0.06 * dur_scale,
                    sustain: 0.5,
                    release: 0.14 * dur_scale,
                },
            );
            whoosh.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Keyframes(vec![(0.0, 450.0), (0.35, 2900.0), (1.0, 620.0)]),
                1.7,
            ));

            let ring = layer(
                "steel_ring",
                0.025 * dur_scale,
                dur * 1.15,
                0.6,
                SourceSpec::Modal {
                    material: ModalMaterial::Metal,
                    base_freq: 920.0 * pitch_mul,
                    decay: 0.22 * dur_scale,
                    damping: 0.3,
                    brightness: 1.4,
                    exciter_ms: 4.0,
                },
                CurveSpec::Percussive {
                    attack: 0.004,
                    decay_rate: 11.0 / dur_scale,
                },
            );

            let edge = layer(
                "blade_edge",
                0.015 * dur_scale,
                0.14 * dur_scale,
                0.35,
                SourceSpec::Modal {
                    material: ModalMaterial::Glass,
                    base_freq: 2200.0 * pitch_mul,
                    decay: 0.12 * dur_scale,
                    damping: 0.25,
                    brightness: 1.3,
                    exciter_ms: 2.5,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 18.0,
                },
            );

            let fx = vec![EffectSpec::Reverb {
                room_size: 0.35,
                damp: 0.4,
                pre_delay_ms: 5.0,
                mix: 0.18,
            }];
            (vec![whoosh, ring, edge], fx)
        }

        (PresetKind::Gunshot, style) => {
            let dur = 0.36 * dur_scale;
            let mut bolt = layer(
                "bolt_transient",
                0.0,
                0.018,
                0.85 * intensity,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 18_000.0,
                    lfsr_short: false,
                    stereo: false,
                },
                CurveSpec::Percussive {
                    attack: 0.0005,
                    decay_rate: 160.0,
                },
            );
            bolt.filter = Some(filter(
                FilterMode::Highpass,
                CurveSpec::Constant(1900.0),
                0.9,
            ));

            let mut blast = layer(
                "muzzle_blast",
                0.0,
                dur,
                0.95,
                SourceSpec::Noise {
                    color: if style == SfxStyle::Retro {
                        NoiseColor::Lfsr
                    } else {
                        NoiseColor::Pink
                    },
                    lfsr_rate_hz: 14_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.0008,
                    decay_rate: 13.0 / dur_scale,
                },
            );
            blast.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 9500.0,
                    end: 340.0,
                },
                1.2,
            ));

            let mut thump = layer(
                "chest_thump",
                0.0,
                0.14 * dur_scale,
                0.9,
                SourceSpec::Osc {
                    wave: WaveKind::Sine,
                    freq: CurveSpec::Exp {
                        start: 175.0 * pitch_mul,
                        end: 42.0 * pitch_mul,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 24.0 / dur_scale,
                },
            );
            thump.fx.push(EffectSpec::Distortion {
                mode: DistortionMode::Tanh,
                drive: 2.2 * intensity,
                mix: 0.8,
            });

            let mut fx = vec![
                EffectSpec::Compressor {
                    threshold_db: -11.0,
                    ratio: 4.5,
                    attack_ms: 0.5,
                    release_ms: 55.0,
                    makeup_db: 3.0,
                },
                EffectSpec::Reverb {
                    room_size: 0.52,
                    damp: 0.45,
                    pre_delay_ms: 12.0,
                    mix: 0.24,
                },
            ];
            if style == SfxStyle::Retro {
                fx.push(EffectSpec::Bitcrush {
                    bits: 8,
                    downsample: 2,
                    mix: 0.55,
                });
            }
            (vec![bolt, blast, thump], fx)
        }

        (PresetKind::Magic, style) => {
            let dur = 0.72 * dur_scale;
            let base = 587.33 * pitch_mul;
            let fm_shimmer = layer(
                "magic_fm",
                0.0,
                dur,
                0.75,
                SourceSpec::Fm {
                    carrier_freq: CurveSpec::Linear {
                        start: base,
                        end: base * 1.12,
                    },
                    mod_ratio: 2.0,
                    mod_index: CurveSpec::Exp {
                        start: 3.8 * intensity,
                        end: 0.35,
                    },
                    feedback: 0.2,
                    stereo_detune_cents: 14.0,
                },
                CurveSpec::Adsr {
                    attack: 0.03 * dur_scale,
                    decay: 0.16 * dur_scale,
                    sustain: 0.55,
                    release: 0.28 * dur_scale,
                },
            );

            let notes: Vec<f32> = [587.33, 739.99, 880.0, 1174.66, 1479.98, 1760.0]
                .iter()
                .map(|&f| f * pitch_mul)
                .collect();
            let arp = layer(
                "sparkle_arp",
                0.02,
                dur * 0.82,
                0.65,
                SourceSpec::Arpeggio {
                    wave: if style == SfxStyle::Retro {
                        WaveKind::Square
                    } else {
                        WaveKind::Sine
                    },
                    notes_hz: notes,
                    step_sec: 0.042 * dur_scale,
                    duty: 0.35,
                    note_decay: 6.0,
                    stereo_spread: 0.65,
                },
                CurveSpec::Adsr {
                    attack: 0.02,
                    decay: 0.12,
                    sustain: 0.6,
                    release: 0.22 * dur_scale,
                },
            );

            let mut air = layer(
                "magic_air",
                0.0,
                dur * 0.75,
                0.42,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Adsr {
                    attack: 0.06,
                    decay: 0.15,
                    sustain: 0.4,
                    release: 0.25,
                },
            );
            air.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Keyframes(vec![(0.0, 900.0), (0.4, 3400.0), (1.0, 1400.0)]),
                2.2,
            ));

            let fx = vec![
                EffectSpec::Chorus {
                    rate_hz: 1.8,
                    depth_ms: 3.0,
                    mix: 0.32,
                },
                EffectSpec::Delay {
                    delay_sec: 0.11,
                    feedback: 0.42,
                    damp: 0.35,
                    mix: 0.28,
                    ping_pong: true,
                },
                EffectSpec::Reverb {
                    room_size: 0.72,
                    damp: 0.32,
                    pre_delay_ms: 10.0,
                    mix: 0.32,
                },
            ];
            (vec![fm_shimmer, arp, air], fx)
        }

        (PresetKind::Glitch, _) => {
            let seg_count = 6usize;
            let seg_dur = (0.34 * dur_scale) / seg_count as f32;
            let freqs = [180.0, 340.0, 680.0, 1280.0, 2400.0, 4100.0];
            let mut layers = Vec::with_capacity(seg_count);
            for idx in 0..seg_count {
                let offset = idx as f32 * seg_dur * 0.92;
                let f = freqs[(rng.next_u64() as usize) % freqs.len()] * pitch_mul;
                let pan = rng.next_signed() * 0.55;
                let choice = idx % 3;
                let src = if choice == 0 {
                    SourceSpec::Osc {
                        wave: WaveKind::Square,
                        freq: CurveSpec::Constant(f),
                        duty: CurveSpec::Constant(0.2 + 0.3 * rng.next_f32()),
                        voices: 1,
                        detune_cents: 0.0,
                        stereo_spread: 0.0,
                        sub_gain: 0.0,
                    }
                } else if choice == 1 {
                    SourceSpec::Noise {
                        color: NoiseColor::Lfsr,
                        lfsr_rate_hz: 4000.0 + rng.next_f32() * 14_000.0,
                        lfsr_short: idx % 2 == 0,
                        stereo: true,
                    }
                } else {
                    SourceSpec::Fm {
                        carrier_freq: CurveSpec::Constant(f),
                        mod_ratio: 1.73,
                        mod_index: CurveSpec::Constant(4.5 * intensity),
                        feedback: 0.4,
                        stereo_detune_cents: 15.0,
                    }
                };
                let mut l = layer(
                    &format!("glitch_{idx}"),
                    offset,
                    seg_dur * 1.05,
                    0.85,
                    src,
                    CurveSpec::Adsr {
                        attack: 0.002,
                        decay: seg_dur * 0.2,
                        sustain: 0.85,
                        release: 0.004,
                    },
                );
                l.pan = pan;
                layers.push(l);
            }
            let fx = vec![EffectSpec::Bitcrush {
                bits: 5,
                downsample: 3,
                mix: 0.7,
            }];
            (layers, fx)
        }

        (PresetKind::Pickup, style) => {
            let dur = 0.28 * dur_scale;
            let f1 = 587.33 * pitch_mul;
            let f2 = 1174.66 * pitch_mul;
            let p1 = layer(
                "pickup_pluck_1",
                0.0,
                dur * 0.7,
                0.85,
                SourceSpec::Pluck {
                    freq: f1,
                    decay: 0.992,
                    damping: 0.22,
                    pick_position: 0.25,
                    brightness: 0.75,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 9.0 / dur_scale,
                },
            );
            let p2 = layer(
                "pickup_pluck_2",
                0.048 * dur_scale,
                dur,
                0.9,
                SourceSpec::Pluck {
                    freq: f2,
                    decay: 0.994,
                    damping: 0.18,
                    pick_position: 0.3,
                    brightness: 0.82,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 7.0 / dur_scale,
                },
            );
            let glow = layer(
                "pickup_glow",
                0.045 * dur_scale,
                dur * 0.85,
                0.4,
                SourceSpec::Osc {
                    wave: if style == SfxStyle::Retro {
                        WaveKind::Triangle
                    } else {
                        WaveKind::Sine
                    },
                    freq: CurveSpec::Constant(f2),
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.004,
                    decay_rate: 10.0 / dur_scale,
                },
            );
            let fx = vec![EffectSpec::Reverb {
                room_size: 0.38,
                damp: 0.35,
                pre_delay_ms: 5.0,
                mix: 0.2,
            }];
            (vec![p1, p2, glow], fx)
        }

        (PresetKind::Whoosh, style) => {
            let dur = 0.38 * dur_scale;
            let mut body = layer(
                "whoosh_air",
                0.0,
                dur,
                0.9,
                SourceSpec::Noise {
                    color: if style == SfxStyle::Retro {
                        NoiseColor::Lfsr
                    } else {
                        NoiseColor::Pink
                    },
                    lfsr_rate_hz: 11_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Adsr {
                    attack: 0.08 * dur_scale,
                    decay: 0.08 * dur_scale,
                    sustain: 0.6,
                    release: 0.18 * dur_scale,
                },
            );
            body.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Keyframes(vec![
                    (0.0, 220.0 * pitch_mul),
                    (0.42, 2600.0 * pitch_mul),
                    (1.0, 210.0 * pitch_mul),
                ]),
                1.5,
            ));

            let mut low = layer(
                "whoosh_low",
                0.0,
                dur,
                0.55,
                SourceSpec::Noise {
                    color: NoiseColor::Brown,
                    lfsr_rate_hz: 8000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Adsr {
                    attack: 0.07 * dur_scale,
                    decay: 0.1 * dur_scale,
                    sustain: 0.5,
                    release: 0.18 * dur_scale,
                },
            );
            low.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Constant(480.0),
                0.8,
            ));

            let fx = vec![EffectSpec::Chorus {
                rate_hz: 2.2,
                depth_ms: 3.5,
                mix: 0.3,
            }];
            (vec![body, low], fx)
        }
    }
}

fn expand_footstep(
    surface: SurfaceKind,
    style: SfxStyle,
    pitch_mul: f32,
    dur_scale: f32,
    intensity: f32,
    rng: &mut Rng,
) -> (Vec<LayerSpec>, Vec<EffectSpec>) {
    let jitter = 1.0 + rng.next_signed() * 0.05;
    let pm = pitch_mul * jitter;

    if style == SfxStyle::Retro {
        let mut lfsr = layer(
            "retro_step",
            0.0,
            0.09 * dur_scale,
            0.85,
            SourceSpec::Noise {
                color: NoiseColor::Lfsr,
                lfsr_rate_hz: match surface {
                    SurfaceKind::Grass | SurfaceKind::Snow => 14_000.0,
                    SurfaceKind::Metal => 9_000.0,
                    _ => 6_500.0,
                },
                lfsr_short: surface == SurfaceKind::Metal,
                stereo: false,
            },
            CurveSpec::Percussive {
                attack: 0.001,
                decay_rate: 32.0 / dur_scale,
            },
        );
        lfsr.filter = Some(filter(
            FilterMode::Bandpass,
            CurveSpec::Constant(1100.0 * pm),
            1.1,
        ));
        return (vec![lfsr], Vec::new());
    }

    match surface {
        SurfaceKind::Grass => {
            let mut heel = layer(
                "grass_swish_heel",
                0.0,
                0.10 * dur_scale,
                0.85,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.005,
                    decay_rate: 28.0 / dur_scale,
                },
            );
            heel.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Exp {
                    start: 2200.0 * pm,
                    end: 950.0 * pm,
                },
                1.2,
            ));

            let mut toe = layer(
                "grass_swish_toe",
                0.032 * dur_scale,
                0.09 * dur_scale,
                0.65,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.006,
                    decay_rate: 34.0 / dur_scale,
                },
            );
            toe.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Constant(2800.0 * pm),
                1.4,
            ));

            let thud = layer(
                "grass_thump",
                0.0,
                0.07 * dur_scale,
                0.45,
                SourceSpec::Osc {
                    wave: WaveKind::Sine,
                    freq: CurveSpec::Exp {
                        start: 130.0 * pm,
                        end: 55.0 * pm,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.002,
                    decay_rate: 38.0,
                },
            );
            (vec![heel, toe, thud], Vec::new())
        }
        SurfaceKind::Stone => {
            let heel = layer(
                "stone_heel",
                0.0,
                0.11 * dur_scale,
                0.9,
                SourceSpec::Modal {
                    material: ModalMaterial::Stone,
                    base_freq: 260.0 * pm,
                    decay: 0.065 * dur_scale,
                    damping: 0.65,
                    brightness: 0.9,
                    exciter_ms: 3.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 32.0 / dur_scale,
                },
            );
            let toe = layer(
                "stone_toe",
                0.028 * dur_scale,
                0.085 * dur_scale,
                0.6,
                SourceSpec::Modal {
                    material: ModalMaterial::Stone,
                    base_freq: 340.0 * pm,
                    decay: 0.05 * dur_scale,
                    damping: 0.7,
                    brightness: 1.0,
                    exciter_ms: 2.5,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 38.0 / dur_scale,
                },
            );
            let mut grit = layer(
                "stone_grit",
                0.0,
                0.045 * dur_scale,
                0.45 * intensity,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 16_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 70.0,
                },
            );
            grit.filter = Some(filter(
                FilterMode::Highpass,
                CurveSpec::Constant(2400.0),
                0.8,
            ));
            (vec![heel, toe, grit], Vec::new())
        }
        SurfaceKind::Metal => {
            let clank = layer(
                "metal_clank",
                0.0,
                0.24 * dur_scale,
                0.85,
                SourceSpec::Modal {
                    material: ModalMaterial::Metal,
                    base_freq: 310.0 * pm,
                    decay: 0.18 * dur_scale,
                    damping: 0.35,
                    brightness: 1.25,
                    exciter_ms: 3.5,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 14.0 / dur_scale,
                },
            );
            let sole = layer(
                "boot_sole",
                0.0,
                0.075 * dur_scale,
                0.65,
                SourceSpec::Osc {
                    wave: WaveKind::Triangle,
                    freq: CurveSpec::Exp {
                        start: 180.0 * pm,
                        end: 65.0 * pm,
                    },
                    duty: CurveSpec::Constant(0.5),
                    voices: 1,
                    detune_cents: 0.0,
                    stereo_spread: 0.0,
                    sub_gain: 0.0,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 36.0,
                },
            );
            let fx = vec![EffectSpec::Reverb {
                room_size: 0.32,
                damp: 0.45,
                pre_delay_ms: 3.0,
                mix: 0.16,
            }];
            (vec![clank, sole], fx)
        }
        SurfaceKind::Wood => {
            let heel = layer(
                "wood_heel",
                0.0,
                0.12 * dur_scale,
                0.9,
                SourceSpec::Modal {
                    material: ModalMaterial::Wood,
                    base_freq: 195.0 * pm,
                    decay: 0.08 * dur_scale,
                    damping: 0.45,
                    brightness: 0.95,
                    exciter_ms: 3.5,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 26.0 / dur_scale,
                },
            );
            let toe = layer(
                "wood_toe",
                0.03 * dur_scale,
                0.09 * dur_scale,
                0.6,
                SourceSpec::Modal {
                    material: ModalMaterial::Wood,
                    base_freq: 255.0 * pm,
                    decay: 0.06 * dur_scale,
                    damping: 0.5,
                    brightness: 1.0,
                    exciter_ms: 2.5,
                },
                CurveSpec::Percussive {
                    attack: 0.001,
                    decay_rate: 32.0,
                },
            );
            (vec![heel, toe], Vec::new())
        }
        SurfaceKind::Dirt => {
            let mut crunch = layer(
                "dirt_crunch",
                0.0,
                0.13 * dur_scale,
                0.9,
                SourceSpec::Noise {
                    color: NoiseColor::Brown,
                    lfsr_rate_hz: 10_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.003,
                    decay_rate: 22.0 / dur_scale,
                },
            );
            crunch.filter = Some(filter(
                FilterMode::Lowpass,
                CurveSpec::Exp {
                    start: 1800.0 * pm,
                    end: 340.0 * pm,
                },
                1.1,
            ));
            let mut gravel = layer(
                "dirt_gravel",
                0.02 * dur_scale,
                0.09 * dur_scale,
                0.55,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 12_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.004,
                    decay_rate: 30.0,
                },
            );
            gravel.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Constant(2100.0 * pm),
                1.5,
            ));
            (vec![crunch, gravel], Vec::new())
        }
        SurfaceKind::Snow => {
            let mut crunch1 = layer(
                "snow_crunch_1",
                0.0,
                0.13 * dur_scale,
                0.85,
                SourceSpec::Noise {
                    color: NoiseColor::White,
                    lfsr_rate_hz: 16_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.008,
                    decay_rate: 22.0 / dur_scale,
                },
            );
            crunch1.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Exp {
                    start: 3600.0 * pm,
                    end: 1700.0 * pm,
                },
                1.8,
            ));

            let mut squeak = layer(
                "snow_squeak",
                0.025 * dur_scale,
                0.09 * dur_scale,
                0.45,
                SourceSpec::Noise {
                    color: NoiseColor::Pink,
                    lfsr_rate_hz: 14_000.0,
                    lfsr_short: false,
                    stereo: true,
                },
                CurveSpec::Percussive {
                    attack: 0.006,
                    decay_rate: 28.0,
                },
            );
            squeak.filter = Some(filter(
                FilterMode::Bandpass,
                CurveSpec::Constant(4800.0 * pm),
                2.8,
            ));
            (vec![crunch1, squeak], Vec::new())
        }
    }
}

fn default_base_pitch(kind: PresetKind) -> f32 {
    match kind {
        PresetKind::Laser => 1200.0,
        PresetKind::Explosion => 100.0,
        PresetKind::Jump => 320.0,
        PresetKind::Coin => 987.77,
        PresetKind::Hit => 240.0,
        PresetKind::Powerup => 523.25,
        PresetKind::UiClick => 1150.0,
        PresetKind::UiConfirm => 523.25,
        PresetKind::UiCancel => 440.0,
        PresetKind::Footstep => 260.0,
        PresetKind::Sword => 920.0,
        PresetKind::Gunshot => 175.0,
        PresetKind::Magic => 587.33,
        PresetKind::Glitch => 680.0,
        PresetKind::Pickup => 587.33,
        PresetKind::Whoosh => 1000.0,
    }
}

fn default_duration(kind: PresetKind, style: SfxStyle) -> f32 {
    match (kind, style) {
        (PresetKind::Laser, SfxStyle::Modern) => 0.24,
        (PresetKind::Laser, SfxStyle::Retro) => 0.20,
        (PresetKind::Explosion, SfxStyle::Modern) => 0.95,
        (PresetKind::Explosion, SfxStyle::Retro) => 0.75,
        (PresetKind::Jump, _) => 0.22,
        (PresetKind::Coin, _) => 0.34,
        (PresetKind::Hit, _) => 0.19,
        (PresetKind::Powerup, _) => 0.50,
        (PresetKind::UiClick, _) => 0.038,
        (PresetKind::UiConfirm, _) => 0.24,
        (PresetKind::UiCancel, _) => 0.21,
        (PresetKind::Footstep, _) => 0.13,
        (PresetKind::Sword, _) => 0.30,
        (PresetKind::Gunshot, _) => 0.36,
        (PresetKind::Magic, _) => 0.72,
        (PresetKind::Glitch, _) => 0.35,
        (PresetKind::Pickup, _) => 0.28,
        (PresetKind::Whoosh, _) => 0.38,
    }
}
