use crate::VideoError;
use flopr_music::MusicSpec;
use flopr_sfx::{AudioBuffer, SfxSpec};
use flopr_timeline::{AudioClipSpan, AudioEnvelope, Sequence, TrackKind};
use std::path::{Path, PathBuf};

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16, VideoError> {
    bytes
        .get(off..off + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| VideoError::Audio("truncated WAV header".into()))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32, VideoError> {
    bytes
        .get(off..off + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| VideoError::Audio("truncated WAV header".into()))
}

pub fn decode_wav_bytes(bytes: &[u8]) -> Result<AudioBuffer, VideoError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(VideoError::Audio("invalid RIFF/WAVE header".into()));
    }
    let mut offset = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = read_u32_le(bytes, offset + 4)? as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];

        if chunk_id == b"fmt " && payload.len() >= 16 {
            audio_format = read_u16_le(payload, 0)?;
            channels = read_u16_le(payload, 2)?;
            sample_rate = read_u32_le(payload, 4)?;
            bits_per_sample = read_u16_le(payload, 14)?;
        } else if chunk_id == b"data" {
            data_slice = Some(payload);
            break;
        }
        offset = payload_start.saturating_add(chunk_size + (chunk_size & 1));
    }

    let data = data_slice.ok_or_else(|| VideoError::Audio("WAV missing data chunk".into()))?;
    if channels == 0 || sample_rate == 0 {
        return Err(VideoError::Audio("WAV missing valid fmt chunk".into()));
    }
    let ch = channels as usize;
    let bytes_per_sample = (bits_per_sample as usize).div_ceil(8);
    if bytes_per_sample == 0 {
        return Err(VideoError::Audio("WAV bits_per_sample is 0".into()));
    }
    let frame_stride = ch * bytes_per_sample;
    let num_frames = data.len() / frame_stride;
    let mut buf = AudioBuffer::silence(num_frames, sample_rate);

    for f in 0..num_frames {
        let base = f * frame_stride;
        let decode_channel = |c: usize| -> Result<f32, VideoError> {
            let off = base + c.min(ch - 1) * bytes_per_sample;
            match (audio_format, bits_per_sample) {
                (1, 8) => Ok((data[off] as f32 - 128.0) / 128.0),
                (1, 16) => {
                    let v = i16::from_le_bytes([data[off], data[off + 1]]);
                    Ok(v as f32 / 32768.0)
                }
                (1, 24) => {
                    let b0 = data[off] as i32;
                    let b1 = data[off + 1] as i32;
                    let b2 = (data[off + 2] as i8) as i32;
                    let v = b0 | (b1 << 8) | (b2 << 16);
                    Ok(v as f32 / 8_388_608.0)
                }
                (1, 32) => {
                    let v = i32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
                    Ok((v as f64 / 2_147_483_648.0) as f32)
                }
                (3, 32) => Ok(f32::from_le_bytes([
                    data[off],
                    data[off + 1],
                    data[off + 2],
                    data[off + 3],
                ])),
                _ => Err(VideoError::Audio(format!(
                    "unsupported WAV format={audio_format} bits={bits_per_sample}"
                ))),
            }
        };
        buf.left[f] = decode_channel(0)?;
        buf.right[f] = decode_channel(if ch > 1 { 1 } else { 0 })?;
    }
    Ok(buf)
}

pub fn resample_linear(buf: &AudioBuffer, target_rate: u32) -> AudioBuffer {
    if buf.sample_rate == target_rate || buf.is_empty() || target_rate == 0 {
        return buf.clone();
    }
    let ratio = buf.sample_rate as f64 / target_rate as f64;
    let out_len = ((buf.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = AudioBuffer::silence(out_len, target_rate);
    let max_idx = buf.len() - 1;
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let i0 = (src_pos.floor() as usize).min(max_idx);
        let i1 = (i0 + 1).min(max_idx);
        let frac = (src_pos - i0 as f64) as f32;
        out.left[i] = buf.left[i0] + (buf.left[i1] - buf.left[i0]) * frac;
        out.right[i] = buf.right[i0] + (buf.right[i1] - buf.right[i0]) * frac;
    }
    out
}

fn resolve_audio_path(path: &str, project_root: Option<&Path>) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(root) = project_root {
        root.join(p)
    } else {
        p.to_path_buf()
    }
}

pub fn load_audio_clip(
    path: &str,
    project_root: Option<&Path>,
    target_rate: u32,
) -> Result<AudioBuffer, VideoError> {
    let resolved = resolve_audio_path(path, project_root);
    let lower = resolved.to_string_lossy().to_ascii_lowercase();
    let buf = if lower.ends_with(".sfx.ron") {
        let src = std::fs::read_to_string(&resolved)?;
        let spec = SfxSpec::from_ron(&src).map_err(|e| VideoError::Audio(e.to_string()))?;
        flopr_sfx::render_spec(&spec)
            .map_err(|e| VideoError::Audio(e.to_string()))?
            .buffer
    } else if lower.ends_with(".music.ron") {
        let src = std::fs::read_to_string(&resolved)?;
        let spec = MusicSpec::from_ron(&src).map_err(|e| VideoError::Audio(e.to_string()))?;
        flopr_music::render_spec(&spec)
            .map_err(|e| VideoError::Audio(e.to_string()))?
            .buffer
    } else {
        let bytes = std::fs::read(&resolved)?;
        decode_wav_bytes(&bytes)?
    };
    Ok(resample_linear(&buf, target_rate))
}

pub fn collect_audio_clips(seq: &Sequence) -> Vec<AudioClipSpan> {
    let mut out = Vec::new();
    for track in &seq.tracks {
        if !track.enabled || track.muted {
            continue;
        }
        if let TrackKind::Audio { clips } = &track.kind {
            out.extend(clips.iter().cloned());
        }
    }
    out
}

pub fn mix_sequence_audio(
    seq: &Sequence,
    project_root: Option<&Path>,
    start_sec: f32,
    end_sec: f32,
    sample_rate: u32,
) -> Result<Option<AudioBuffer>, VideoError> {
    let clips = collect_audio_clips(seq);
    if clips.is_empty() {
        return Ok(None);
    }
    let dur = (end_sec - start_sec).max(0.0);
    let total_samples = ((dur * sample_rate as f32).round() as usize).max(1);
    let mut mix = AudioBuffer::silence(total_samples, sample_rate);

    for clip in &clips {
        let buf = load_audio_clip(&clip.path, project_root, sample_rate)?;
        if buf.is_empty() {
            continue;
        }
        let trim_idx = (clip.trim_start.max(0.0) * sample_rate as f32).round() as usize;
        if trim_idx >= buf.len() && !clip.looping {
            continue;
        }
        let avail_sec = (buf.len().saturating_sub(trim_idx)) as f32 / sample_rate as f32;
        let clip_dur = clip
            .duration
            .unwrap_or(if clip.looping { end_sec - clip.start } else { avail_sec })
            .max(0.0);
        let clip_end = clip.start + clip_dur;
        if clip_end <= start_sec || clip.start >= end_sec {
            continue;
        }

        let fade_in_s = clip.fade_in.max(0.0);
        let fade_out_s = clip.fade_out.max(0.0);
        let first_idx = ((clip.start - start_sec).max(0.0) * sample_rate as f32).floor() as usize;
        let last_idx = (((clip_end - start_sec).min(dur) * sample_rate as f32).ceil() as usize)
            .min(total_samples);

        for i in first_idx..last_idx {
            let t_timeline = start_sec + i as f32 / sample_rate as f32;
            let local_t = t_timeline - clip.start;
            if local_t < 0.0 || local_t > clip_dur {
                continue;
            }
            let src_offset = (local_t * sample_rate as f32).round() as usize;
            let src_idx = if clip.looping {
                (trim_idx + src_offset) % buf.len()
            } else {
                let raw = trim_idx + src_offset;
                if raw >= buf.len() {
                    continue;
                }
                raw
            };
            let mut env = clip.volume.max(0.0);
            if fade_in_s > 1e-4 && local_t < fade_in_s {
                env *= (local_t / fade_in_s).clamp(0.0, 1.0);
            }
            if fade_out_s > 1e-4 && clip_dur - local_t < fade_out_s {
                env *= ((clip_dur - local_t) / fade_out_s).clamp(0.0, 1.0);
            }
            mix.left[i] += buf.left[src_idx] * env;
            mix.right[i] += buf.right[src_idx] * env;
        }
    }

    for s in mix.left.iter_mut().chain(mix.right.iter_mut()) {
        if s.abs() > 0.98 {
            *s = (*s).tanh();
        }
    }
    Ok(Some(mix))
}

pub fn compute_audio_envelopes(
    seq: &Sequence,
    project_root: Option<&Path>,
    duration_sec: f32,
    bins_per_sec: f32,
) -> Result<Vec<AudioEnvelope>, VideoError> {
    let clips = collect_audio_clips(seq);
    if clips.is_empty() {
        return Ok(Vec::new());
    }
    let sample_rate = 22_050u32;
    let bins_per_sec = bins_per_sec.clamp(5.0, 120.0);
    let num_bins = ((duration_sec.max(0.1) * bins_per_sec).ceil() as usize).max(1);
    let mut envelopes = Vec::with_capacity(clips.len());

    // 1-pole band splitters at ~250 Hz (low) and ~3 kHz (high).
    let alpha_low = 1.0 - (-2.0 * std::f32::consts::PI * 250.0 / sample_rate as f32).exp();
    let alpha_high = 1.0 - (-2.0 * std::f32::consts::PI * 3000.0 / sample_rate as f32).exp();

    for clip in &clips {
        let buf = load_audio_clip(&clip.path, project_root, sample_rate)?;
        let mut full = vec![0.0f32; num_bins];
        let mut low = vec![0.0f32; num_bins];
        let mut mid = vec![0.0f32; num_bins];
        let mut high = vec![0.0f32; num_bins];

        if buf.is_empty() {
            envelopes.push(AudioEnvelope {
                bins_per_sec,
                full,
                low,
                mid,
                high,
            });
            continue;
        }

        let mut lp_low = 0.0f32;
        let mut lp_high = 0.0f32;
        let trim_idx = (clip.trim_start.max(0.0) * sample_rate as f32).round() as usize;
        let bin_samples = (sample_rate as f32 / bins_per_sec).round().max(1.0) as usize;

        for (bin_idx, (((f_out, l_out), m_out), h_out)) in full
            .iter_mut()
            .zip(low.iter_mut())
            .zip(mid.iter_mut())
            .zip(high.iter_mut())
            .enumerate()
        {
            let t0 = bin_idx as f32 / bins_per_sec;
            if t0 < clip.start {
                continue;
            }
            let local_t = t0 - clip.start;
            if let Some(d) = clip.duration
                && local_t > d
            {
                continue;
            }
            let base_src = trim_idx + (local_t * sample_rate as f32).round() as usize;
            let mut sum_f = 0.0f32;
            let mut sum_l = 0.0f32;
            let mut sum_m = 0.0f32;
            let mut sum_h = 0.0f32;
            let mut count = 0usize;

            for k in 0..bin_samples {
                let raw = base_src + k;
                let idx = if clip.looping {
                    raw % buf.len()
                } else if raw < buf.len() {
                    raw
                } else {
                    break;
                };
                let mono = 0.5 * (buf.left[idx] + buf.right[idx]) * clip.volume;
                lp_low += alpha_low * (mono - lp_low);
                lp_high += alpha_high * (mono - lp_high);
                let hi = mono - lp_high;
                let md = mono - lp_low - hi;
                sum_f += mono * mono;
                sum_l += lp_low * lp_low;
                sum_m += md * md;
                sum_h += hi * hi;
                count += 1;
            }
            if count > 0 {
                let inv = 1.0 / count as f32;
                *f_out = (sum_f * inv).sqrt().min(1.0);
                *l_out = (sum_l * inv).sqrt().min(1.0);
                *m_out = (sum_m * inv).sqrt().min(1.0);
                *h_out = (sum_h * inv).sqrt().min(1.0);
            }
        }

        envelopes.push(AudioEnvelope {
            bins_per_sec,
            full,
            low,
            mid,
            high,
        });
    }

    Ok(envelopes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_encode_decode_round_trip_preserves_signal() {
        let mut src = AudioBuffer::silence(4410, 44_100);
        for i in 0..src.len() {
            let phase = i as f32 / 44_100.0 * 440.0 * std::f32::consts::TAU;
            src.left[i] = phase.sin() * 0.5;
            src.right[i] = (phase * 0.5).cos() * 0.25;
        }
        let wav_bytes = src.to_wav_bytes();
        let decoded = decode_wav_bytes(&wav_bytes).unwrap();
        assert_eq!(decoded.sample_rate, 44_100);
        assert_eq!(decoded.len(), src.len());
        let max_err = src
            .left
            .iter()
            .zip(decoded.left.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-3, "PCM 16-bit error too large: {max_err}");
    }

    #[test]
    fn deterministic_audio_mixer_combines_sfx_and_music() {
        let dir = std::env::temp_dir().join("flopr_video_audio_mix_test");
        let _ = std::fs::create_dir_all(&dir);
        let sfx_path = dir.join("hit.sfx.ron");
        let sfx = SfxSpec::from_preset(flopr_sfx::PresetKind::Coin);
        std::fs::write(&sfx_path, sfx.to_ron_pretty().unwrap()).unwrap();

        let seq = Sequence {
            name: "MixTest".into(),
            fps: 30.0,
            duration: 1.5,
            tracks: vec![flopr_timeline::Track {
                name: "Audio".into(),
                enabled: true,
                muted: false,
                kind: TrackKind::Audio {
                    clips: vec![AudioClipSpan {
                        path: sfx_path.to_string_lossy().to_string(),
                        start: 0.2,
                        duration: Some(0.5),
                        trim_start: 0.0,
                        volume: 0.9,
                        fade_in: 0.02,
                        fade_out: 0.05,
                        looping: false,
                    }],
                },
            }],
            ..Default::default()
        };

        let mixed = mix_sequence_audio(&seq, None, 0.0, 1.5, 44_100)
            .unwrap()
            .expect("audio buffer expected");
        assert_eq!(mixed.len(), 66_150);
        assert!(mixed.rms() > 0.005);
        assert!(mixed.peak() <= 1.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
