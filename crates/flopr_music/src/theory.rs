use crate::MusicError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScaleKind {
    #[default]
    NaturalMinor,
    Major,
    HarmonicMinor,
    Dorian,
    Phrygian,
    Mixolydian,
    PentatonicMajor,
    PentatonicMinor,
    Blues,
}

impl ScaleKind {
    pub fn intervals(self) -> &'static [i32] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::NaturalMinor => &[0, 2, 3, 5, 7, 8, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::PentatonicMajor => &[0, 2, 4, 7, 9],
            Self::PentatonicMinor => &[0, 3, 5, 7, 10],
            Self::Blues => &[0, 3, 5, 6, 7, 10],
        }
    }
}

pub fn parse_note_midi(input: &str) -> Result<u8, MusicError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(MusicError::InvalidNote(input.to_string()));
    }
    let bytes = s.as_bytes();
    let base = match (bytes[0] as char).to_ascii_uppercase() {
        'C' => 0i32,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return Err(MusicError::InvalidNote(input.to_string())),
    };
    let mut idx = 1usize;
    let mut acc = 0i32;
    while idx < bytes.len() {
        match bytes[idx] as char {
            '#' => {
                acc += 1;
                idx += 1;
            }
            'b' => {
                acc -= 1;
                idx += 1;
            }
            _ => break,
        }
    }
    let oct_str = &s[idx..];
    let octave: i32 = if oct_str.is_empty() {
        4
    } else {
        oct_str
            .parse()
            .map_err(|_| MusicError::InvalidNote(input.to_string()))?
    };
    let midi = (octave + 1) * 12 + base + acc;
    if !(0..=127).contains(&midi) {
        return Err(MusicError::InvalidNote(input.to_string()));
    }
    Ok(midi as u8)
}

pub fn midi_to_hz(midi: u8) -> f32 {
    440.0 * 2.0_f32.powf((midi as f32 - 69.0) / 12.0)
}

pub fn scale_midi(root_midi: u8, scale: ScaleKind, degree: i32) -> u8 {
    let iv = scale.intervals();
    let len = iv.len() as i32;
    let oct = degree.div_euclid(len);
    let idx = degree.rem_euclid(len) as usize;
    let raw = root_midi as i32 + oct * 12 + iv[idx];
    raw.clamp(0, 127) as u8
}

pub fn chord_midis(root_midi: u8, scale: ScaleKind, degree: i32, seventh: bool) -> Vec<u8> {
    let mut out = vec![
        scale_midi(root_midi, scale, degree),
        scale_midi(root_midi, scale, degree + 2),
        scale_midi(root_midi, scale, degree + 4),
    ];
    if seventh {
        out.push(scale_midi(root_midi, scale, degree + 6));
    }
    out
}
