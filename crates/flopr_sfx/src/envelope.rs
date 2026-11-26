use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveSpec {
    Constant(f32),
    Linear {
        start: f32,
        end: f32,
    },
    Exp {
        start: f32,
        end: f32,
    },
    Pow {
        start: f32,
        end: f32,
        power: f32,
    },
    Adsr {
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
    },
    Percussive {
        attack: f32,
        decay_rate: f32,
    },
    Keyframes(Vec<(f32, f32)>),
}

impl CurveSpec {
    pub fn eval(&self, t_sec: f32, duration: f32) -> f32 {
        let dur = duration.max(1e-5);
        let t_clamped = t_sec.clamp(0.0, dur);
        let u = (t_clamped / dur).clamp(0.0, 1.0);

        match self {
            Self::Constant(v) => *v,
            Self::Linear { start, end } => start + (end - start) * u,
            Self::Exp { start, end } => {
                let s = start.max(1e-4);
                let e = end.max(1e-4);
                (s.ln() + (e.ln() - s.ln()) * u).exp()
            }
            Self::Pow { start, end, power } => {
                let p = power.max(0.05);
                start + (end - start) * u.powf(p)
            }
            Self::Adsr {
                attack,
                decay,
                sustain,
                release,
            } => {
                let mut a = attack.max(0.0005);
                let mut d = decay.max(0.0005);
                let mut r = release.max(0.001);
                let s_lvl = sustain.clamp(0.0, 1.0);
                let sum = a + d + r;
                if sum > dur && sum > 0.0 {
                    let scale = dur / sum;
                    a *= scale;
                    d *= scale;
                    r *= scale;
                }
                let sustain_end = (dur - r).max(a + d);

                if t_clamped < a {
                    let k = (t_clamped / a).clamp(0.0, 1.0);
                    k * k * (3.0 - 2.0 * k)
                } else if t_clamped < a + d {
                    let k = ((t_clamped - a) / d).clamp(0.0, 1.0);
                    s_lvl + (1.0 - s_lvl) * (1.0 - k).powf(2.0)
                } else if t_clamped < sustain_end {
                    s_lvl
                } else {
                    let k = ((t_clamped - sustain_end) / r.max(1e-5)).clamp(0.0, 1.0);
                    s_lvl * (1.0 - k).powf(2.2)
                }
            }
            Self::Percussive { attack, decay_rate } => {
                let atk = attack.clamp(0.0005, dur * 0.5);
                let base = if t_clamped < atk {
                    let k = (t_clamped / atk).clamp(0.0, 1.0);
                    0.5 * (1.0 - (PI * k).cos())
                } else {
                    (-decay_rate.max(0.0) * (t_clamped - atk)).exp()
                };
                let tail_fade = (0.003_f32).min(dur * 0.2);
                if tail_fade > 0.0 && t_clamped > dur - tail_fade {
                    let k = ((dur - t_clamped) / tail_fade).clamp(0.0, 1.0);
                    base * 0.5 * (1.0 - (PI * k).cos())
                } else {
                    base
                }
            }
            Self::Keyframes(points) => {
                if points.is_empty() {
                    return 0.0;
                }
                if points.len() == 1 {
                    return points[0].1;
                }
                let mut sorted = points.clone();
                sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
                if u <= sorted[0].0 {
                    return sorted[0].1;
                }
                for pair in sorted.windows(2) {
                    let (t0, v0) = pair[0];
                    let (t1, v1) = pair[1];
                    if u <= t1 {
                        let span = (t1 - t0).max(1e-6);
                        let alpha = ((u - t0) / span).clamp(0.0, 1.0);
                        return v0 + (v1 - v0) * alpha;
                    }
                }
                sorted.last().map(|p| p.1).unwrap_or(0.0)
            }
        }
    }

    pub fn sample(&self, num_samples: usize, sample_rate: u32) -> Vec<f32> {
        let dur = if sample_rate == 0 {
            0.0
        } else {
            num_samples as f32 / sample_rate as f32
        };
        let mut out = Vec::with_capacity(num_samples);
        let dt = 1.0 / sample_rate.max(1) as f32;
        for i in 0..num_samples {
            out.push(self.eval(i as f32 * dt, dur));
        }
        out
    }

    pub fn scale_values(&self, factor: f32) -> Self {
        match self {
            Self::Constant(v) => Self::Constant(v * factor),
            Self::Linear { start, end } => Self::Linear {
                start: start * factor,
                end: end * factor,
            },
            Self::Exp { start, end } => Self::Exp {
                start: start * factor,
                end: end * factor,
            },
            Self::Pow { start, end, power } => Self::Pow {
                start: start * factor,
                end: end * factor,
                power: *power,
            },
            Self::Adsr {
                attack,
                decay,
                sustain,
                release,
            } => Self::Adsr {
                attack: *attack,
                decay: *decay,
                sustain: *sustain,
                release: *release,
            },
            Self::Percussive { attack, decay_rate } => Self::Percussive {
                attack: *attack,
                decay_rate: *decay_rate,
            },
            Self::Keyframes(pts) => {
                Self::Keyframes(pts.iter().map(|(t, v)| (*t, v * factor)).collect())
            }
        }
    }
}
