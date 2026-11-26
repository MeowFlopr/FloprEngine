use crate::SfxError;
use std::f32::consts::{PI, SQRT_2};
use std::fs;
use std::path::Path;

pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;
pub const MAX_DURATION_SEC: f32 = 10.0;
pub const MIN_SAMPLE_RATE: u32 = 8_000;
pub const MAX_SAMPLE_RATE: u32 = 96_000;

#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mixed = seed ^ 0x9E37_79B9_7F4A_7C15;
        Self {
            state: if mixed == 0 { 0xD1B5_4A32_D192_ED03 } else { mixed },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) / ((1u32 << 24) as f32)
    }

    pub fn next_signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    pub fn fork(&mut self, salt: u64) -> Self {
        Self::new(self.next_u64() ^ salt.wrapping_mul(0x517C_C1B7_2722_0A95))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioBuffer {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: u32,
}

impl AudioBuffer {
    pub fn silence(num_samples: usize, sample_rate: u32) -> Self {
        Self {
            left: vec![0.0; num_samples],
            right: vec![0.0; num_samples],
            sample_rate,
        }
    }

    pub fn from_mono(mono: Vec<f32>, sample_rate: u32) -> Self {
        let right = mono.clone();
        Self {
            left: mono,
            right,
            sample_rate,
        }
    }

    pub fn len(&self) -> usize {
        self.left.len().min(self.right.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn duration(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.len() as f32 / self.sample_rate as f32
        }
    }

    pub fn peak(&self) -> f32 {
        let n = self.len();
        let mut p = 0.0_f32;
        for i in 0..n {
            p = p.max(self.left[i].abs()).max(self.right[i].abs());
        }
        p
    }

    pub fn rms(&self) -> f32 {
        let n = self.len();
        if n == 0 {
            return 0.0;
        }
        let mut sum_sq = 0.0_f64;
        for i in 0..n {
            let l = self.left[i] as f64;
            let r = self.right[i] as f64;
            sum_sq += 0.5 * (l * l + r * r);
        }
        (sum_sq / n as f64).sqrt() as f32
    }

    pub fn crest_factor(&self) -> f32 {
        let rms = self.rms();
        if rms < 1e-7 {
            0.0
        } else {
            self.peak() / rms
        }
    }

    pub fn dc_offset(&self) -> f32 {
        let n = self.len();
        if n == 0 {
            return 0.0;
        }
        let mut sum = 0.0_f64;
        for i in 0..n {
            sum += 0.5 * (self.left[i] as f64 + self.right[i] as f64);
        }
        (sum / n as f64) as f32
    }

    pub fn mix_at(&mut self, other: &AudioBuffer, offset_sec: f32, gain: f32, pan: f32) {
        if other.is_empty() || gain.abs() < 1e-7 {
            return;
        }
        let start = if offset_sec <= 0.0 {
            0
        } else {
            (offset_sec * self.sample_rate as f32).round() as usize
        };
        let other_len = other.len();
        let needed = start.saturating_add(other_len);
        if self.left.len() < needed {
            self.left.resize(needed, 0.0);
        }
        if self.right.len() < needed {
            self.right.resize(needed, 0.0);
        }
        let p = pan.clamp(-1.0, 1.0);
        let (l_gain, r_gain) = if p.abs() < 1e-5 {
            (gain, gain)
        } else {
            (
                gain * ((1.0 - p) * 0.5).sqrt() * SQRT_2,
                gain * ((1.0 + p) * 0.5).sqrt() * SQRT_2,
            )
        };
        for i in 0..other_len {
            let idx = start + i;
            self.left[idx] += other.left[i] * l_gain;
            self.right[idx] += other.right[i] * r_gain;
        }
    }

    pub fn apply_declick(&mut self, fade_in_sec: f32, fade_out_sec: f32) {
        let n = self.len();
        if n == 0 {
            return;
        }
        let fade_in_samples = ((fade_in_sec.max(0.0) * self.sample_rate as f32).round() as usize).min(n);
        let fade_out_samples = ((fade_out_sec.max(0.0) * self.sample_rate as f32).round() as usize).min(n);

        if fade_in_samples > 0 {
            for i in 0..fade_in_samples {
                let t = i as f32 / fade_in_samples as f32;
                let w = 0.5 * (1.0 - (PI * t).cos());
                self.left[i] *= w;
                self.right[i] *= w;
            }
        }

        if fade_out_samples > 0 {
            let start = n - fade_out_samples;
            for i in 0..fade_out_samples {
                let t = (i + 1) as f32 / fade_out_samples as f32;
                let w = 0.5 * (1.0 + (PI * t).cos());
                self.left[start + i] *= w;
                self.right[start + i] *= w;
            }
            self.left[n - 1] = 0.0;
            self.right[n - 1] = 0.0;
        }
    }

    pub fn trim_tail(&mut self, threshold: f32, pad_sec: f32) {
        let n = self.len();
        if n == 0 {
            return;
        }
        let mut last_active = None;
        for i in (0..n).rev() {
            if self.left[i].abs() >= threshold || self.right[i].abs() >= threshold {
                last_active = Some(i);
                break;
            }
        }
        let Some(last) = last_active else {
            let min_keep = ((0.02 * self.sample_rate as f32).round() as usize).min(n);
            self.left.truncate(min_keep);
            self.right.truncate(min_keep);
            return;
        };
        let pad_samples = (pad_sec.max(0.0) * self.sample_rate as f32).round() as usize;
        let new_len = (last + 1 + pad_samples).min(n).max(1);
        if new_len < n {
            self.left.truncate(new_len);
            self.right.truncate(new_len);
            self.apply_declick(0.0, 0.003);
        }
    }

    pub fn to_interleaved_f32(&self) -> Vec<f32> {
        let n = self.len();
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            out.push(self.left[i]);
            out.push(self.right[i]);
        }
        out
    }

    pub fn to_wav_bytes(&self) -> Vec<u8> {
        let n = self.len();
        let num_channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let byte_rate = self.sample_rate * num_channels as u32 * (bits_per_sample as u32 / 8);
        let block_align = num_channels * (bits_per_sample / 8);
        let data_size = (n * 2 * 2) as u32;
        let riff_size = 36 + data_size;

        let mut out = Vec::with_capacity(44 + data_size as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&num_channels.to_le_bytes());
        out.extend_from_slice(&self.sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits_per_sample.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_size.to_le_bytes());

        for i in 0..n {
            let l = (self.left[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let r = (self.right[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        out
    }

    pub fn save_wav(&self, path: &Path) -> Result<(), SfxError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.to_wav_bytes())?;
        Ok(())
    }

    pub fn ascii_waveform(&self, width: usize, height: usize) -> String {
        let n = self.len();
        if n == 0 || width == 0 || height < 3 {
            return String::from("[Empty AudioBuffer]");
        }
        let step = (n / width).max(1);
        let mut cols_min = Vec::with_capacity(width);
        let mut cols_max = Vec::with_capacity(width);

        for w in 0..width {
            let start = w * step;
            let end = ((w + 1) * step).min(n);
            if start >= end {
                cols_min.push(0.0);
                cols_max.push(0.0);
                continue;
            }
            let mut c_min = 0.0_f32;
            let mut c_max = 0.0_f32;
            for i in start..end {
                let m = 0.5 * (self.left[i] + self.right[i]);
                c_min = c_min.min(m);
                c_max = c_max.max(m);
            }
            cols_min.push(c_min);
            cols_max.push(c_max);
        }

        let mid = height / 2;
        let mut grid = vec![vec![' '; width]; height];
        grid[mid].fill('-');
        for x in 0..width {
            let c_min = cols_min[x].clamp(-1.0, 1.0);
            let c_max = cols_max[x].clamp(-1.0, 1.0);
            let mut y_top = (mid as f32 - c_max * mid as f32).round() as isize;
            let mut y_bot = (mid as f32 - c_min * mid as f32).round() as isize;
            y_top = y_top.clamp(0, (height - 1) as isize);
            y_bot = y_bot.clamp(0, (height - 1) as isize);
            if y_top > y_bot {
                std::mem::swap(&mut y_top, &mut y_bot);
            }
            for y in y_top..=y_bot {
                let yu = y as usize;
                grid[yu][x] = if yu == mid { '+' } else { '#' };
            }
        }

        let mut lines = Vec::with_capacity(height + 3);
        let border = format!("+{}+", "-".repeat(width));
        lines.push(border.clone());
        for row in grid {
            let row_str: String = row.into_iter().collect();
            lines.push(format!("|{row_str}|"));
        }
        lines.push(border);
        lines.push(format!(
            "  [Duration: {:.3}s | Rate: {}Hz | Peak: {:.3} | RMS: {:.3} | Crest: {:.2}]",
            self.duration(),
            self.sample_rate,
            self.peak(),
            self.rms(),
            self.crest_factor()
        ));
        lines.join("\n")
    }
}
