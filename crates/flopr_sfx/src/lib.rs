//! Procedural audio synthesizer for game sound effects (oscillators, modal resonators, envelopes, filters, and `.sfx.ron` presets).

pub mod buffer;
pub mod dsp;
pub mod envelope;
pub mod osc;
pub mod presets;
pub mod spec;

pub use buffer::{
    AudioBuffer, DEFAULT_SAMPLE_RATE, MAX_DURATION_SEC, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE, Rng,
};
pub use dsp::{DistortionMode, FilterMode};
pub use envelope::CurveSpec;
pub use osc::{ModalMaterial, NoiseColor, WaveKind};
pub use spec::{
    EffectSpec, FilterSpec, LayerSpec, PresetKind, PresetSpec, SfxSpec, SfxStyle, SourceSpec,
    SurfaceKind,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SfxError {
    #[error("Invalid sample rate {0} Hz (expected {MIN_SAMPLE_RATE}..={MAX_SAMPLE_RATE})")]
    InvalidSampleRate(u32),
    #[error("Invalid duration {0}s")]
    InvalidDuration(f32),
    #[error("SfxSpec has no enabled layers or preset")]
    EmptySpec,
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug)]
pub struct RenderedSfx {
    pub buffer: AudioBuffer,
    pub peak: f32,
    pub rms: f32,
    pub crest_factor: f32,
}

const BUILTIN_PRESET_NAMES: &[&str] = &[
    "laser",
    "explosion",
    "jump",
    "coin",
    "hit",
    "powerup",
    "ui_click",
    "ui_confirm",
    "ui_cancel",
    "footstep",
    "sword",
    "gunshot",
    "magic",
    "glitch",
    "pickup",
    "whoosh",
];

pub fn builtin_presets() -> &'static [&'static str] {
    BUILTIN_PRESET_NAMES
}

fn apply_effect(buf: &mut AudioBuffer, fx: &EffectSpec) {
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

fn render_layer(layer: &LayerSpec, sample_rate: u32, rng: &mut Rng) -> AudioBuffer {
    let dur = layer.duration.clamp(0.004, MAX_DURATION_SEC);
    let mut buf = match &layer.source {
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
            freq,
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
        } => osc::render_noise(
            *color,
            *lfsr_rate_hz,
            *lfsr_short,
            *stereo,
            dur,
            sample_rate,
            rng,
        ),
        SourceSpec::Fm {
            carrier_freq,
            mod_ratio,
            mod_index,
            feedback,
            stereo_detune_cents,
        } => osc::render_fm(
            carrier_freq,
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
            *base_freq,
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
            *freq,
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
        } => osc::render_arpeggio(
            *wave,
            notes_hz,
            *step_sec,
            *duty,
            *note_decay,
            *stereo_spread,
            dur,
            sample_rate,
        ),
    };

    let n = buf.len();
    let env = layer.amp_env.sample(n, sample_rate);
    for (i, &e) in env.iter().enumerate().take(n) {
        buf.left[i] *= e;
        buf.right[i] *= e;
    }

    if let Some(f) = &layer.filter {
        dsp::apply_svf(&mut buf, f.mode, &f.cutoff, f.q, f.gain_db);
    }

    for fx in &layer.fx {
        apply_effect(&mut buf, fx);
    }

    buf.apply_declick(0.001, 0.002);
    buf
}

pub fn render_spec(spec: &SfxSpec) -> Result<RenderedSfx, SfxError> {
    if spec.sample_rate < MIN_SAMPLE_RATE || spec.sample_rate > MAX_SAMPLE_RATE {
        return Err(SfxError::InvalidSampleRate(spec.sample_rate));
    }

    let expanded = if spec.variation > 1e-5 {
        spec.mutate(spec.seed, spec.variation)?
    } else {
        spec.expand()?
    };

    let enabled_layers: Vec<&LayerSpec> = expanded.layers.iter().filter(|l| l.enabled).collect();
    if enabled_layers.is_empty() {
        return Err(SfxError::EmptySpec);
    }

    for l in &enabled_layers {
        if !l.duration.is_finite() || l.duration <= 0.0 || l.duration > MAX_DURATION_SEC {
            return Err(SfxError::InvalidDuration(l.duration));
        }
        if !l.offset_sec.is_finite() || l.offset_sec < 0.0 || l.offset_sec > MAX_DURATION_SEC {
            return Err(SfxError::InvalidDuration(l.offset_sec));
        }
    }

    let mut master = AudioBuffer::silence(1, expanded.sample_rate);
    let mut base_rng = Rng::new(expanded.seed);

    for (idx, layer) in enabled_layers.iter().enumerate() {
        let mut layer_rng = base_rng.fork(idx as u64 + 1);
        let rendered_layer = render_layer(layer, expanded.sample_rate, &mut layer_rng);
        master.mix_at(&rendered_layer, layer.offset_sec, layer.gain, layer.pan);
    }

    for fx in &expanded.master_fx {
        apply_effect(&mut master, fx);
    }

    dsp::apply_master_limiter_and_normalize(
        &mut master,
        expanded.normalize_target,
        expanded.soft_limit,
    );
    master.trim_tail(0.0005, 0.04);

    let max_samples = (MAX_DURATION_SEC * expanded.sample_rate as f32).round() as usize;
    if master.len() > max_samples {
        master.left.truncate(max_samples);
        master.right.truncate(max_samples);
        master.apply_declick(0.0, 0.005);
    }

    let peak = master.peak();
    let rms = master.rms();
    let crest_factor = master.crest_factor();
    Ok(RenderedSfx {
        buffer: master,
        peak,
        rms,
        crest_factor,
    })
}

pub fn render_preset(
    kind: PresetKind,
    style: SfxStyle,
    seed: u64,
) -> Result<RenderedSfx, SfxError> {
    let spec = SfxSpec::from_preset_styled(kind, style, seed);
    render_spec(&spec)
}

pub fn render_variations(spec: &SfxSpec, count: usize) -> Result<Vec<RenderedSfx>, SfxError> {
    let n = count.clamp(1, 32);
    let mut out = Vec::with_capacity(n);
    let amt = if spec.variation > 1e-5 {
        spec.variation
    } else {
        0.22
    };
    for i in 0..n {
        let mut varied = spec.clone();
        varied.seed = spec
            .seed
            .wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        varied.variation = amt;
        out.push(render_spec(&varied)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn assert_healthy_sfx(rendered: &RenderedSfx, label: &str) {
        let b = &rendered.buffer;
        assert!(!b.is_empty(), "{label}: empty buffer");
        assert!(b.duration() > 0.01, "{label}: too short ({})", b.duration());
        assert!(
            b.left.iter().all(|s| s.is_finite()) && b.right.iter().all(|s| s.is_finite()),
            "{label}: non-finite samples"
        );
        assert!(
            rendered.peak > 0.2 && rendered.peak <= 1.0,
            "{label}: bad peak {}",
            rendered.peak
        );
        assert!(
            rendered.rms > 0.01 && rendered.rms <= 0.28,
            "{label}: unexpected rms {}",
            rendered.rms
        );
        assert!(
            b.dc_offset().abs() < 0.03,
            "{label}: excessive dc offset {}",
            b.dc_offset()
        );
        let n = b.len();
        assert!(
            b.left[0].abs() < 0.05 && b.right[0].abs() < 0.05,
            "{label}: start click ({}, {})",
            b.left[0],
            b.right[0]
        );
        assert!(
            b.left[n - 1].abs() < 0.05 && b.right[n - 1].abs() < 0.05,
            "{label}: end click ({}, {})",
            b.left[n - 1],
            b.right[n - 1]
        );
    }

    #[test]
    fn all_presets_modern_and_retro_render_cleanly() {
        for &kind in PresetKind::ALL {
            for style in [SfxStyle::Modern, SfxStyle::Retro] {
                let res = render_preset(kind, style, 1337).unwrap();
                assert_healthy_sfx(&res, &format!("{:?}/{:?}", kind, style));
            }
        }

        let surfaces = [
            SurfaceKind::Grass,
            SurfaceKind::Stone,
            SurfaceKind::Metal,
            SurfaceKind::Wood,
            SurfaceKind::Dirt,
            SurfaceKind::Snow,
        ];
        for surface in surfaces {
            let mut spec = SfxSpec::from_preset(PresetKind::Footstep);
            if let Some(p) = &mut spec.preset {
                p.surface = surface;
            }
            let res = render_spec(&spec).unwrap();
            assert_healthy_sfx(&res, &format!("Footstep/{:?}", surface));
        }

        let mut hit_metal = SfxSpec::from_preset(PresetKind::Hit);
        if let Some(p) = &mut hit_metal.preset {
            p.metallic = true;
        }
        assert_healthy_sfx(&render_spec(&hit_metal).unwrap(), "Hit/Metallic");
    }

    #[test]
    fn dsp_primitives_stability_and_stereo() {
        let mut rng = Rng::new(42);
        let freq = CurveSpec::Exp {
            start: 14_000.0,
            end: 60.0,
        };
        let duty = CurveSpec::Constant(0.35);
        for wave in [
            WaveKind::Sine,
            WaveKind::Saw,
            WaveKind::Square,
            WaveKind::Triangle,
        ] {
            let mut buf = osc::render_osc(
                wave,
                &freq,
                &duty,
                3,
                12.0,
                0.6,
                0.25,
                0.25,
                DEFAULT_SAMPLE_RATE,
                &mut rng,
            );
            dsp::apply_svf(
                &mut buf,
                FilterMode::Lowpass,
                &CurveSpec::Exp {
                    start: 14_000.0,
                    end: 60.0,
                },
                8.0,
                0.0,
            );
            assert!(buf.left.iter().all(|s| s.is_finite()));
            assert!(buf.peak() > 0.05);
            assert_ne!(buf.left, buf.right);
        }

        let fm = osc::render_fm(
            &CurveSpec::Constant(440.0),
            2.0,
            &CurveSpec::Exp {
                start: 5.0,
                end: 0.2,
            },
            0.4,
            10.0,
            0.25,
            DEFAULT_SAMPLE_RATE,
        );
        assert!(fm.peak() > 0.1);
        assert_ne!(fm.left, fm.right);

        for mat in [
            ModalMaterial::Metal,
            ModalMaterial::Wood,
            ModalMaterial::Stone,
            ModalMaterial::Glass,
            ModalMaterial::Coin,
            ModalMaterial::Bell,
            ModalMaterial::Drum,
        ] {
            let m = osc::render_modal(
                mat,
                420.0,
                0.25,
                0.35,
                1.1,
                4.0,
                0.25,
                DEFAULT_SAMPLE_RATE,
                &mut rng,
            );
            assert!(m.peak() > 0.1, "modal {:?} silent", mat);
            assert!(m.left.iter().all(|s| s.is_finite()));
        }

        let mut pluck = osc::render_pluck(330.0, 0.992, 0.25, 0.28, 0.7, 0.3, DEFAULT_SAMPLE_RATE, &mut rng);
        assert!(pluck.peak() > 0.1);
        assert_ne!(pluck.left, pluck.right);

        dsp::apply_distortion(&mut pluck, DistortionMode::Fold, 3.5, 0.8);
        dsp::apply_chorus(&mut pluck, 1.5, 2.5, 0.4);
        dsp::apply_delay(&mut pluck, 0.08, 0.4, 0.35, 0.35, true);
        dsp::apply_reverb(&mut pluck, 0.65, 0.4, 8.0, 0.35);
        dsp::apply_compressor(&mut pluck, -12.0, 4.0, 1.0, 50.0, 2.0);
        assert!(pluck.left.iter().all(|s| s.is_finite()));
        assert!(pluck.right.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn determinism_and_variations() {
        let a = render_preset(PresetKind::Explosion, SfxStyle::Modern, 999).unwrap();
        let b = render_preset(PresetKind::Explosion, SfxStyle::Modern, 999).unwrap();
        assert_eq!(a.buffer, b.buffer);

        let mut base = SfxSpec::from_preset(PresetKind::Hit);
        base.variation = 0.3;
        let vars = render_variations(&base, 4).unwrap();
        assert_eq!(vars.len(), 4);
        for (i, v) in vars.iter().enumerate() {
            assert_healthy_sfx(v, &format!("var_{i}"));
        }
        assert_ne!(vars[0].buffer, vars[1].buffer);
        assert_ne!(vars[1].buffer, vars[2].buffer);
    }

    #[test]
    fn spec_json_and_ron_roundtrip() {
        let spec = SfxSpec {
            sample_rate: 44_100,
            seed: 777,
            variation: 0.0,
            preset: None,
            layers: vec![
                LayerSpec {
                    name: Some(String::from("osc")),
                    enabled: true,
                    offset_sec: 0.0,
                    duration: 0.2,
                    gain: 0.8,
                    pan: -0.2,
                    source: SourceSpec::Osc {
                        wave: WaveKind::Saw,
                        freq: CurveSpec::Exp {
                            start: 660.0,
                            end: 110.0,
                        },
                        duty: CurveSpec::Linear {
                            start: 0.2,
                            end: 0.5,
                        },
                        voices: 2,
                        detune_cents: 8.0,
                        stereo_spread: 0.3,
                        sub_gain: 0.2,
                    },
                    amp_env: CurveSpec::Adsr {
                        attack: 0.01,
                        decay: 0.05,
                        sustain: 0.6,
                        release: 0.08,
                    },
                    filter: Some(FilterSpec {
                        mode: FilterMode::Lowpass,
                        cutoff: CurveSpec::Pow {
                            start: 4000.0,
                            end: 400.0,
                            power: 1.5,
                        },
                        q: 1.2,
                        gain_db: 0.0,
                    }),
                    fx: vec![EffectSpec::Distortion {
                        mode: DistortionMode::Asymmetric,
                        drive: 1.5,
                        mix: 0.5,
                    }],
                },
                LayerSpec {
                    name: Some(String::from("modal")),
                    enabled: true,
                    offset_sec: 0.02,
                    duration: 0.18,
                    gain: 0.6,
                    pan: 0.2,
                    source: SourceSpec::Modal {
                        material: ModalMaterial::Bell,
                        base_freq: 880.0,
                        decay: 0.16,
                        damping: 0.3,
                        brightness: 1.1,
                        exciter_ms: 3.0,
                    },
                    amp_env: CurveSpec::Percussive {
                        attack: 0.002,
                        decay_rate: 8.0,
                    },
                    filter: None,
                    fx: Vec::new(),
                },
                LayerSpec {
                    name: Some(String::from("pluck")),
                    enabled: true,
                    offset_sec: 0.04,
                    duration: 0.22,
                    gain: 0.7,
                    pan: 0.0,
                    source: SourceSpec::Pluck {
                        freq: 440.0,
                        decay: 0.99,
                        damping: 0.25,
                        pick_position: 0.3,
                        brightness: 0.7,
                    },
                    amp_env: CurveSpec::Constant(1.0),
                    filter: None,
                    fx: Vec::new(),
                },
                LayerSpec {
                    name: Some(String::from("arp")),
                    enabled: true,
                    offset_sec: 0.01,
                    duration: 0.2,
                    gain: 0.4,
                    pan: 0.0,
                    source: SourceSpec::Arpeggio {
                        wave: WaveKind::Square,
                        notes_hz: vec![440.0, 554.37, 659.25],
                        step_sec: 0.05,
                        duty: 0.5,
                        note_decay: 4.0,
                        stereo_spread: 0.4,
                    },
                    amp_env: CurveSpec::Keyframes(vec![(0.0, 0.0), (0.2, 1.0), (1.0, 0.0)]),
                    filter: None,
                    fx: Vec::new(),
                },
                LayerSpec {
                    name: Some(String::from("noise")),
                    enabled: true,
                    offset_sec: 0.0,
                    duration: 0.15,
                    gain: 0.35,
                    pan: 0.0,
                    source: SourceSpec::Noise {
                        color: NoiseColor::Lfsr,
                        lfsr_rate_hz: 12_000.0,
                        lfsr_short: false,
                        stereo: true,
                    },
                    amp_env: CurveSpec::Percussive {
                        attack: 0.002,
                        decay_rate: 16.0,
                    },
                    filter: None,
                    fx: Vec::new(),
                },
            ],
            master_fx: vec![
                EffectSpec::Filter(FilterSpec {
                    mode: FilterMode::HighShelf,
                    cutoff: CurveSpec::Constant(3500.0),
                    q: 0.707,
                    gain_db: 2.0,
                }),
                EffectSpec::Bitcrush {
                    bits: 12,
                    downsample: 1,
                    mix: 0.2,
                },
                EffectSpec::Chorus {
                    rate_hz: 1.5,
                    depth_ms: 2.0,
                    mix: 0.25,
                },
                EffectSpec::Delay {
                    delay_sec: 0.09,
                    feedback: 0.3,
                    damp: 0.4,
                    mix: 0.2,
                    ping_pong: true,
                },
                EffectSpec::Reverb {
                    room_size: 0.5,
                    damp: 0.4,
                    pre_delay_ms: 6.0,
                    mix: 0.2,
                },
                EffectSpec::Compressor {
                    threshold_db: -12.0,
                    ratio: 3.0,
                    attack_ms: 2.0,
                    release_ms: 60.0,
                    makeup_db: 1.0,
                },
            ],
            normalize_target: 0.92,
            soft_limit: true,
        };

        let json_str = serde_json::to_string_pretty(&spec).unwrap();
        let from_json: SfxSpec = serde_json::from_str(&json_str).unwrap();
        assert_eq!(spec, from_json);

        let ron_str = spec.to_ron_pretty().unwrap();
        let from_ron = SfxSpec::from_ron(&ron_str).unwrap();
        assert_eq!(spec, from_ron);

        let rendered = render_spec(&from_ron).unwrap();
        assert_healthy_sfx(&rendered, "roundtrip_spec");

        for &kind in PresetKind::ALL {
            let p_spec = SfxSpec::from_preset(kind);
            let p_ron = p_spec.to_ron_pretty().unwrap();
            let p_back = SfxSpec::from_ron(&p_ron).unwrap();
            assert_eq!(p_spec, p_back);
        }
    }

    #[test]
    fn wav_bytes_have_valid_riff_header() {
        let rendered = render_preset(PresetKind::Coin, SfxStyle::Modern, 123).unwrap();
        let bytes = rendered.buffer.to_wav_bytes();
        assert!(bytes.len() > 44);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
        let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
        let sr = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
        let data_size = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        assert_eq!(channels, 2);
        assert_eq!(sr, DEFAULT_SAMPLE_RATE);
        assert_eq!(bits, 16);
        assert_eq!(data_size as usize, bytes.len() - 44);
        assert_eq!(data_size as usize, rendered.buffer.len() * 4);

        let tmp = std::env::temp_dir().join("flopr_sfx_wav_test");
        let _ = fs::remove_dir_all(&tmp);
        let wav_path = tmp.join("coin.wav");
        rendered.buffer.save_wav(&wav_path).unwrap();
        let disk_bytes = fs::read(&wav_path).unwrap();
        assert_eq!(bytes, disk_bytes);
        let _ = fs::remove_dir_all(&tmp);
    }
}
