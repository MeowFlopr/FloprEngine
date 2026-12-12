use crate::config::{EditorSettings, save_file_dialog};
use crate::hub::HubAction;
use crate::icon::Icon;
use crate::locale::tr;
use crate::studio::paint_waveform;
use crate::theme::{self, draw_primary_button, draw_tonal_button, with_alpha};
use egui::{RichText, Stroke, Vec2};
use flopr_music::{
    MusicPresetKind, MusicPresetSpec, MusicSpec, RenderedMusic, ScaleKind, render_spec,
};
use std::fs;
use std::path::{Path, PathBuf};

const ROOT_NOTES: &[&str] = &[
    "C4", "C#4", "D4", "Eb4", "E4", "F4", "F#4", "G4", "Ab4", "A4", "Bb4", "B4",
];

const SCALES: &[(ScaleKind, &str)] = &[
    (ScaleKind::NaturalMinor, "Natural Minor"),
    (ScaleKind::Major, "Major"),
    (ScaleKind::HarmonicMinor, "Harmonic Minor"),
    (ScaleKind::Dorian, "Dorian"),
    (ScaleKind::Phrygian, "Phrygian"),
    (ScaleKind::Mixolydian, "Mixolydian"),
    (ScaleKind::PentatonicMajor, "Pentatonic Major"),
    (ScaleKind::PentatonicMinor, "Pentatonic Minor"),
    (ScaleKind::Blues, "Blues"),
];

pub struct MusicStudioState {
    pub preset: MusicPresetKind,
    pub bpm: f32,
    pub bars: u32,
    pub energy: f32,
    pub root: String,
    pub scale: ScaleKind,
    pub seed: u64,
    pub seamless_loop: bool,
    pub preview_volume: f32,
    pub output_name: String,
    pub use_custom_ron: bool,
    pub custom_ron: String,
    pub rendered: Option<RenderedMusic>,
    pub status: String,
}

impl Default for MusicStudioState {
    fn default() -> Self {
        let mut s = Self {
            preset: MusicPresetKind::ChiptuneAdventure,
            bpm: 120.0,
            bars: 4,
            energy: 0.72,
            root: String::from("C4"),
            scale: ScaleKind::NaturalMinor,
            seed: 42,
            seamless_loop: true,
            preview_volume: 0.75,
            output_name: String::from("chiptune_adventure"),
            use_custom_ron: false,
            custom_ron: String::new(),
            rendered: None,
            status: String::new(),
        };
        s.sync_ron_from_controls();
        s
    }
}

impl MusicStudioState {
    pub fn build_spec(&self) -> Result<MusicSpec, String> {
        if self.use_custom_ron && !self.custom_ron.trim().is_empty() {
            return MusicSpec::from_ron(&self.custom_ron).map_err(|e| format!("RON: {e}"));
        }
        Ok(MusicSpec {
            preset: Some(MusicPresetSpec {
                kind: self.preset,
                bpm: Some(self.bpm),
                root: Some(self.root.clone()),
                scale: Some(self.scale),
                bars: Some(self.bars),
                energy: self.energy,
            }),
            seed: self.seed,
            seamless_loop: self.seamless_loop,
            ..Default::default()
        })
    }

    pub fn sync_ron_from_controls(&mut self) {
        let base = MusicSpec {
            preset: Some(MusicPresetSpec {
                kind: self.preset,
                bpm: Some(self.bpm),
                root: Some(self.root.clone()),
                scale: Some(self.scale),
                bars: Some(self.bars),
                energy: self.energy,
            }),
            seed: self.seed,
            seamless_loop: self.seamless_loop,
            ..Default::default()
        };
        let expanded = base.expand().unwrap_or(base);
        if let Ok(text) = expanded.to_ron_pretty() {
            self.custom_ron = text;
        }
    }

    pub fn generate(&mut self) -> Option<&RenderedMusic> {
        let spec = match self.build_spec() {
            Ok(s) => s,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return None;
            }
        };
        match render_spec(&spec) {
            Ok(r) => {
                self.status = format!(
                    "{:.2}s | {:.0} BPM | {} bars | peak {:.2}",
                    r.buffer.duration(),
                    r.bpm,
                    r.bars,
                    r.peak
                );
                self.rendered = Some(r);
                self.rendered.as_ref()
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
                None
            }
        }
    }

    fn save_wav_to(&mut self, path: &Path) {
        if self.rendered.is_none() {
            let _ = self.generate();
        }
        let Some(r) = self.rendered.as_ref() else {
            return;
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.status = format!("[ERR] {err}");
            return;
        }
        match r.buffer.save_wav(path) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(err) => self.status = format!("[ERR] {err}"),
        }
    }

    fn save_ron_to(&mut self, path: &Path) {
        let spec = match self.build_spec() {
            Ok(s) => s,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        let expanded = spec.expand().unwrap_or(spec);
        let ron_text = match expanded.to_ron_pretty() {
            Ok(t) => t,
            Err(err) => {
                self.status = format!("[ERR] {err}");
                return;
            }
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.status = format!("[ERR] {err}");
            return;
        }
        match fs::write(path, ron_text) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(err) => self.status = format!("[ERR] {err}"),
        }
    }
}

pub fn draw(
    ui: &mut egui::Ui,
    state: &mut MusicStudioState,
    settings: &EditorSettings,
) -> HubAction {
    let p = theme::palette();
    let mut action = HubAction::None;
    if state.rendered.is_none() && state.status.is_empty() {
        state.generate();
    }

    let card = egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, with_alpha(p.border, 120)))
        .corner_radius(14)
        .inner_margin(14);

    card.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Genre Preset:"));
            egui::ComboBox::from_id_salt("studio_music_preset")
                .selected_text(state.preset.name())
                .show_ui(ui, |ui| {
                    for &pk in MusicPresetKind::ALL {
                        if ui.selectable_label(state.preset == pk, pk.name()).clicked() {
                            state.preset = pk;
                            state.output_name = pk.name().to_string();
                            state.use_custom_ron = false;
                            state.sync_ron_from_controls();
                            state.generate();
                        }
                    }
                });

            ui.label(tr("Root:"));
            egui::ComboBox::from_id_salt("studio_music_root")
                .selected_text(&state.root)
                .show_ui(ui, |ui| {
                    for &r in ROOT_NOTES {
                        if ui.selectable_label(state.root == r, r).clicked() {
                            state.root = r.to_string();
                        }
                    }
                });

            ui.label(tr("Scale:"));
            let scale_label = SCALES
                .iter()
                .find(|(s, _)| *s == state.scale)
                .map(|(_, l)| *l)
                .unwrap_or("Natural Minor");
            egui::ComboBox::from_id_salt("studio_music_scale")
                .selected_text(scale_label)
                .show_ui(ui, |ui| {
                    for &(sk, label) in SCALES {
                        if ui.selectable_label(state.scale == sk, label).clicked() {
                            state.scale = sk;
                        }
                    }
                });
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("BPM:");
            ui.add(egui::Slider::new(&mut state.bpm, 60.0..=200.0).fixed_decimals(0));
            ui.label(tr("Bars:"));
            ui.add(egui::Slider::new(&mut state.bars, 2..=16));
            ui.label(tr("Energy:"));
            ui.add(egui::Slider::new(&mut state.energy, 0.1..=1.0).fixed_decimals(2));
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Seed:");
            ui.add(egui::DragValue::new(&mut state.seed).speed(1));
            if ui.button(tr("Randomize")).clicked() {
                state.seed = state.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) ^ 0x5A17;
                if !state.use_custom_ron {
                    state.sync_ron_from_controls();
                    if let Some(r) = state.generate() {
                        action = HubAction::PlayAudioPreview(r.buffer.clone(), state.preview_volume);
                    }
                }
            }
            ui.checkbox(&mut state.seamless_loop, tr("Seamless Loop"));
            ui.label(tr("Volume:"));
            ui.add(egui::Slider::new(&mut state.preview_volume, 0.1..=1.0).fixed_decimals(2));
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Name:"));
            ui.add(egui::TextEdit::singleline(&mut state.output_name).desired_width(180.0));
            if draw_primary_button(
                ui,
                Some(Icon::Play),
                tr("Generate & Play"),
                Vec2::new(136.0, 30.0),
                p.primary,
            )
            .clicked()
            {
                if !state.use_custom_ron {
                    state.sync_ron_from_controls();
                }
                let vol = state.preview_volume;
                if let Some(r) = state.generate() {
                    action = HubAction::PlayAudioPreview(r.buffer.clone(), vol);
                }
            }
            if draw_tonal_button(ui, Some(Icon::Play), tr("Play"), Vec2::new(76.0, 30.0)).clicked()
                && let Some(r) = &state.rendered
            {
                action = HubAction::PlayAudioPreview(r.buffer.clone(), state.preview_volume);
            }
            if draw_tonal_button(ui, Some(Icon::Stop), tr("Stop"), Vec2::new(76.0, 30.0)).clicked()
            {
                action = HubAction::StopAudioPreview;
            }
            let music_dir = PathBuf::from(&settings.exports_dir).join("music");
            let stem = sanitize_stem(&state.output_name, "track");
            if draw_tonal_button(ui, Some(Icon::Save), tr("Save .wav"), Vec2::new(98.0, 30.0))
                .clicked()
            {
                state.save_wav_to(&music_dir.join(format!("{stem}.wav")));
            }
            if draw_tonal_button(ui, None, tr("Export .wav As..."), Vec2::new(124.0, 30.0))
                .clicked()
                && let Some(chosen) =
                    save_file_dialog(&music_dir, &format!("{stem}.wav"), "WAV Audio", &["wav"])
            {
                state.save_wav_to(&chosen);
            }
            if draw_tonal_button(ui, None, tr("Save .music.ron"), Vec2::new(118.0, 30.0)).clicked()
            {
                state.save_ron_to(&music_dir.join(format!("{stem}.music.ron")));
            }
        });

        ui.add_space(10.0);
        if let Some(r) = &state.rendered {
            paint_waveform(ui, &r.buffer, 96.0);
        }
        if !state.status.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&state.status).small().color(p.muted));
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut state.use_custom_ron, tr("Edit Custom .music.ron"));
            if ui.small_button(tr("Sync RON from Preset")).clicked() {
                state.sync_ron_from_controls();
            }
        });
        if state.use_custom_ron {
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("studio_music_ron_scroll")
                .max_height(220.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut state.custom_ron)
                            .code_editor()
                            .desired_rows(12)
                            .desired_width(f32::INFINITY),
                    );
                });
        }
    });

    action
}

fn sanitize_stem(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_studio_generates_from_preset() {
        let mut state = MusicStudioState::default();
        state.bars = 2;
        let rendered = state.generate().expect("render music preset");
        assert!(rendered.buffer.duration() > 1.0);
        assert!(rendered.peak > 0.01);
    }
}
