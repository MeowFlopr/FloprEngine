use crate::buffer::AudioBuffer;
use crate::envelope::CurveSpec;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    #[default]
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
    LowShelf,
    HighShelf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DistortionMode {
    #[default]
    Tanh,
    SoftClip,
    HardClip,
    Fold,
    Asymmetric,
}

fn svf_process_channel(
    samples: &mut [f32],
    mode: FilterMode,
    cutoff: &CurveSpec,
    q: f32,
    gain_db: f32,
    sample_rate: u32,
) {
    let n = samples.len();
    if n == 0 {
        return;
    }
    let sr = sample_rate as f32;
    let dur = n as f32 / sr;
    let dt = 1.0 / sr;
    let nyquist = sr * 0.45;
    let q_clamped = q.clamp(0.4, 12.0);
    let k = 1.0 / q_clamped;
    let amp = 10.0_f32.powf(gain_db.clamp(-24.0, 24.0) / 40.0);
    let amp_sqrt = amp.sqrt();

    let mut ic1eq = 0.0_f32;
    let mut ic2eq = 0.0_f32;

    for (i, sample) in samples.iter_mut().enumerate() {
        let fc = cutoff.eval(i as f32 * dt, dur).clamp(20.0, nyquist);
        let base_g = (PI * fc / sr).tan();
        let g = match mode {
            FilterMode::LowShelf => base_g / amp_sqrt,
            FilterMode::HighShelf => base_g * amp_sqrt,
            _ => base_g,
        };
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let v0 = *sample;
        let v3 = v0 - ic2eq;
        let v1 = a1 * ic1eq + a2 * v3;
        let v2 = ic2eq + a2 * ic1eq + a3 * v3;
        ic1eq = 2.0 * v1 - ic1eq;
        ic2eq = 2.0 * v2 - ic2eq;

        *sample = match mode {
            FilterMode::Lowpass => v2,
            FilterMode::Bandpass => v1,
            FilterMode::Highpass => v0 - k * v1 - v2,
            FilterMode::Notch => v0 - k * v1,
            FilterMode::LowShelf => v0 + k * (amp - 1.0) * v1 + (amp * amp - 1.0) * v2,
            FilterMode::HighShelf => {
                amp * amp * v0 + k * (1.0 - amp) * amp * v1 + (1.0 - amp * amp) * v2
            }
        };
    }
}

pub fn apply_svf(
    buf: &mut AudioBuffer,
    mode: FilterMode,
    cutoff: &CurveSpec,
    q: f32,
    gain_db: f32,
) {
    let sr = buf.sample_rate;
    svf_process_channel(&mut buf.left, mode, cutoff, q, gain_db, sr);
    svf_process_channel(&mut buf.right, mode, cutoff, q, gain_db, sr);
}

fn dc_block_channel(samples: &mut [f32]) {
    let mut x1 = 0.0_f32;
    let mut y1 = 0.0_f32;
    for s in samples.iter_mut() {
        let x0 = *s;
        let y0 = x0 - x1 + 0.997 * y1;
        x1 = x0;
        y1 = y0;
        *s = y0;
    }
}

pub fn apply_dc_blocker(buf: &mut AudioBuffer) {
    dc_block_channel(&mut buf.left);
    dc_block_channel(&mut buf.right);
}

pub fn apply_distortion(buf: &mut AudioBuffer, mode: DistortionMode, drive: f32, mix: f32) {
    let d = drive.clamp(0.1, 24.0);
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-5 {
        return;
    }
    let tanh_norm = d.tanh().max(0.1);
    let asym_bias = 0.25_f32;
    let asym_offset = asym_bias.tanh();

    for ch in [&mut buf.left, &mut buf.right] {
        for s in ch.iter_mut() {
            let dry = *s;
            let wet = match mode {
                DistortionMode::Tanh => (dry * d).tanh() / tanh_norm,
                DistortionMode::SoftClip => (2.0 / PI) * (dry * d).atan(),
                DistortionMode::HardClip => (dry * d).clamp(-1.0, 1.0),
                DistortionMode::Fold => {
                    let v = dry * d;
                    4.0 * ((v * 0.25 + 0.25).rem_euclid(1.0) - 0.5).abs() - 1.0
                }
                DistortionMode::Asymmetric => (dry * d + asym_bias).tanh() - asym_offset,
            };
            *s = dry * (1.0 - m) + wet * m;
        }
    }

    if mode == DistortionMode::Asymmetric {
        apply_dc_blocker(buf);
    }
}

pub fn apply_bitcrush(buf: &mut AudioBuffer, bits: u8, downsample: u32, mix: f32) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-5 {
        return;
    }
    let levels = (1u32 << bits.clamp(1, 16)) as f32;
    let half = levels * 0.5;
    let step = downsample.max(1) as usize;

    for ch in [&mut buf.left, &mut buf.right] {
        let mut held = 0.0_f32;
        for (i, s) in ch.iter_mut().enumerate() {
            let dry = *s;
            if i % step == 0 {
                let c = dry.clamp(-1.0, 1.0);
                held = (c * half).round() / half;
            }
            *s = dry * (1.0 - m) + held * m;
        }
    }
}

pub fn apply_delay(
    buf: &mut AudioBuffer,
    delay_sec: f32,
    feedback: f32,
    damp: f32,
    mix: f32,
    ping_pong: bool,
) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-5 || buf.is_empty() {
        return;
    }
    let sr = buf.sample_rate as f32;
    let delay_samples = ((delay_sec.clamp(0.005, 1.5) * sr).round() as usize).max(1);
    let fb = feedback.clamp(0.0, 0.88);
    let d = damp.clamp(0.0, 0.95);

    let tail_sec = if fb > 0.05 {
        (delay_sec * (-3.0 / fb.ln()).min(12.0)).clamp(0.05, 2.5)
    } else {
        delay_sec.min(0.5)
    };
    let extra = (tail_sec * sr).round() as usize;
    let orig_len = buf.len();
    let total_len = orig_len + extra;

    buf.left.resize(total_len, 0.0);
    buf.right.resize(total_len, 0.0);

    let mut line_l = vec![0.0_f32; delay_samples];
    let mut line_r = vec![0.0_f32; delay_samples];
    let mut lp_l = 0.0_f32;
    let mut lp_r = 0.0_f32;
    let mut idx = 0_usize;

    for i in 0..total_len {
        let dry_l = buf.left[i];
        let dry_r = buf.right[i];

        let tap_l = line_l[idx];
        let tap_r = line_r[idx];

        lp_l = (1.0 - d) * tap_l + d * lp_l;
        lp_r = (1.0 - d) * tap_r + d * lp_r;

        if ping_pong {
            line_l[idx] = dry_l + lp_r * fb;
            line_r[idx] = (dry_r * 0.5) + lp_l * fb;
        } else {
            line_l[idx] = dry_l + lp_l * fb;
            line_r[idx] = dry_r + lp_r * fb;
        }

        buf.left[i] = dry_l * (1.0 - m * 0.5) + lp_l * m;
        buf.right[i] = dry_r * (1.0 - m * 0.5) + lp_r * m;

        idx = (idx + 1) % delay_samples;
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * damp2 + self.filter_store * damp1;
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buf[self.idx];
        let output = -input + buf_out;
        self.buf[self.idx] = input + buf_out * 0.5;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

pub fn apply_reverb(
    buf: &mut AudioBuffer,
    room_size: f32,
    damp: f32,
    pre_delay_ms: f32,
    mix: f32,
) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-5 || buf.is_empty() {
        return;
    }
    let sr = buf.sample_rate as f32;
    let scale = sr / 44_100.0;
    let room = room_size.clamp(0.0, 1.0);
    let feedback = 0.28 + 0.66 * room;
    let damp1 = damp.clamp(0.0, 0.95) * 0.45;
    let damp2 = 1.0 - damp1;

    let comb_tunings = [1116usize, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
    let ap_tunings = [556usize, 441, 341, 225];
    let stereo_spread = 23usize;

    let mut combs_l: Vec<CombFilter> = comb_tunings
        .iter()
        .map(|&t| CombFilter::new(((t as f32) * scale).round() as usize))
        .collect();
    let mut combs_r: Vec<CombFilter> = comb_tunings
        .iter()
        .map(|&t| CombFilter::new((((t + stereo_spread) as f32) * scale).round() as usize))
        .collect();
    let mut aps_l: Vec<AllpassFilter> = ap_tunings
        .iter()
        .map(|&t| AllpassFilter::new(((t as f32) * scale).round() as usize))
        .collect();
    let mut aps_r: Vec<AllpassFilter> = ap_tunings
        .iter()
        .map(|&t| AllpassFilter::new((((t + stereo_spread) as f32) * scale).round() as usize))
        .collect();

    let pre_samples = ((pre_delay_ms.clamp(0.0, 80.0) * 0.001 * sr).round() as usize).max(1);
    let mut pre_buf_l = vec![0.0_f32; pre_samples];
    let mut pre_buf_r = vec![0.0_f32; pre_samples];
    let mut pre_idx = 0_usize;

    let extra_sec = (0.25 + room * 1.9).clamp(0.25, 2.5);
    let extra = (extra_sec * sr).round() as usize;
    let total_len = buf.len() + extra;
    buf.left.resize(total_len, 0.0);
    buf.right.resize(total_len, 0.0);

    let wet_scale = 0.015 * 8.0 * 1.8;
    let hp_alpha = (-TAU * 150.0 / sr).exp();
    let mut hp_prev_in_l = 0.0_f32;
    let mut hp_prev_out_l = 0.0_f32;
    let mut hp_prev_in_r = 0.0_f32;
    let mut hp_prev_out_r = 0.0_f32;

    for i in 0..total_len {
        let dry_l = buf.left[i];
        let dry_r = buf.right[i];

        let delayed_l = pre_buf_l[pre_idx];
        let delayed_r = pre_buf_r[pre_idx];
        pre_buf_l[pre_idx] = dry_l;
        pre_buf_r[pre_idx] = dry_r;
        pre_idx = (pre_idx + 1) % pre_samples;

        let input = (delayed_l + delayed_r) * 0.5 * 0.15;

        let mut out_l = 0.0_f32;
        let mut out_r = 0.0_f32;
        for c in &mut combs_l {
            out_l += c.process(input, feedback, damp1, damp2);
        }
        for c in &mut combs_r {
            out_r += c.process(input, feedback, damp1, damp2);
        }
        for ap in &mut aps_l {
            out_l = ap.process(out_l);
        }
        for ap in &mut aps_r {
            out_r = ap.process(out_r);
        }

        let raw_wl = out_l * wet_scale;
        let raw_wr = out_r * wet_scale;

        let wl = hp_alpha * (hp_prev_out_l + raw_wl - hp_prev_in_l);
        hp_prev_in_l = raw_wl;
        hp_prev_out_l = wl;

        let wr = hp_alpha * (hp_prev_out_r + raw_wr - hp_prev_in_r);
        hp_prev_in_r = raw_wr;
        hp_prev_out_r = wr;

        buf.left[i] = dry_l * (1.0 - m * 0.35) + wl * m;
        buf.right[i] = dry_r * (1.0 - m * 0.35) + wr * m;
    }
}

pub fn apply_chorus(buf: &mut AudioBuffer, rate_hz: f32, depth_ms: f32, mix: f32) {
    let m = mix.clamp(0.0, 1.0);
    if m <= 1e-5 || buf.is_empty() {
        return;
    }
    let sr = buf.sample_rate as f32;
    let dt = 1.0 / sr;
    let base_ms = 5.0_f32;
    let depth = depth_ms.clamp(0.2, 12.0);
    let max_delay = (((base_ms + depth + 2.0) * 0.001 * sr).ceil() as usize).max(8);

    let mut line_l = vec![0.0_f32; max_delay];
    let mut line_r = vec![0.0_f32; max_delay];
    let mut w_idx = 0_usize;
    let rate = rate_hz.clamp(0.05, 12.0);
    let n = buf.len();

    for i in 0..n {
        let phase = TAU * rate * (i as f32 * dt);
        let d_l_ms = base_ms + depth * (0.5 + 0.5 * phase.sin());
        let d_r_ms = base_ms + depth * (0.5 + 0.5 * phase.cos());

        let dry_l = buf.left[i];
        let dry_r = buf.right[i];
        line_l[w_idx] = dry_l;
        line_r[w_idx] = dry_r;

        let wet_l = read_interp(&line_l, w_idx, d_l_ms * 0.001 * sr);
        let wet_r = read_interp(&line_r, w_idx, d_r_ms * 0.001 * sr);

        buf.left[i] = dry_l * (1.0 - m * 0.5) + wet_l * m;
        buf.right[i] = dry_r * (1.0 - m * 0.5) + wet_r * m;

        w_idx = (w_idx + 1) % max_delay;
    }
}

fn read_interp(line: &[f32], w_idx: usize, delay_samples: f32) -> f32 {
    let len = line.len();
    let d = delay_samples.clamp(1.0, (len - 2) as f32);
    let pos = (w_idx as f32 + len as f32 - d) % len as f32;
    let i0 = pos.floor() as usize % len;
    let i1 = (i0 + 1) % len;
    let frac = pos - pos.floor();
    line[i0] * (1.0 - frac) + line[i1] * frac
}

pub fn apply_compressor(
    buf: &mut AudioBuffer,
    threshold_db: f32,
    ratio: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
) {
    let n = buf.len();
    if n == 0 {
        return;
    }
    let sr = buf.sample_rate as f32;
    let atk_coeff = (-1.0 / (attack_ms.clamp(0.2, 200.0) * 0.001 * sr)).exp();
    let rel_coeff = (-1.0 / (release_ms.clamp(5.0, 1500.0) * 0.001 * sr)).exp();
    let thresh = 10.0_f32.powf(threshold_db.clamp(-48.0, 0.0) / 20.0);
    let r = ratio.clamp(1.0, 20.0);
    let makeup = 10.0_f32.powf(makeup_db.clamp(-12.0, 24.0) / 20.0);

    let mut env = 0.0_f32;
    for i in 0..n {
        let level = buf.left[i].abs().max(buf.right[i].abs());
        if level > env {
            env = atk_coeff * env + (1.0 - atk_coeff) * level;
        } else {
            env = rel_coeff * env + (1.0 - rel_coeff) * level;
        }
        let gain = if env > thresh && env > 1e-6 {
            let db_over = 20.0 * (env / thresh).log10();
            let db_red = db_over * (1.0 - 1.0 / r);
            10.0_f32.powf(-db_red / 20.0)
        } else {
            1.0
        };
        let total_gain = gain * makeup;
        buf.left[i] *= total_gain;
        buf.right[i] *= total_gain;
    }
}

fn soft_knee_limit(x: f32) -> f32 {
    let knee = 0.78_f32;
    let ax = x.abs();
    if ax <= knee {
        x
    } else {
        let headroom = 1.0 - knee;
        let shaped = knee + headroom * ((ax - knee) / headroom).tanh();
        x.signum() * shaped
    }
}

pub fn apply_master_limiter_and_normalize(
    buf: &mut AudioBuffer,
    target_peak: f32,
    soft_limit: bool,
) {
    apply_dc_blocker(buf);
    let target = target_peak.clamp(0.1, 0.99);
    let peak = buf.peak();
    if peak < 1e-6 {
        return;
    }

    if soft_limit {
        let rms = buf.rms();
        let crest = peak / rms.max(1e-6);
        let boost = if crest > 6.5 {
            (crest / 6.5).clamp(1.0, 1.4)
        } else {
            1.0
        };
        let pre_scale = (target / peak) * boost;
        let n = buf.len();
        for i in 0..n {
            buf.left[i] = soft_knee_limit(buf.left[i] * pre_scale);
            buf.right[i] = soft_knee_limit(buf.right[i] * pre_scale);
        }
    }

    let post_peak = buf.peak();
    if post_peak > 1e-6 {
        let scale = target / post_peak;
        let n = buf.len();
        for i in 0..n {
            buf.left[i] *= scale;
            buf.right[i] *= scale;
        }
    }

    if soft_limit {
        let max_rms = target * 0.26;
        let post_rms = buf.rms();
        if post_rms > max_rms && post_rms > 1e-6 {
            let rms_scale = max_rms / post_rms;
            let n = buf.len();
            for i in 0..n {
                buf.left[i] *= rms_scale;
                buf.right[i] *= rms_scale;
            }
        }
    }

    let n = buf.len();
    if n > 0 && (buf.left[n - 1].abs() > 1e-3 || buf.right[n - 1].abs() > 1e-3) {
        buf.apply_declick(0.0, 0.002);
    }
}
