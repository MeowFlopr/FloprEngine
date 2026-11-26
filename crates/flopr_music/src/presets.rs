use crate::MusicError;
use crate::instrument::{InstrumentPreset, InstrumentSpec};
use crate::spec::{
    DelaySendSpec, MusicPresetKind, MusicPresetSpec, MusicSpec, NoteEvent, NoteInput,
    ReverbSendSpec, SectionSpec, TrackSpec,
};
use crate::theory::{ScaleKind, chord_midis, parse_note_midi, scale_midi};
use flopr_sfx::buffer::Rng;
use std::collections::HashMap;

struct PresetProfile {
    default_bpm: f32,
    default_root: &'static str,
    default_scale: ScaleKind,
    default_bars: u32,
    swing: f32,
    lead: InstrumentPreset,
    arp: InstrumentPreset,
    pad: Option<InstrumentPreset>,
    bass: InstrumentPreset,
    retro_drums: bool,
    drum_style: DrumStyle,
    reverb: Option<ReverbSendSpec>,
    delay: Option<DelaySendSpec>,
    progressions: &'static [&'static [i32]],
}

#[derive(Clone, Copy)]
enum DrumStyle {
    Driving,
    FourOnFloor,
    HalfTime,
    Minimal,
    None,
}

fn profile_for(kind: MusicPresetKind) -> PresetProfile {
    match kind {
        MusicPresetKind::ChiptuneAction => PresetProfile {
            default_bpm: 142.0,
            default_root: "E4",
            default_scale: ScaleKind::NaturalMinor,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::ChipLead,
            arp: InstrumentPreset::ChipArp,
            pad: None,
            bass: InstrumentPreset::ChipTriangleBass,
            retro_drums: true,
            drum_style: DrumStyle::Driving,
            reverb: Some(ReverbSendSpec {
                room_size: 0.35,
                damp: 0.55,
                pre_delay_ms: 8.0,
                return_gain: 0.18,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 3.0,
                feedback: 0.28,
                damp: 0.45,
                ping_pong: true,
                return_gain: 0.22,
            }),
            progressions: &[&[0, 5, 6, 4], &[0, 2, 5, 6], &[0, 3, 4, 0]],
        },
        MusicPresetKind::ChiptuneAdventure => PresetProfile {
            default_bpm: 128.0,
            default_root: "C4",
            default_scale: ScaleKind::Major,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::ChipSquare25,
            arp: InstrumentPreset::ChipArp,
            pad: None,
            bass: InstrumentPreset::ChipTriangleBass,
            retro_drums: true,
            drum_style: DrumStyle::Driving,
            reverb: Some(ReverbSendSpec {
                room_size: 0.42,
                damp: 0.5,
                pre_delay_ms: 10.0,
                return_gain: 0.2,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 3.0,
                feedback: 0.25,
                damp: 0.4,
                ping_pong: true,
                return_gain: 0.2,
            }),
            progressions: &[&[0, 4, 5, 3], &[0, 3, 4, 0], &[0, 5, 3, 4]],
        },
        MusicPresetKind::DungeonAmbient => PresetProfile {
            default_bpm: 84.0,
            default_root: "D4",
            default_scale: ScaleKind::Dorian,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::FmBell,
            arp: InstrumentPreset::PluckHarp,
            pad: Some(InstrumentPreset::SynthPad),
            bass: InstrumentPreset::SynthSubBass,
            retro_drums: false,
            drum_style: DrumStyle::Minimal,
            reverb: Some(ReverbSendSpec {
                room_size: 0.82,
                damp: 0.35,
                pre_delay_ms: 18.0,
                return_gain: 0.52,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 6.0,
                feedback: 0.42,
                damp: 0.5,
                ping_pong: true,
                return_gain: 0.32,
            }),
            progressions: &[&[0, 6, 5, 0], &[0, 3, 6, 4]],
        },
        MusicPresetKind::BossSynth => PresetProfile {
            default_bpm: 138.0,
            default_root: "A3",
            default_scale: ScaleKind::HarmonicMinor,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::SynthSawLead,
            arp: InstrumentPreset::ChipArp,
            pad: Some(InstrumentPreset::StringsPad),
            bass: InstrumentPreset::FmBass,
            retro_drums: false,
            drum_style: DrumStyle::FourOnFloor,
            reverb: Some(ReverbSendSpec {
                room_size: 0.58,
                damp: 0.42,
                pre_delay_ms: 12.0,
                return_gain: 0.3,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 3.0,
                feedback: 0.36,
                damp: 0.4,
                ping_pong: true,
                return_gain: 0.28,
            }),
            progressions: &[&[0, 5, 3, 4], &[0, 6, 5, 4]],
        },
        MusicPresetKind::CozyTown => PresetProfile {
            default_bpm: 102.0,
            default_root: "G4",
            default_scale: ScaleKind::Major,
            default_bars: 8,
            swing: 0.14,
            lead: InstrumentPreset::PluckGuitar,
            arp: InstrumentPreset::FmElectricPiano,
            pad: Some(InstrumentPreset::StringsPad),
            bass: InstrumentPreset::SynthSubBass,
            retro_drums: false,
            drum_style: DrumStyle::HalfTime,
            reverb: Some(ReverbSendSpec {
                room_size: 0.55,
                damp: 0.45,
                pre_delay_ms: 14.0,
                return_gain: 0.35,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 4.0,
                feedback: 0.24,
                damp: 0.55,
                ping_pong: true,
                return_gain: 0.18,
            }),
            progressions: &[&[0, 4, 5, 3], &[0, 2, 3, 4]],
        },
        MusicPresetKind::SciFiExploration => PresetProfile {
            default_bpm: 108.0,
            default_root: "F4",
            default_scale: ScaleKind::Mixolydian,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::FmElectricPiano,
            arp: InstrumentPreset::FmBell,
            pad: Some(InstrumentPreset::SynthPad),
            bass: InstrumentPreset::FmBass,
            retro_drums: false,
            drum_style: DrumStyle::HalfTime,
            reverb: Some(ReverbSendSpec {
                room_size: 0.78,
                damp: 0.32,
                pre_delay_ms: 16.0,
                return_gain: 0.48,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 3.0,
                feedback: 0.45,
                damp: 0.42,
                ping_pong: true,
                return_gain: 0.35,
            }),
            progressions: &[&[0, 6, 3, 0], &[0, 4, 6, 3]],
        },
        MusicPresetKind::LoFiMenu => PresetProfile {
            default_bpm: 82.0,
            default_root: "D4",
            default_scale: ScaleKind::PentatonicMinor,
            default_bars: 4,
            swing: 0.22,
            lead: InstrumentPreset::FmElectricPiano,
            arp: InstrumentPreset::PluckHarp,
            pad: Some(InstrumentPreset::SynthPad),
            bass: InstrumentPreset::SynthSubBass,
            retro_drums: false,
            drum_style: DrumStyle::HalfTime,
            reverb: Some(ReverbSendSpec {
                room_size: 0.62,
                damp: 0.58,
                pre_delay_ms: 10.0,
                return_gain: 0.38,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 4.0,
                feedback: 0.3,
                damp: 0.62,
                ping_pong: true,
                return_gain: 0.22,
            }),
            progressions: &[&[0, 2, 3, 4], &[0, 3, 2, 4]],
        },
        MusicPresetKind::DarkHorror => PresetProfile {
            default_bpm: 74.0,
            default_root: "C4",
            default_scale: ScaleKind::Phrygian,
            default_bars: 8,
            swing: 0.0,
            lead: InstrumentPreset::FmBell,
            arp: InstrumentPreset::PluckHarp,
            pad: Some(InstrumentPreset::StringsPad),
            bass: InstrumentPreset::SynthSubBass,
            retro_drums: false,
            drum_style: DrumStyle::None,
            reverb: Some(ReverbSendSpec {
                room_size: 0.88,
                damp: 0.42,
                pre_delay_ms: 22.0,
                return_gain: 0.56,
            }),
            delay: Some(DelaySendSpec {
                sync_steps: 6.0,
                feedback: 0.48,
                damp: 0.55,
                ping_pong: true,
                return_gain: 0.3,
            }),
            progressions: &[&[0, 1, 0, 6], &[0, 1, 4, 0]],
        },
    }
}

fn build_drum_track(style: DrumStyle, retro: bool, bars: u32, energy: f32) -> Option<TrackSpec> {
    if matches!(style, DrumStyle::None) || energy < 0.08 {
        return None;
    }
    let kick_name = if retro { "kick_retro" } else { "kick_808" };
    let snare_name = if retro { "snare_retro" } else { "snare_modern" };
    let mut grid: HashMap<String, String> = HashMap::new();

    let (kick_pat, snare_pat, hat_pat, open_pat) = match style {
        DrumStyle::Driving => (
            "X..o..x...x..o..",
            "....X.......X...",
            "x.x.x.x.x.x.x.x.",
            "..............o.",
        ),
        DrumStyle::FourOnFloor => (
            "X...x...X...x...",
            "....X.......X..o",
            "..x...x...x...x.",
            "..o.......o.....",
        ),
        DrumStyle::HalfTime => (
            "X.....o...o.....",
            "........X.......",
            "x.o.x.o.x.o.x.o.",
            "................",
        ),
        DrumStyle::Minimal => (
            "X...............",
            "........o.......",
            "....o.......o...",
            "................",
        ),
        DrumStyle::None => return None,
    };

    let repeat_pat = |pat: &str, fill_tail: Option<&str>| -> String {
        let mut s = String::new();
        for b in 0..bars {
            if b + 1 == bars
                && let Some(tail) = fill_tail
            {
                s.push_str(tail);
            } else {
                s.push_str(pat);
            }
        }
        s
    };

    let snare_fill = match style {
        DrumStyle::Driving | DrumStyle::FourOnFloor => Some("....X.......X.xx"),
        _ => None,
    };

    grid.insert(kick_name.to_string(), repeat_pat(kick_pat, None));
    grid.insert(snare_name.to_string(), repeat_pat(snare_pat, snare_fill));
    if energy >= 0.35 {
        grid.insert("hi_hat_closed".to_string(), repeat_pat(hat_pat, None));
        if open_pat.contains('o') || open_pat.contains('x') {
            grid.insert("hi_hat_open".to_string(), repeat_pat(open_pat, None));
        }
    }

    Some(TrackSpec {
        name: Some(String::from("drums")),
        enabled: true,
        instrument: InstrumentSpec::Preset(if retro {
            InstrumentPreset::KickRetro
        } else {
            InstrumentPreset::Kick808
        }),
        gain: 0.78 * (0.65 + 0.35 * energy),
        pan: 0.0,
        reverb_send: if retro { 0.08 } else { 0.18 },
        delay_send: 0.0,
        highpass_hz: None,
        sidechain_amount: 0.0,
        notes: Vec::new(),
        drum_grid: Some(grid),
        fx: Vec::new(),
    })
}

pub fn expand_music_preset(
    preset: &MusicPresetSpec,
    sample_rate: u32,
    rng: &mut Rng,
) -> Result<MusicSpec, MusicError> {
    let profile = profile_for(preset.kind);
    let bpm = preset.bpm.unwrap_or(profile.default_bpm).clamp(40.0, 240.0);
    let root_str = preset.root.as_deref().unwrap_or(profile.default_root);
    let root_midi = parse_note_midi(root_str)?;
    let scale = preset.scale.unwrap_or(profile.default_scale);
    let bars = preset.bars.unwrap_or(profile.default_bars).clamp(1, 32);
    let energy = preset.energy.clamp(0.1, 1.0);

    let prog_idx = (rng.next_u64() as usize) % profile.progressions.len();
    let progression = profile.progressions[prog_idx];
    let steps_per_bar = 16usize;

    let mut bass_notes = Vec::new();
    let mut arp_notes = Vec::new();
    let mut pad_notes = Vec::new();
    let mut lead_notes = Vec::new();

    let bass_root = root_midi.saturating_sub(24).max(28);
    let motif_steps: [usize; 5] = [0, 3, 6, 10, 12];
    let mut motif_offsets = [0i32; 5];
    for m in &mut motif_offsets {
        let choices = [0, 1, 2, 4, -1];
        *m = choices[(rng.next_u64() as usize) % choices.len()];
    }

    for bar in 0..bars {
        let chord_deg = progression[(bar as usize) % progression.len()];
        let bar_step = (bar as usize * steps_per_bar) as f32;
        let chord = chord_midis(root_midi, scale, chord_deg, energy > 0.65);

        let b0 = scale_midi(bass_root, scale, chord_deg);
        let b_oct = (b0 + 12).min(64);
        match profile.drum_style {
            DrumStyle::Driving | DrumStyle::FourOnFloor => {
                for step in [0usize, 4, 8, 12] {
                    bass_notes.push(NoteEvent {
                        step: bar_step + step as f32,
                        note: NoteInput::Midi(b0),
                        duration_steps: 1.8,
                        velocity: 0.88,
                    });
                    if energy > 0.45 {
                        bass_notes.push(NoteEvent {
                            step: bar_step + step as f32 + 2.0,
                            note: NoteInput::Midi(b_oct),
                            duration_steps: 1.5,
                            velocity: 0.68,
                        });
                    }
                }
            }
            _ => {
                bass_notes.push(NoteEvent {
                    step: bar_step,
                    note: NoteInput::Midi(b0),
                    duration_steps: 7.5,
                    velocity: 0.82,
                });
                bass_notes.push(NoteEvent {
                    step: bar_step + 8.0,
                    note: NoteInput::Midi(scale_midi(bass_root, scale, chord_deg + 4)),
                    duration_steps: 7.5,
                    velocity: 0.72,
                });
            }
        }

        if profile.pad.is_some() {
            for &m in chord.iter().take(3) {
                pad_notes.push(NoteEvent {
                    step: bar_step,
                    note: NoteInput::Midi(m),
                    duration_steps: 15.5,
                    velocity: 0.56,
                });
            }
        }

        let arp_step_inc = if energy > 0.5 { 2 } else { 4 };
        for s in (0..steps_per_bar).step_by(arp_step_inc) {
            let idx = (s / arp_step_inc) % chord.len();
            arp_notes.push(NoteEvent {
                step: bar_step + s as f32,
                note: NoteInput::Midi(chord[idx]),
                duration_steps: arp_step_inc as f32 * 0.85,
                velocity: 0.62,
            });
        }

        for (i, &st) in motif_steps.iter().enumerate() {
            if energy < 0.4 && i % 2 == 1 {
                continue;
            }
            let vary = if bar % 2 == 1 && i == motif_steps.len() - 1 {
                2
            } else {
                0
            };
            let deg = chord_deg + motif_offsets[i] + vary;
            let midi = scale_midi(root_midi + 12, scale, deg);
            let dur = if i + 1 < motif_steps.len() {
                (motif_steps[i + 1] - st) as f32 * 0.85
            } else {
                3.2
            };
            lead_notes.push(NoteEvent {
                step: bar_step + st as f32,
                note: NoteInput::Midi(midi),
                duration_steps: dur.max(1.0),
                velocity: if i == 0 { 0.88 } else { 0.75 },
            });
        }
    }

    let mut tracks = vec![
        TrackSpec {
            name: Some(String::from("bass")),
            enabled: true,
            instrument: InstrumentSpec::Preset(profile.bass),
            gain: 0.76,
            pan: 0.0,
            reverb_send: 0.04,
            delay_send: 0.0,
            highpass_hz: None,
            sidechain_amount: 0.35,
            notes: bass_notes,
            drum_grid: None,
            fx: Vec::new(),
        },
        TrackSpec {
            name: Some(String::from("arp")),
            enabled: true,
            instrument: InstrumentSpec::Preset(profile.arp),
            gain: 0.44,
            pan: -0.22,
            reverb_send: 0.32,
            delay_send: 0.36,
            highpass_hz: Some(180.0),
            sidechain_amount: 0.25,
            notes: arp_notes,
            drum_grid: None,
            fx: Vec::new(),
        },
        TrackSpec {
            name: Some(String::from("lead")),
            enabled: true,
            instrument: InstrumentSpec::Preset(profile.lead),
            gain: 0.62,
            pan: 0.14,
            reverb_send: 0.38,
            delay_send: 0.34,
            highpass_hz: Some(160.0),
            sidechain_amount: 0.15,
            notes: lead_notes,
            drum_grid: None,
            fx: Vec::new(),
        },
    ];

    if let Some(pad_inst) = profile.pad {
        tracks.push(TrackSpec {
            name: Some(String::from("pad")),
            enabled: true,
            instrument: InstrumentSpec::Preset(pad_inst),
            gain: 0.42,
            pan: 0.0,
            reverb_send: 0.48,
            delay_send: 0.12,
            highpass_hz: Some(190.0),
            sidechain_amount: 0.3,
            notes: pad_notes,
            drum_grid: None,
            fx: Vec::new(),
        });
    }

    if let Some(drums) = build_drum_track(profile.drum_style, profile.retro_drums, bars, energy) {
        tracks.push(drums);
    }

    Ok(MusicSpec {
        sample_rate,
        bpm,
        steps_per_beat: 4,
        beats_per_bar: 4,
        swing: profile.swing,
        seed: rng.next_u64(),
        seamless_loop: true,
        preset: None,
        tracks: Vec::new(),
        sections: vec![SectionSpec {
            name: String::from("main"),
            bars,
            tracks,
        }],
        arrangement: vec![String::from("main")],
        reverb: profile.reverb,
        delay: profile.delay,
        master_fx: Vec::new(),
        normalize_target: 0.86,
    })
}
