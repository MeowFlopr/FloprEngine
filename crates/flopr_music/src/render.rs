use crate::MusicError;
use crate::instrument::{InstrumentPreset, InstrumentSpec, apply_music_fx, render_note};
use crate::spec::{MusicSpec, SectionSpec, TrackSpec};
use crate::theory::midi_to_hz;
use flopr_sfx::buffer::{AudioBuffer, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE, Rng};
use flopr_sfx::dsp::{self, FilterMode};
use flopr_sfx::envelope::CurveSpec;
use std::collections::HashMap;

pub const MAX_MUSIC_DURATION_SEC: f32 = 180.0;

#[derive(Clone, Debug)]
pub struct RenderedMusic {
    pub buffer: AudioBuffer,
    pub bpm: f32,
    pub bars: u32,
    pub seamless_loop: bool,
    pub peak: f32,
    pub rms: f32,
    pub crest_factor: f32,
}

fn step_time_sec(step: f32, step_sec: f32, swing: f32) -> f32 {
    if swing.abs() < 1e-4 {
        return step * step_sec;
    }
    let idx = step.floor() as i64;
    let frac = step - idx as f32;
    let swing_shift = if idx.rem_euclid(2) == 1 {
        swing.clamp(0.0, 0.45) * 0.5 * step_sec
    } else {
        0.0
    };
    (idx as f32 + frac) * step_sec + swing_shift
}

fn apply_sidechain_duck(buf: &mut AudioBuffer, kick_samples: &[usize], amount: f32) {
    let amt = amount.clamp(0.0, 0.95);
    if amt <= 1e-4 || kick_samples.is_empty() || buf.is_empty() {
        return;
    }
    let n = buf.len();
    let sr = buf.sample_rate as f32;
    let release_samples = (0.16 * sr).max(1.0);
    let mut sorted = kick_samples.to_vec();
    sorted.sort_unstable();
    sorted.dedup();

    let mut env = vec![1.0_f32; n];
    for &start in &sorted {
        if start >= n {
            continue;
        }
        let end = (start + (release_samples * 2.5) as usize).min(n);
        for (i, slot) in env.iter_mut().enumerate().take(end).skip(start) {
            let dt = (i - start) as f32;
            let duck = 1.0 - amt * 0.72 * (-dt / release_samples).exp();
            *slot = (*slot).min(duck);
        }
    }

    for (i, &g) in env.iter().enumerate().take(n) {
        buf.left[i] *= g;
        buf.right[i] *= g;
    }
}

struct TrackRenderCtx<'a> {
    section_offset_sec: f32,
    total_samples_with_tail: usize,
    step_sec: f32,
    swing: f32,
    sample_rate: u32,
    kick_triggers: &'a mut Vec<usize>,
    master_bus: &'a mut AudioBuffer,
    reverb_bus: &'a mut AudioBuffer,
    delay_bus: &'a mut AudioBuffer,
}

fn render_track_into_buses(
    track: &TrackSpec,
    rng: &mut Rng,
    ctx: &mut TrackRenderCtx<'_>,
) -> Result<(), MusicError> {
    if !track.enabled {
        return Ok(());
    }
    let sample_rate = ctx.sample_rate;
    let step_sec = ctx.step_sec;
    let swing = ctx.swing;
    let mut track_buf = AudioBuffer::silence(ctx.total_samples_with_tail, sample_rate);
    let sr = sample_rate as f32;

    let track_is_kick = matches!(
        track.instrument,
        InstrumentSpec::Preset(p) if p.is_kick()
    );

    for (idx, ev) in track.notes.iter().enumerate() {
        if ev.step < 0.0 || ev.duration_steps <= 0.0 {
            continue;
        }
        let midi = ev.note.to_midi()?;
        let freq = midi_to_hz(midi);
        let offset = ctx.section_offset_sec + step_time_sec(ev.step, step_sec, swing);
        let dur = (ev.duration_steps * step_sec).clamp(0.02, 16.0);
        let mut note_rng = rng.fork(idx as u64 + 1);
        let note_buf = render_note(&track.instrument, freq, dur, ev.velocity, sample_rate, &mut note_rng);
        track_buf.mix_at(&note_buf, offset, 1.0, 0.0);
        if track_is_kick {
            ctx.kick_triggers.push((offset * sr).round() as usize);
        }
    }

    if let Some(grid) = &track.drum_grid {
        for (drum_name, pattern) in grid {
            let drum_inst = InstrumentPreset::from_name(drum_name)
                .map(InstrumentSpec::Preset)
                .unwrap_or_else(|| track.instrument.clone());
            let is_kick = InstrumentPreset::from_name(drum_name)
                .map(|p| p.is_kick())
                .unwrap_or(false);
            let mut step_idx = 0usize;
            for ch in pattern.chars() {
                if ch == '|' {
                    continue;
                }
                let vel = match ch {
                    'X' => 1.0,
                    'x' => 0.78,
                    'o' => 0.45,
                    '.' | '-' | ' ' => {
                        step_idx += 1;
                        continue;
                    }
                    _ => {
                        step_idx += 1;
                        continue;
                    }
                };
                let offset = ctx.section_offset_sec + step_time_sec(step_idx as f32, step_sec, swing);
                let mut hit_rng = rng.fork((step_idx as u64 + 1) * 31);
                let hit_buf = render_note(&drum_inst, 110.0, step_sec, vel, sample_rate, &mut hit_rng);
                track_buf.mix_at(&hit_buf, offset, 1.0, 0.0);
                if is_kick {
                    ctx.kick_triggers.push((offset * sr).round() as usize);
                }
                step_idx += 1;
            }
        }
    }

    if let Some(hp) = track.highpass_hz
        && hp > 20.0
    {
        dsp::apply_svf(
            &mut track_buf,
            FilterMode::Highpass,
            &CurveSpec::Constant(hp.clamp(20.0, 4000.0)),
            0.707,
            0.0,
        );
    }

    for fx in &track.fx {
        apply_music_fx(&mut track_buf, fx);
    }

    if track.sidechain_amount > 1e-4 && !ctx.kick_triggers.is_empty() {
        apply_sidechain_duck(&mut track_buf, ctx.kick_triggers, track.sidechain_amount);
    }

    ctx.master_bus.mix_at(&track_buf, 0.0, track.gain, track.pan);
    if track.reverb_send > 1e-4 {
        ctx.reverb_bus
            .mix_at(&track_buf, 0.0, track.gain * track.reverb_send, track.pan);
    }
    if track.delay_send > 1e-4 {
        ctx.delay_bus
            .mix_at(&track_buf, 0.0, track.gain * track.delay_send, track.pan);
    }
    Ok(())
}

pub fn render_spec(spec: &MusicSpec) -> Result<RenderedMusic, MusicError> {
    if spec.sample_rate < MIN_SAMPLE_RATE || spec.sample_rate > MAX_SAMPLE_RATE {
        return Err(MusicError::InvalidSampleRate(spec.sample_rate));
    }
    let expanded = spec.expand()?;
    if !expanded.bpm.is_finite() || expanded.bpm < 30.0 || expanded.bpm > 300.0 {
        return Err(MusicError::InvalidBpm(expanded.bpm));
    }

    let steps_per_beat = expanded.steps_per_beat.max(1);
    let beats_per_bar = expanded.beats_per_bar.max(1);
    let steps_per_bar = steps_per_beat * beats_per_bar;
    let step_sec = 60.0 / (expanded.bpm * steps_per_beat as f32);

    let timeline_sections: Vec<SectionSpec> = if !expanded.sections.is_empty() {
        let map: HashMap<&str, &SectionSpec> = expanded
            .sections
            .iter()
            .map(|s| (s.name.as_str(), s))
            .collect();
        if expanded.arrangement.is_empty() {
            expanded.sections.clone()
        } else {
            let mut list = Vec::with_capacity(expanded.arrangement.len());
            for name in &expanded.arrangement {
                let sec = map
                    .get(name.as_str())
                    .ok_or_else(|| MusicError::UnknownSection(name.clone()))?;
                list.push((*sec).clone());
            }
            list
        }
    } else {
        let mut max_step = 16.0_f32;
        for t in &expanded.tracks {
            for ev in &t.notes {
                max_step = max_step.max(ev.step + ev.duration_steps);
            }
            if let Some(grid) = &t.drum_grid {
                for pat in grid.values() {
                    let count = pat.chars().filter(|&c| c != '|').count() as f32;
                    max_step = max_step.max(count);
                }
            }
        }
        let bars = (max_step / steps_per_bar as f32).ceil().max(1.0) as u32;
        vec![SectionSpec {
            name: String::from("main"),
            bars,
            tracks: expanded.tracks.clone(),
        }]
    };

    let total_bars: u32 = timeline_sections.iter().map(|s| s.bars.max(1)).sum();
    let total_beats = total_bars as f32 * beats_per_bar as f32;
    let loop_duration_sec = total_beats * (60.0 / expanded.bpm);
    if !loop_duration_sec.is_finite()
        || loop_duration_sec <= 0.0
        || loop_duration_sec > MAX_MUSIC_DURATION_SEC
    {
        return Err(MusicError::InvalidDuration(loop_duration_sec));
    }

    let sr = expanded.sample_rate;
    let loop_samples = ((loop_duration_sec * sr as f32).round() as usize).max(1);
    let tail_pad_samples = (2.5 * sr as f32).round() as usize;
    let work_samples = loop_samples + tail_pad_samples;

    let mut master = AudioBuffer::silence(work_samples, sr);
    let mut reverb_bus = AudioBuffer::silence(work_samples, sr);
    let mut delay_bus = AudioBuffer::silence(work_samples, sr);
    let mut base_rng = Rng::new(expanded.seed);

    let mut cur_bar_offset = 0u32;
    for (sec_idx, section) in timeline_sections.iter().enumerate() {
        let sec_offset_sec = (cur_bar_offset * steps_per_bar) as f32 * step_sec;
        let mut kick_triggers = Vec::new();
        let mut sorted_tracks: Vec<&TrackSpec> = section.tracks.iter().collect();
        sorted_tracks.sort_by_key(|t| {
            let is_drum = t.drum_grid.is_some()
                || matches!(t.instrument, InstrumentSpec::Preset(p) if p.is_drum());
            if is_drum { 0 } else { 1 }
        });

        let mut ctx = TrackRenderCtx {
            section_offset_sec: sec_offset_sec,
            total_samples_with_tail: work_samples,
            step_sec,
            swing: expanded.swing,
            sample_rate: sr,
            kick_triggers: &mut kick_triggers,
            master_bus: &mut master,
            reverb_bus: &mut reverb_bus,
            delay_bus: &mut delay_bus,
        };
        for (t_idx, track) in sorted_tracks.into_iter().enumerate() {
            let mut tr_rng = base_rng.fork(((sec_idx + 1) * 100 + t_idx + 1) as u64);
            render_track_into_buses(track, &mut tr_rng, &mut ctx)?;
        }
        cur_bar_offset += section.bars.max(1);
    }

    if let Some(delay) = &expanded.delay
        && delay.return_gain > 1e-4
        && delay_bus.peak() > 1e-5
    {
        let delay_sec = (delay.sync_steps * step_sec).clamp(0.01, 1.4);
        dsp::apply_delay(
            &mut delay_bus,
            delay_sec,
            delay.feedback,
            delay.damp,
            1.0,
            delay.ping_pong,
        );
        master.mix_at(&delay_bus, 0.0, delay.return_gain, 0.0);
    }

    if let Some(rev) = &expanded.reverb
        && rev.return_gain > 1e-4
        && reverb_bus.peak() > 1e-5
    {
        dsp::apply_reverb(
            &mut reverb_bus,
            rev.room_size,
            rev.damp,
            rev.pre_delay_ms,
            1.0,
        );
        master.mix_at(&reverb_bus, 0.0, rev.return_gain, 0.0);
    }

    for fx in &expanded.master_fx {
        apply_music_fx(&mut master, fx);
    }

    if expanded.seamless_loop {
        let total = master.len();
        for i in loop_samples..total {
            let dst = (i - loop_samples) % loop_samples;
            master.left[dst] += master.left[i];
            master.right[dst] += master.right[i];
        }
        master.left.truncate(loop_samples);
        master.right.truncate(loop_samples);
    } else {
        let keep = loop_samples.min(master.len());
        master.left.truncate(keep);
        master.right.truncate(keep);
        master.apply_declick(0.004, 0.03);
    }

    dsp::apply_dc_blocker(&mut master);
    dsp::apply_compressor(&mut master, -12.0, 2.2, 10.0, 110.0, 1.2);
    let target = expanded.normalize_target.clamp(0.1, 0.98);
    let peak = master.peak();
    if peak > 1e-6 {
        let scale = target / peak;
        for i in 0..master.len() {
            master.left[i] = (master.left[i] * scale).clamp(-0.99, 0.99);
            master.right[i] = (master.right[i] * scale).clamp(-0.99, 0.99);
        }
    }

    let final_peak = master.peak();
    let rms = master.rms();
    let crest_factor = master.crest_factor();
    Ok(RenderedMusic {
        buffer: master,
        bpm: expanded.bpm,
        bars: total_bars,
        seamless_loop: expanded.seamless_loop,
        peak: final_peak,
        rms,
        crest_factor,
    })
}
