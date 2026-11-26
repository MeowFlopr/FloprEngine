use crate::buffer::{AudioBuffer, Rng};
use crate::envelope::CurveSpec;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaveKind {
    #[default]
    Sine,
    Saw,
    Square,
    Triangle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoiseColor {
    #[default]
    White,
    Pink,
    Brown,
    Lfsr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModalMaterial {
    #[default]
    Metal,
    Wood,
    Stone,
    Glass,
    Coin,
    Bell,
    Drum,
}

fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 || dt >= 0.5 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

fn poly_blamp(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 || dt >= 0.5 {
        return 0.0;
    }
    if t < dt {
        let u = 1.0 - t / dt;
        dt * u * u * u / 6.0
    } else if t > 1.0 - dt {
        let u = 1.0 - (1.0 - t) / dt;
        dt * u * u * u / 6.0
    } else {
        0.0
    }
}

fn eval_wave_sample(wave: WaveKind, phase: f32, dt: f32, duty: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    match wave {
        WaveKind::Sine => (TAU * p).sin(),
        WaveKind::Saw => (2.0 * p - 1.0) - poly_blep(p, dt),
        WaveKind::Square => {
            let d = duty.clamp(0.05, 0.95);
            let raw = if p < d { 1.0 } else { -1.0 };
            let p2 = (p + 1.0 - d).rem_euclid(1.0);
            raw + poly_blep(p, dt) - poly_blep(p2, dt)
        }
        WaveKind::Triangle => {
            let raw = 4.0 * (p - 0.5).abs() - 1.0;
            let p2 = (p + 0.5).rem_euclid(1.0);
            raw - 8.0 * poly_blamp(p, dt) + 8.0 * poly_blamp(p2, dt)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_osc(
    wave: WaveKind,
    freq: &CurveSpec,
    duty: &CurveSpec,
    voices: u32,
    detune_cents: f32,
    stereo_spread: f32,
    sub_gain: f32,
    duration: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.001) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    let voice_count = voices.clamp(1, 7) as usize;
    let dt_sec = 1.0 / sample_rate as f32;
    let norm = 1.0 / (voice_count as f32).sqrt();
    let spread = stereo_spread.clamp(0.0, 1.0);

    let mut phases = Vec::with_capacity(voice_count);
    let mut detune_mults = Vec::with_capacity(voice_count);
    let mut l_gains = Vec::with_capacity(voice_count);
    let mut r_gains = Vec::with_capacity(voice_count);

    for v in 0..voice_count {
        let pos = if voice_count == 1 {
            0.0
        } else {
            (v as f32 / (voice_count - 1) as f32) * 2.0 - 1.0
        };
        let cents = pos * detune_cents;
        detune_mults.push((2.0_f32).powf(cents / 1200.0));
        let pan = pos * spread;
        let lg = ((1.0 - pan) * 0.5).sqrt() * std::f32::consts::SQRT_2 * norm;
        let rg = ((1.0 + pan) * 0.5).sqrt() * std::f32::consts::SQRT_2 * norm;
        l_gains.push(if voice_count == 1 && spread == 0.0 { norm } else { lg });
        r_gains.push(if voice_count == 1 && spread == 0.0 { norm } else { rg });
        phases.push(if v == 0 { 0.0 } else { rng.next_f32() });
    }

    let mut sub_phase = 0.0_f32;
    let nyquist = sample_rate as f32 * 0.48;

    for i in 0..num_samples {
        let t = i as f32 * dt_sec;
        let f_base = freq.eval(t, duration).clamp(15.0, nyquist);
        let d_val = duty.eval(t, duration);

        let mut acc_l = 0.0_f32;
        let mut acc_r = 0.0_f32;
        for v in 0..voice_count {
            let fv = (f_base * detune_mults[v]).clamp(15.0, nyquist);
            let p_inc = fv * dt_sec;
            let s = eval_wave_sample(wave, phases[v], p_inc, d_val);
            acc_l += s * l_gains[v];
            acc_r += s * r_gains[v];
            phases[v] = (phases[v] + p_inc).rem_euclid(1.0);
        }

        if sub_gain.abs() > 1e-5 {
            let sub_f = (f_base * 0.5).clamp(15.0, nyquist);
            let sub_s = (TAU * sub_phase).sin() * sub_gain;
            acc_l += sub_s;
            acc_r += sub_s;
            sub_phase = (sub_phase + sub_f * dt_sec).rem_euclid(1.0);
        }

        buf.left[i] = acc_l;
        buf.right[i] = acc_r;
    }

    buf
}

fn fill_noise_channel(
    out: &mut [f32],
    color: NoiseColor,
    lfsr_rate_hz: f32,
    lfsr_short: bool,
    sample_rate: u32,
    rng: &mut Rng,
) {
    let n = out.len();
    match color {
        NoiseColor::White => {
            for s in out.iter_mut() {
                *s = rng.next_signed();
            }
        }
        NoiseColor::Pink => {
            let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
                (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
            for s in out.iter_mut() {
                let w = rng.next_signed();
                b0 = 0.99886 * b0 + w * 0.0555179;
                b1 = 0.99332 * b1 + w * 0.0750759;
                b2 = 0.96900 * b2 + w * 0.153_852;
                b3 = 0.86650 * b3 + w * 0.3104856;
                b4 = 0.55000 * b4 + w * 0.5329522;
                b5 = -0.7616 * b5 - w * 0.0168980;
                let pink = b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362;
                b6 = w * 0.115926;
                *s = (pink * 0.13).clamp(-1.0, 1.0);
            }
        }
        NoiseColor::Brown => {
            let mut last = 0.0_f32;
            let mut dc_x1 = 0.0_f32;
            let mut dc_y1 = 0.0_f32;
            for s in out.iter_mut() {
                let w = rng.next_signed();
                last = (last + 0.03 * w) * 0.992;
                let raw = (last * 3.8).clamp(-1.5, 1.5);
                let y = raw - dc_x1 + 0.996 * dc_y1;
                dc_x1 = raw;
                dc_y1 = y;
                *s = y.clamp(-1.0, 1.0);
            }
        }
        NoiseColor::Lfsr => {
            let mut reg: u16 = ((rng.next_u64() & 0x7FFE) as u16) | 1;
            let tap = if lfsr_short { 6 } else { 1 };
            let rate = lfsr_rate_hz.clamp(100.0, sample_rate as f32);
            let step = rate / sample_rate as f32;
            let mut accum = 0.0_f32;
            let mut hold = if (reg & 1) != 0 { 1.0 } else { -1.0 };
            for sample in out.iter_mut().take(n) {
                accum += step;
                while accum >= 1.0 {
                    accum -= 1.0;
                    let bit = (reg ^ (reg >> tap)) & 1;
                    reg = (reg >> 1) | (bit << 14);
                    if reg == 0 {
                        reg = 1;
                    }
                    hold = if (reg & 1) != 0 { 0.85 } else { -0.85 };
                }
                *sample = hold;
            }
        }
    }
}

pub fn render_noise(
    color: NoiseColor,
    lfsr_rate_hz: f32,
    lfsr_short: bool,
    stereo: bool,
    duration: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.001) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    fill_noise_channel(&mut buf.left, color, lfsr_rate_hz, lfsr_short, sample_rate, rng);
    if stereo {
        let mut right_rng = rng.fork(0xA5A5_1234);
        fill_noise_channel(
            &mut buf.right,
            color,
            lfsr_rate_hz,
            lfsr_short,
            sample_rate,
            &mut right_rng,
        );
    } else {
        buf.right.copy_from_slice(&buf.left);
    }
    buf
}

#[allow(clippy::too_many_arguments)]
pub fn render_fm(
    carrier_freq: &CurveSpec,
    mod_ratio: f32,
    mod_index: &CurveSpec,
    feedback: f32,
    stereo_detune_cents: f32,
    duration: f32,
    sample_rate: u32,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.001) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    let dt = 1.0 / sample_rate as f32;
    let nyquist = sample_rate as f32 * 0.48;
    let fb = feedback.clamp(-1.5, 1.5);
    let half_detune = stereo_detune_cents * 0.5;
    let l_mult = (2.0_f32).powf(-half_detune / 1200.0);
    let r_mult = (2.0_f32).powf(half_detune / 1200.0);
    let stereo = stereo_detune_cents.abs() > 0.05;

    let mut c_ph_l = 0.0_f32;
    let mut m_ph_l = 0.0_f32;
    let mut m_prev_l = 0.0_f32;

    let mut c_ph_r = 0.0_f32;
    let mut m_ph_r = 0.0_f32;
    let mut m_prev_r = 0.0_f32;

    for i in 0..num_samples {
        let t = i as f32 * dt;
        let c_f = carrier_freq.eval(t, duration).clamp(15.0, nyquist);
        let idx = mod_index.eval(t, duration).max(0.0);

        let cf_l = (c_f * l_mult).clamp(15.0, nyquist);
        let mf_l = (cf_l * mod_ratio).clamp(1.0, nyquist);
        let m_out_l = (m_ph_l + fb * m_prev_l).sin();
        m_prev_l = m_out_l;
        buf.left[i] = (c_ph_l + idx * m_out_l).sin();
        c_ph_l = (c_ph_l + TAU * cf_l * dt).rem_euclid(TAU);
        m_ph_l = (m_ph_l + TAU * mf_l * dt).rem_euclid(TAU);

        if stereo {
            let cf_r = (c_f * r_mult).clamp(15.0, nyquist);
            let mf_r = (cf_r * mod_ratio).clamp(1.0, nyquist);
            let m_out_r = (m_ph_r + fb * m_prev_r).sin();
            m_prev_r = m_out_r;
            buf.right[i] = (c_ph_r + idx * m_out_r).sin();
            c_ph_r = (c_ph_r + TAU * cf_r * dt).rem_euclid(TAU);
            m_ph_r = (m_ph_r + TAU * mf_r * dt).rem_euclid(TAU);
        } else {
            buf.right[i] = buf.left[i];
        }
    }

    buf
}

fn modal_table(material: ModalMaterial) -> &'static [(f32, f32, f32)] {
    match material {
        ModalMaterial::Metal => &[
            (1.00, 1.00, 1.00),
            (1.58, 0.72, 0.78),
            (2.13, 0.58, 0.62),
            (2.76, 0.45, 0.48),
            (3.41, 0.34, 0.36),
            (4.19, 0.25, 0.28),
            (5.12, 0.18, 0.20),
            (6.27, 0.12, 0.14),
        ],
        ModalMaterial::Coin => &[
            (1.00, 1.00, 1.00),
            (2.01, 0.65, 0.82),
            (2.76, 0.48, 0.65),
            (3.98, 0.34, 0.46),
            (5.40, 0.22, 0.30),
            (6.82, 0.14, 0.20),
        ],
        ModalMaterial::Bell => &[
            (1.00, 1.00, 1.00),
            (2.00, 0.75, 0.90),
            (2.40, 0.55, 0.75),
            (3.00, 0.45, 0.62),
            (4.00, 0.32, 0.48),
            (5.43, 0.22, 0.32),
            (6.80, 0.15, 0.22),
        ],
        ModalMaterial::Wood => &[
            (1.00, 1.00, 1.00),
            (2.76, 0.55, 0.42),
            (5.40, 0.30, 0.20),
            (8.93, 0.16, 0.10),
        ],
        ModalMaterial::Stone => &[
            (1.00, 1.00, 1.00),
            (1.47, 0.80, 0.65),
            (2.09, 0.62, 0.45),
            (2.56, 0.46, 0.32),
            (3.18, 0.30, 0.22),
            (4.05, 0.20, 0.15),
        ],
        ModalMaterial::Glass => &[
            (1.00, 1.00, 1.00),
            (2.32, 0.74, 0.88),
            (3.85, 0.52, 0.72),
            (5.44, 0.36, 0.55),
            (7.12, 0.22, 0.38),
            (9.01, 0.14, 0.25),
        ],
        ModalMaterial::Drum => &[
            (1.00, 1.00, 1.00),
            (1.59, 0.68, 0.62),
            (2.14, 0.48, 0.45),
            (2.30, 0.36, 0.36),
            (2.65, 0.24, 0.26),
            (2.92, 0.16, 0.20),
        ],
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_modal(
    material: ModalMaterial,
    base_freq: f32,
    decay: f32,
    damping: f32,
    brightness: f32,
    exciter_ms: f32,
    duration: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.005) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    let sr = sample_rate as f32;
    let nyquist = sr * 0.45;
    let exc_samples = ((exciter_ms.clamp(0.5, 30.0) * 0.001 * sr).round() as usize).clamp(4, num_samples);

    let mut exciter = vec![0.0_f32; num_samples];
    for (i, item) in exciter.iter_mut().enumerate().take(exc_samples) {
        let env = (PI * i as f32 / exc_samples as f32).sin();
        let impulse = if i < exc_samples / 2 { 0.65 } else { 0.0 };
        *item = (impulse + 0.55 * rng.next_signed()) * env;
    }

    let table = modal_table(material);
    let base_decay = decay.clamp(0.015, 5.0);
    let bright = brightness.clamp(0.05, 2.0);
    let damp_factor = damping.clamp(0.0, 1.0);

    for (m_idx, &(ratio, rel_amp, rel_decay)) in table.iter().enumerate() {
        let jitter = 1.0 + rng.next_signed() * 0.004;
        let freq = base_freq * ratio * jitter;
        if freq >= nyquist || freq < 20.0 {
            continue;
        }
        let high_scale = (1.0 / ratio).powf(1.0 - bright * 0.65);
        let amp = rel_amp * high_scale;
        let mode_decay = (base_decay * rel_decay * (1.0 - damp_factor * 0.5 * (1.0 - 1.0 / ratio))).max(0.008);
        let r = (-1.0 / (mode_decay * sr)).exp().clamp(0.0, 0.9998);
        let w = TAU * freq / sr;
        let a1 = 2.0 * r * w.cos();
        let a2 = r * r;
        let in_gain = (1.0 - r) * amp * 2.5;

        let pan: f32 = if m_idx == 0 {
            0.0
        } else if m_idx % 2 == 1 {
            -0.25
        } else {
            0.25
        };
        let lg = ((1.0 - pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;
        let rg = ((1.0 + pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;

        let mut y1 = 0.0_f32;
        let mut y2 = 0.0_f32;
        for (i, &exc) in exciter.iter().enumerate().take(num_samples) {
            let y = exc * in_gain + a1 * y1 - a2 * y2;
            y2 = y1;
            y1 = y;
            buf.left[i] += y * lg;
            buf.right[i] += y * rg;
        }
    }

    let peak = buf.peak();
    if peak > 1e-5 {
        let inv = 0.85 / peak;
        for i in 0..num_samples {
            buf.left[i] *= inv;
            buf.right[i] *= inv;
        }
    }
    buf
}

#[allow(clippy::too_many_arguments)]
pub fn render_pluck(
    freq: f32,
    decay: f32,
    damping: f32,
    pick_position: f32,
    brightness: f32,
    duration: f32,
    sample_rate: u32,
    rng: &mut Rng,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.005) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    let sr = sample_rate as f32;
    let f = freq.clamp(40.0, 6000.0);
    let delay_len = ((sr / f).round() as usize).clamp(4, 2048);

    let mut line = vec![0.0_f32; delay_len];
    let mut lp = 0.0_f32;
    let lp_coeff = brightness.clamp(0.05, 0.99);
    for slot in &mut line {
        let w = rng.next_signed();
        lp = lp + lp_coeff * (w - lp);
        *slot = lp;
    }

    let pick_delay = ((delay_len as f32 * pick_position.clamp(0.05, 0.95)).round() as usize)
        .clamp(1, delay_len - 1);
    let orig = line.clone();
    for (i, slot) in line.iter_mut().enumerate().take(delay_len) {
        let j = (i + delay_len - pick_delay) % delay_len;
        *slot -= orig[j] * 0.55;
    }

    let loop_decay = decay.clamp(0.85, 0.9995);
    let damp = damping.clamp(0.02, 0.92);
    let mut idx = 0_usize;
    let mut prev = line[delay_len - 1];

    let haas = ((0.0004 * sr).round() as usize).max(1);
    for i in 0..num_samples {
        let cur = line[idx];
        buf.left[i] = cur;
        let r_idx = i.saturating_sub(haas);
        buf.right[i] = if i >= haas { buf.left[r_idx] } else { cur * 0.7 };

        let filtered = (1.0 - damp) * cur + damp * prev;
        prev = cur;
        line[idx] = filtered * loop_decay;
        idx = (idx + 1) % delay_len;
    }

    let peak = buf.peak();
    if peak > 1e-5 {
        let inv = 0.85 / peak;
        for i in 0..num_samples {
            buf.left[i] *= inv;
            buf.right[i] *= inv;
        }
    }
    buf
}

#[allow(clippy::too_many_arguments)]
pub fn render_arpeggio(
    wave: WaveKind,
    notes_hz: &[f32],
    step_sec: f32,
    duty: f32,
    note_decay: f32,
    stereo_spread: f32,
    duration: f32,
    sample_rate: u32,
) -> AudioBuffer {
    let num_samples = ((duration.max(0.005) * sample_rate as f32).round() as usize).max(1);
    let mut buf = AudioBuffer::silence(num_samples, sample_rate);
    if notes_hz.is_empty() {
        return buf;
    }
    let sr = sample_rate as f32;
    let dt = 1.0 / sr;
    let step_samples = ((step_sec.max(0.01) * sr).round() as usize).max(1);
    let atk_samples = ((0.002 * sr).round() as usize).clamp(1, step_samples / 2 + 1);
    let nyquist = sr * 0.48;
    let spread = stereo_spread.clamp(0.0, 1.0);

    let mut phase = 0.0_f32;
    let mut last_note_idx = usize::MAX;

    for i in 0..num_samples {
        let note_idx = (i / step_samples) % notes_hz.len();
        let pos_in_step = i % step_samples;
        if note_idx != last_note_idx {
            last_note_idx = note_idx;
        }
        let freq = notes_hz[note_idx].clamp(20.0, nyquist);
        let p_inc = freq * dt;
        let raw = eval_wave_sample(wave, phase, p_inc, duty);
        phase = (phase + p_inc).rem_euclid(1.0);

        let atk_env = if pos_in_step < atk_samples {
            let k = pos_in_step as f32 / atk_samples as f32;
            0.5 * (1.0 - (PI * k).cos())
        } else {
            1.0
        };
        let dec_env = if note_decay > 0.0 {
            (-note_decay * (pos_in_step as f32 * dt)).exp()
        } else {
            1.0
        };
        let pan: f32 = if notes_hz.len() > 1 {
            let norm = (note_idx as f32 / (notes_hz.len() - 1) as f32) * 2.0 - 1.0;
            norm * spread
        } else {
            0.0
        };
        let lg = ((1.0 - pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;
        let rg = ((1.0 + pan) * 0.5).sqrt() * std::f32::consts::SQRT_2;
        let s = raw * atk_env * dec_env;
        buf.left[i] = s * lg;
        buf.right[i] = s * rg;
    }

    buf
}
