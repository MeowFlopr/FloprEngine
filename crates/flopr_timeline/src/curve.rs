use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Interpolation {
    Step,
    #[default]
    Linear,
    CubicBezier {
        out_tangent: [f32; 2],
        in_tangent: [f32; 2],
    },
    Spring {
        stiffness: f32,
        damping: f32,
    },
    CatmullRom,
}

impl Interpolation {
    pub fn ease() -> Self {
        Self::CubicBezier {
            out_tangent: [0.25, 0.1],
            in_tangent: [0.25, 1.0],
        }
    }

    pub fn ease_in() -> Self {
        Self::CubicBezier {
            out_tangent: [0.42, 0.0],
            in_tangent: [1.0, 1.0],
        }
    }

    pub fn ease_out() -> Self {
        Self::CubicBezier {
            out_tangent: [0.0, 0.0],
            in_tangent: [0.58, 1.0],
        }
    }

    pub fn ease_in_out() -> Self {
        Self::CubicBezier {
            out_tangent: [0.42, 0.0],
            in_tangent: [0.58, 1.0],
        }
    }

    pub fn overshoot() -> Self {
        Self::CubicBezier {
            out_tangent: [0.34, 1.56],
            in_tangent: [0.64, 1.0],
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "step" | "hold" => Some(Self::Step),
            "linear" => Some(Self::Linear),
            "ease" => Some(Self::ease()),
            "ease_in" | "easein" => Some(Self::ease_in()),
            "ease_out" | "easeout" => Some(Self::ease_out()),
            "ease_in_out" | "easeinout" => Some(Self::ease_in_out()),
            "overshoot" | "back" => Some(Self::overshoot()),
            "spring" => Some(Self::Spring {
                stiffness: 140.0,
                damping: 14.0,
            }),
            "catmull_rom" | "catmull" | "spline" => Some(Self::CatmullRom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrackValue {
    Scalar(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Bool(bool),
    String(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    pub time: f32,
    pub value: T,
    #[serde(default)]
    pub interp: Interpolation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioBand {
    #[default]
    Full,
    Low,
    Mid,
    High,
}

impl AudioBand {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "low" | "bass" => Self::Low,
            "mid" | "mids" => Self::Mid,
            "high" | "treble" => Self::High,
            _ => Self::Full,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrackModifier {
    Wiggle {
        frequency: f32,
        amplitude: f32,
        #[serde(default)]
        seed: u64,
    },
    Oscillate {
        frequency: f32,
        amplitude: f32,
        #[serde(default)]
        phase: f32,
    },
    AudioReactive {
        #[serde(default)]
        clip_index: usize,
        #[serde(default)]
        band: AudioBand,
        #[serde(default = "default_one")]
        gain: f32,
        #[serde(default)]
        bias: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioEnvelope {
    pub bins_per_sec: f32,
    pub full: Vec<f32>,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
}

impl AudioEnvelope {
    pub fn sample(&self, time_sec: f32, band: AudioBand) -> f32 {
        let bins = match band {
            AudioBand::Full => &self.full,
            AudioBand::Low => &self.low,
            AudioBand::Mid => &self.mid,
            AudioBand::High => &self.high,
        };
        if bins.is_empty() || self.bins_per_sec <= 0.0 {
            return 0.0;
        }
        let pos = (time_sec.max(0.0) * self.bins_per_sec).min((bins.len() - 1) as f32);
        let i0 = pos.floor() as usize;
        let i1 = (i0 + 1).min(bins.len() - 1);
        let frac = pos - i0 as f32;
        bins[i0] + (bins[i1] - bins[i0]) * frac
    }
}

fn cubic_bezier_component(t: f32, p1: f32, p2: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
}

fn cubic_bezier_derivative(t: f32, p1: f32, p2: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * p1 + 6.0 * u * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
}

/// Evaluates CSS/AE-style normalized cubic Bezier timing curve `y(x)` where `x in [0, 1]`.
pub fn solve_cubic_bezier(x: f32, p1: [f32; 2], p2: [f32; 2]) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let x1 = p1[0].clamp(0.0, 1.0);
    let x2 = p2[0].clamp(0.0, 1.0);

    let mut t = x;
    for _ in 0..8 {
        let err = cubic_bezier_component(t, x1, x2) - x;
        if err.abs() < 1e-6 {
            return cubic_bezier_component(t, p1[1], p2[1]);
        }
        let d = cubic_bezier_derivative(t, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - err / d).clamp(0.0, 1.0);
    }

    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..16 {
        let mid = 0.5 * (lo + hi);
        let mx = cubic_bezier_component(mid, x1, x2);
        if (mx - x).abs() < 1e-6 {
            t = mid;
            break;
        }
        if mx < x {
            lo = mid;
        } else {
            hi = mid;
        }
        t = mid;
    }
    cubic_bezier_component(t, p1[1], p2[1])
}

/// Analytical unit-step response for a normalized damped spring over `u in [0, 1]`.
pub fn eval_spring(u: f32, stiffness: f32, damping: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    let k = stiffness.max(1.0);
    let c = damping.max(0.1);
    let omega0 = k.sqrt();
    let zeta = c / (2.0 * omega0);
    // Scale normalized segment time so standard stiffness=140 settles within the segment.
    let sim_t = u * 1.25;
    let raw = if zeta < 1.0 {
        let wd = omega0 * (1.0 - zeta * zeta).sqrt();
        let env = (-zeta * omega0 * sim_t).exp();
        1.0 - env * ((wd * sim_t).cos() + (zeta * omega0 / wd) * (wd * sim_t).sin())
    } else if (zeta - 1.0).abs() < 1e-4 {
        let env = (-omega0 * sim_t).exp();
        1.0 - env * (1.0 + omega0 * sim_t)
    } else {
        let gamma = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - gamma);
        let r2 = -omega0 * (zeta + gamma);
        1.0 - (r2 * (r1 * sim_t).exp() - r1 * (r2 * sim_t).exp()) / (r2 - r1)
    };
    let end_raw = if zeta < 1.0 {
        let wd = omega0 * (1.0 - zeta * zeta).sqrt();
        let env = (-zeta * omega0 * 1.25).exp();
        1.0 - env * ((wd * 1.25).cos() + (zeta * omega0 / wd) * (wd * 1.25).sin())
    } else {
        1.0
    };
    if end_raw.abs() > 1e-4 {
        raw / end_raw
    } else {
        raw
    }
}

pub fn eval_segment_weight(u: f32, interp: Interpolation) -> f32 {
    match interp {
        Interpolation::Step => {
            if u >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        Interpolation::Linear | Interpolation::CatmullRom => u.clamp(0.0, 1.0),
        Interpolation::CubicBezier {
            out_tangent,
            in_tangent,
        } => solve_cubic_bezier(u, out_tangent, in_tangent),
        Interpolation::Spring { stiffness, damping } => eval_spring(u, stiffness, damping),
    }
}

fn catmull_rom_scalar(p0: f32, p1: f32, p2: f32, p3: f32, u: f32) -> f32 {
    let u2 = u * u;
    let u3 = u2 * u;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * u
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * u3)
}

fn find_segment<T>(keys: &[Keyframe<T>], t: f32) -> (usize, f32) {
    debug_assert!(keys.len() >= 2);
    let idx = keys.partition_point(|k| k.time <= t);
    if idx == 0 {
        return (0, 0.0);
    }
    if idx >= keys.len() {
        return (keys.len() - 2, 1.0);
    }
    let i = idx - 1;
    let span = keys[i + 1].time - keys[i].time;
    let u = if span.abs() < 1e-6 {
        1.0
    } else {
        ((t - keys[i].time) / span).clamp(0.0, 1.0)
    };
    (i, u)
}

pub fn sample_scalar_keyframes(keys: &[Keyframe<f32>], t: f32) -> Option<f32> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 || t <= keys[0].time {
        return Some(keys[0].value);
    }
    if t >= keys[keys.len() - 1].time {
        return Some(keys[keys.len() - 1].value);
    }
    let (i, u) = find_segment(keys, t);
    if matches!(keys[i].interp, Interpolation::CatmullRom) {
        let p0 = keys[i.saturating_sub(1)].value;
        let p1 = keys[i].value;
        let p2 = keys[i + 1].value;
        let p3 = keys[(i + 2).min(keys.len() - 1)].value;
        return Some(catmull_rom_scalar(p0, p1, p2, p3, u));
    }
    let w = eval_segment_weight(u, keys[i].interp);
    Some(keys[i].value + (keys[i + 1].value - keys[i].value) * w)
}

pub fn sample_vec3_keyframes(keys: &[Keyframe<[f32; 3]>], t: f32) -> Option<[f32; 3]> {
    if keys.is_empty() {
        return None;
    }
    if keys.len() == 1 || t <= keys[0].time {
        return Some(keys[0].value);
    }
    if t >= keys[keys.len() - 1].time {
        return Some(keys[keys.len() - 1].value);
    }
    let (i, u) = find_segment(keys, t);
    if matches!(keys[i].interp, Interpolation::CatmullRom) {
        let p0 = keys[i.saturating_sub(1)].value;
        let p1 = keys[i].value;
        let p2 = keys[i + 1].value;
        let p3 = keys[(i + 2).min(keys.len() - 1)].value;
        return Some([
            catmull_rom_scalar(p0[0], p1[0], p2[0], p3[0], u),
            catmull_rom_scalar(p0[1], p1[1], p2[1], p3[1], u),
            catmull_rom_scalar(p0[2], p1[2], p2[2], p3[2], u),
        ]);
    }
    let w = eval_segment_weight(u, keys[i].interp);
    let a = keys[i].value;
    let b = keys[i + 1].value;
    Some([
        a[0] + (b[0] - a[0]) * w,
        a[1] + (b[1] - a[1]) * w,
        a[2] + (b[2] - a[2]) * w,
    ])
}

fn value_noise_1d(x: f32, seed: u64) -> f32 {
    let i0 = x.floor() as i64;
    let f = x - x.floor();
    let s = f * f * (3.0 - 2.0 * f);
    let hash = |n: i64| -> f32 {
        let mut h = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed;
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
        ((h as u32) as f32 / (u32::MAX as f32)) * 2.0 - 1.0
    };
    let a = hash(i0);
    let b = hash(i0 + 1);
    a + (b - a) * s
}

fn eval_modifier_scalar(modif: &TrackModifier, t: f32, seed_offset: u64, envelopes: &[AudioEnvelope]) -> f32 {
    match modif {
        TrackModifier::Wiggle {
            frequency,
            amplitude,
            seed,
        } => {
            let phase = t * (*frequency).max(0.0);
            let n = value_noise_1d(phase, seed ^ seed_offset)
                + 0.5 * value_noise_1d(phase * 2.03 + 7.1, (seed ^ seed_offset).wrapping_add(17));
            (n / 1.5) * *amplitude
        }
        TrackModifier::Oscillate {
            frequency,
            amplitude,
            phase,
        } => (t * *frequency * TAU + *phase + seed_offset as f32 * 1.13).sin() * *amplitude,
        TrackModifier::AudioReactive {
            clip_index,
            band,
            gain,
            bias,
        } => envelopes
            .get(*clip_index)
            .map(|env| env.sample(t, *band) * *gain + *bias)
            .unwrap_or(*bias),
    }
}

pub fn sample_track_value(
    keys: &[Keyframe<TrackValue>],
    t: f32,
    modifiers: &[TrackModifier],
    envelopes: &[AudioEnvelope],
) -> Option<TrackValue> {
    if keys.is_empty() {
        return None;
    }
    let base = if keys.len() == 1 || t <= keys[0].time {
        keys[0].value.clone()
    } else if t >= keys[keys.len() - 1].time {
        keys[keys.len() - 1].value.clone()
    } else {
        let (i, u) = find_segment(keys, t);
        let interp = keys[i].interp;
        let w = eval_segment_weight(u, interp);
        match (&keys[i].value, &keys[i + 1].value) {
            (TrackValue::Scalar(a), TrackValue::Scalar(b)) => {
                if matches!(interp, Interpolation::CatmullRom) {
                    let p0 = match keys[i.saturating_sub(1)].value {
                        TrackValue::Scalar(v) => v,
                        _ => *a,
                    };
                    let p3 = match keys[(i + 2).min(keys.len() - 1)].value {
                        TrackValue::Scalar(v) => v,
                        _ => *b,
                    };
                    TrackValue::Scalar(catmull_rom_scalar(p0, *a, *b, p3, u))
                } else {
                    TrackValue::Scalar(*a + (*b - *a) * w)
                }
            }
            (TrackValue::Vec2(a), TrackValue::Vec2(b)) => {
                TrackValue::Vec2([a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w])
            }
            (TrackValue::Vec3(a), TrackValue::Vec3(b)) => {
                if matches!(interp, Interpolation::CatmullRom) {
                    let p0 = match keys[i.saturating_sub(1)].value {
                        TrackValue::Vec3(v) => v,
                        _ => *a,
                    };
                    let p3 = match keys[(i + 2).min(keys.len() - 1)].value {
                        TrackValue::Vec3(v) => v,
                        _ => *b,
                    };
                    TrackValue::Vec3([
                        catmull_rom_scalar(p0[0], a[0], b[0], p3[0], u),
                        catmull_rom_scalar(p0[1], a[1], b[1], p3[1], u),
                        catmull_rom_scalar(p0[2], a[2], b[2], p3[2], u),
                    ])
                } else {
                    TrackValue::Vec3([
                        a[0] + (b[0] - a[0]) * w,
                        a[1] + (b[1] - a[1]) * w,
                        a[2] + (b[2] - a[2]) * w,
                    ])
                }
            }
            (TrackValue::Color(a), TrackValue::Color(b)) => TrackValue::Color([
                a[0] + (b[0] - a[0]) * w,
                a[1] + (b[1] - a[1]) * w,
                a[2] + (b[2] - a[2]) * w,
                a[3] + (b[3] - a[3]) * w,
            ]),
            (a, b) => {
                if u >= 1.0 {
                    b.clone()
                } else {
                    a.clone()
                }
            }
        }
    };

    if modifiers.is_empty() {
        return Some(base);
    }
    let out = match base {
        TrackValue::Scalar(mut v) => {
            for m in modifiers {
                v += eval_modifier_scalar(m, t, 1, envelopes);
            }
            TrackValue::Scalar(v)
        }
        TrackValue::Vec2(mut v) => {
            for m in modifiers {
                v[0] += eval_modifier_scalar(m, t, 11, envelopes);
                v[1] += eval_modifier_scalar(m, t, 23, envelopes);
            }
            TrackValue::Vec2(v)
        }
        TrackValue::Vec3(mut v) => {
            for m in modifiers {
                v[0] += eval_modifier_scalar(m, t, 11, envelopes);
                v[1] += eval_modifier_scalar(m, t, 23, envelopes);
                v[2] += eval_modifier_scalar(m, t, 37, envelopes);
            }
            TrackValue::Vec3(v)
        }
        TrackValue::Color(mut v) => {
            for m in modifiers {
                let d = eval_modifier_scalar(m, t, 5, envelopes);
                v[0] = (v[0] + d).clamp(0.0, 1.0);
                v[1] = (v[1] + d).clamp(0.0, 1.0);
                v[2] = (v[2] + d).clamp(0.0, 1.0);
            }
            TrackValue::Color(v)
        }
        other => other,
    };
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_spring_and_catmull_curves_behave_smoothly() {
        assert!((solve_cubic_bezier(0.0, [0.25, 0.1], [0.25, 1.0]) - 0.0).abs() < 1e-5);
        assert!((solve_cubic_bezier(1.0, [0.25, 0.1], [0.25, 1.0]) - 1.0).abs() < 1e-5);
        let mid = solve_cubic_bezier(0.5, [0.42, 0.0], [0.58, 1.0]);
        assert!((mid - 0.5).abs() < 0.05);

        let over = Interpolation::overshoot();
        let w_over = eval_segment_weight(0.6, over);
        assert!(w_over > 1.0, "overshoot bezier should exceed 1.0: {w_over}");

        let sp = eval_spring(0.5, 140.0, 8.0);
        assert!(sp > 0.0);
        assert!((eval_spring(1.0, 140.0, 14.0) - 1.0).abs() < 1e-4);

        let keys = vec![
            Keyframe {
                time: 0.0,
                value: [0.0, 0.0, 0.0],
                interp: Interpolation::CatmullRom,
            },
            Keyframe {
                time: 1.0,
                value: [2.0, 4.0, 0.0],
                interp: Interpolation::CatmullRom,
            },
            Keyframe {
                time: 2.0,
                value: [4.0, 0.0, 2.0],
                interp: Interpolation::CatmullRom,
            },
        ];
        let at_1 = sample_vec3_keyframes(&keys, 1.0).unwrap();
        assert!((at_1[0] - 2.0).abs() < 1e-4 && (at_1[1] - 4.0).abs() < 1e-4);
    }

    #[test]
    fn audio_reactive_modifier_reads_interpolated_envelope() {
        let env = AudioEnvelope {
            bins_per_sec: 10.0,
            full: vec![0.0, 1.0, 0.0],
            low: vec![0.0, 0.5, 0.0],
            mid: vec![0.0; 3],
            high: vec![0.0; 3],
        };
        let keys = vec![Keyframe {
            time: 0.0,
            value: TrackValue::Scalar(1.0),
            interp: Interpolation::Linear,
        }];
        let mods = vec![TrackModifier::AudioReactive {
            clip_index: 0,
            band: AudioBand::Full,
            gain: 2.5,
            bias: 0.0,
        }];
        let val = sample_track_value(&keys, 0.1, &mods, &[env]).unwrap();
        match val {
            TrackValue::Scalar(s) => assert!((s - 3.5).abs() < 1e-4, "got {s}"),
            _ => panic!("expected scalar"),
        }
    }
}
