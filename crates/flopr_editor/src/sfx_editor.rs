use crate::locale::tr;
use crate::{ACCENT, BORDER, EditorApp, MUTED, PRIMARY};
use egui::{Color32, RichText, Stroke, Vec2};
use flopr_core::LogLevel;
use flopr_sfx::{
    CurveSpec, DistortionMode, EffectSpec, FilterMode, FilterSpec, LayerSpec, ModalMaterial,
    NoiseColor, PresetKind, PresetSpec, RenderedSfx, SfxSpec, SfxStyle, SourceSpec, SurfaceKind,
    WaveKind, render_spec, render_variations,
};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SfxEditorTab {
    Layers,
    MasterFx,
}

pub(crate) struct SfxEditorState {
    pub(crate) open: bool,
    pub(crate) spec: SfxSpec,
    pub(crate) active_preset: PresetKind,
    pub(crate) style: SfxStyle,
    pub(crate) surface: SurfaceKind,
    pub(crate) metallic: bool,
    pub(crate) active_layer: usize,
    pub(crate) active_tab: SfxEditorTab,
    pub(crate) mutate_amount: f32,
    pub(crate) preview_volume: f32,
    pub(crate) auto_play: bool,
    pub(crate) save_path: String,
    pub(crate) status: String,
    pub(crate) rendered: Option<RenderedSfx>,
    pub(crate) dirty: bool,
    pub(crate) undo_stack: Vec<SfxSpec>,
    pub(crate) redo_stack: Vec<SfxSpec>,
}

impl Default for SfxEditorState {
    fn default() -> Self {
        let base = SfxSpec::from_preset_styled(PresetKind::Laser, SfxStyle::Modern, 1337);
        let spec = base.expand().unwrap_or(base);
        let mut state = Self {
            open: false,
            spec,
            active_preset: PresetKind::Laser,
            style: SfxStyle::Modern,
            surface: SurfaceKind::Stone,
            metallic: false,
            active_layer: 0,
            active_tab: SfxEditorTab::Layers,
            mutate_amount: 0.28,
            preview_volume: 0.85,
            auto_play: true,
            save_path: String::from("assets/audio/laser.wav"),
            status: String::new(),
            rendered: None,
            dirty: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        state.ensure_rendered();
        state
    }
}

impl SfxEditorState {
    pub(crate) fn push_undo(&mut self) {
        self.undo_stack.push(self.spec.clone());
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub(crate) fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.spec.clone());
            self.spec = prev;
            self.clamp_active_layer();
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub(crate) fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.spec.clone());
            self.spec = next;
            self.clamp_active_layer();
            self.dirty = true;
            true
        } else {
            false
        }
    }

    fn clamp_active_layer(&mut self) {
        if self.spec.layers.is_empty() {
            self.active_layer = 0;
        } else if self.active_layer >= self.spec.layers.len() {
            self.active_layer = self.spec.layers.len() - 1;
        }
    }

    pub(crate) fn ensure_rendered(&mut self) {
        if !self.dirty && self.rendered.is_some() {
            return;
        }
        match render_spec(&self.spec) {
            Ok(r) => {
                self.rendered = Some(r);
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
            }
        }
        self.dirty = false;
    }

    pub(crate) fn apply_preset(&mut self, kind: PresetKind) {
        self.push_undo();
        self.active_preset = kind;
        let mut base = SfxSpec {
            sample_rate: self.spec.sample_rate,
            seed: self.spec.seed,
            variation: self.spec.variation,
            preset: Some(PresetSpec {
                kind,
                style: self.style,
                duration: None,
                pitch_hz: None,
                intensity: 1.0,
                metallic: self.metallic,
                surface: self.surface,
            }),
            layers: Vec::new(),
            master_fx: Vec::new(),
            normalize_target: self.spec.normalize_target,
            soft_limit: self.spec.soft_limit,
        };
        if let Ok(expanded) = base.expand() {
            base = expanded;
        }
        self.spec = base;
        self.active_layer = 0;
        let lower = self.save_path.trim().to_ascii_lowercase();
        let is_preset_path = lower == "assets/audio/new_sfx.wav"
            || PresetKind::ALL
                .iter()
                .any(|p| lower == format!("assets/audio/{}.wav", p.name()));
        if is_preset_path {
            self.save_path = format!("assets/audio/{}.wav", kind.name());
        }
        self.status = format!("Preset: {}", kind.name());
        self.dirty = true;
        self.ensure_rendered();
    }

    pub(crate) fn mutate_current(&mut self) {
        self.push_undo();
        let next_seed = self.spec.seed.wrapping_add(1);
        match self.spec.mutate(next_seed, self.mutate_amount) {
            Ok(mutated) => {
                self.spec = mutated;
                self.clamp_active_layer();
                self.status = format!("Mutated (seed {})", self.spec.seed);
                self.dirty = true;
                self.ensure_rendered();
            }
            Err(err) => {
                self.status = format!("[ERR] {err}");
            }
        }
    }

    pub(crate) fn reroll_seed(&mut self) {
        self.push_undo();
        self.spec.seed = self
            .spec
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1);
        self.status = format!("Seed: {}", self.spec.seed);
        self.dirty = true;
        self.ensure_rendered();
    }

    pub(crate) fn load_from_ron(&mut self, full_path: &Path, rel_path: &str) -> Result<(), String> {
        let text = fs::read_to_string(full_path).map_err(|e| e.to_string())?;
        let parsed = SfxSpec::from_ron(&text).map_err(|e| e.to_string())?;
        let expanded = parsed.expand().map_err(|e| e.to_string())?;
        self.push_undo();
        self.spec = expanded;
        self.active_layer = 0;
        self.save_path = rel_path.replace('\\', "/");
        self.status = format!("Loaded {}", self.save_path);
        self.dirty = true;
        self.ensure_rendered();
        Ok(())
    }
}

fn preset_label(kind: PresetKind) -> &'static str {
    match kind {
        PresetKind::Laser => "Laser",
        PresetKind::Explosion => "Explosion",
        PresetKind::Jump => "Jump",
        PresetKind::Coin => "Coin",
        PresetKind::Hit => "Hit",
        PresetKind::Powerup => "Powerup",
        PresetKind::UiClick => "UI Click",
        PresetKind::UiConfirm => "UI Confirm",
        PresetKind::UiCancel => "UI Cancel",
        PresetKind::Footstep => "Footstep",
        PresetKind::Sword => "Sword",
        PresetKind::Gunshot => "Gunshot",
        PresetKind::Magic => "Magic",
        PresetKind::Glitch => "Glitch",
        PresetKind::Pickup => "Pickup",
        PresetKind::Whoosh => "Whoosh",
    }
}

fn surface_label(surface: SurfaceKind) -> &'static str {
    match surface {
        SurfaceKind::Grass => "Grass",
        SurfaceKind::Stone => "Stone",
        SurfaceKind::Metal => "Metal",
        SurfaceKind::Wood => "Wood",
        SurfaceKind::Dirt => "Dirt",
        SurfaceKind::Snow => "Snow",
    }
}

fn wave_label(w: WaveKind) -> &'static str {
    match w {
        WaveKind::Sine => "Sine",
        WaveKind::Saw => "Saw",
        WaveKind::Square => "Square",
        WaveKind::Triangle => "Triangle",
    }
}

fn noise_label(c: NoiseColor) -> &'static str {
    match c {
        NoiseColor::White => "White",
        NoiseColor::Pink => "Pink",
        NoiseColor::Brown => "Brown",
        NoiseColor::Lfsr => "LFSR",
    }
}

fn modal_label(m: ModalMaterial) -> &'static str {
    match m {
        ModalMaterial::Metal => "Metal",
        ModalMaterial::Wood => "Wood",
        ModalMaterial::Stone => "Stone",
        ModalMaterial::Glass => "Glass",
        ModalMaterial::Coin => "Coin",
        ModalMaterial::Bell => "Bell",
        ModalMaterial::Drum => "Drum",
    }
}

fn filter_mode_label(m: FilterMode) -> &'static str {
    match m {
        FilterMode::Lowpass => "Lowpass",
        FilterMode::Highpass => "Highpass",
        FilterMode::Bandpass => "Bandpass",
        FilterMode::Notch => "Notch",
        FilterMode::LowShelf => "LowShelf",
        FilterMode::HighShelf => "HighShelf",
    }
}

fn distortion_mode_label(m: DistortionMode) -> &'static str {
    match m {
        DistortionMode::Tanh => "Tanh",
        DistortionMode::SoftClip => "SoftClip",
        DistortionMode::HardClip => "HardClip",
        DistortionMode::Fold => "Fold",
        DistortionMode::Asymmetric => "Asymmetric",
    }
}

fn source_kind_label(s: &SourceSpec) -> &'static str {
    match s {
        SourceSpec::Osc { .. } => "Osc",
        SourceSpec::Noise { .. } => "Noise",
        SourceSpec::Fm { .. } => "FM",
        SourceSpec::Modal { .. } => "Modal",
        SourceSpec::Pluck { .. } => "Pluck",
        SourceSpec::Arpeggio { .. } => "Arpeggio",
    }
}

fn curve_kind_label(c: &CurveSpec) -> &'static str {
    match c {
        CurveSpec::Constant(_) => "Constant",
        CurveSpec::Linear { .. } => "Linear",
        CurveSpec::Exp { .. } => "Exp",
        CurveSpec::Pow { .. } => "Pow",
        CurveSpec::Adsr { .. } => "ADSR",
        CurveSpec::Percussive { .. } => "Percussive",
        CurveSpec::Keyframes(_) => "Keyframes",
    }
}

fn default_source_for_kind(kind: &str) -> SourceSpec {
    match kind {
        "Noise" => SourceSpec::Noise {
            color: NoiseColor::Pink,
            lfsr_rate_hz: 12_000.0,
            lfsr_short: false,
            stereo: true,
        },
        "FM" => SourceSpec::Fm {
            carrier_freq: CurveSpec::Exp {
                start: 660.0,
                end: 220.0,
            },
            mod_ratio: 2.0,
            mod_index: CurveSpec::Exp {
                start: 3.0,
                end: 0.2,
            },
            feedback: 0.15,
            stereo_detune_cents: 6.0,
        },
        "Modal" => SourceSpec::Modal {
            material: ModalMaterial::Metal,
            base_freq: 440.0,
            decay: 0.25,
            damping: 0.35,
            brightness: 1.0,
            exciter_ms: 4.0,
        },
        "Pluck" => SourceSpec::Pluck {
            freq: 440.0,
            decay: 0.992,
            damping: 0.25,
            pick_position: 0.28,
            brightness: 0.7,
        },
        "Arpeggio" => SourceSpec::Arpeggio {
            wave: WaveKind::Square,
            notes_hz: vec![523.25, 659.25, 783.99, 1046.5],
            step_sec: 0.055,
            duty: 0.5,
            note_decay: 4.0,
            stereo_spread: 0.35,
        },
        _ => SourceSpec::Osc {
            wave: WaveKind::Saw,
            freq: CurveSpec::Exp {
                start: 520.0,
                end: 130.0,
            },
            duty: CurveSpec::Constant(0.5),
            voices: 2,
            detune_cents: 8.0,
            stereo_spread: 0.25,
            sub_gain: 0.0,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn edit_curve_ui(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    curve: &mut CurveSpec,
    min_val: f32,
    max_val: f32,
    speed: f32,
    allow_adsr: bool,
) -> (bool, bool) {
    let mut changed = false;
    let mut discrete = false;

    ui.horizontal(|ui| {
        ui.label(label);
        let cur = curve_kind_label(curve);
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(cur)
            .width(96.0)
            .show_ui(ui, |ui| {
                let choices: &[&str] = if allow_adsr {
                    &[
                        "Constant",
                        "Linear",
                        "Exp",
                        "Pow",
                        "ADSR",
                        "Percussive",
                        "Keyframes",
                    ]
                } else {
                    &["Constant", "Linear", "Exp", "Pow", "Keyframes"]
                };
                for &choice in choices {
                    if ui.selectable_label(cur == choice, choice).clicked() && cur != choice {
                        let lo = min_val.max(1e-3);
                        let mid = ((lo + max_val) * 0.5).clamp(min_val, max_val);
                        *curve = match choice {
                            "Constant" => CurveSpec::Constant(mid),
                            "Linear" => CurveSpec::Linear {
                                start: mid,
                                end: lo,
                            },
                            "Exp" => CurveSpec::Exp {
                                start: mid.max(1.0),
                                end: lo.max(1.0),
                            },
                            "Pow" => CurveSpec::Pow {
                                start: mid,
                                end: lo,
                                power: 0.7,
                            },
                            "ADSR" => CurveSpec::Adsr {
                                attack: 0.005,
                                decay: 0.06,
                                sustain: 0.6,
                                release: 0.1,
                            },
                            "Percussive" => CurveSpec::Percussive {
                                attack: 0.002,
                                decay_rate: 12.0,
                            },
                            _ => CurveSpec::Keyframes(vec![(0.0, lo), (0.4, mid), (1.0, lo)]),
                        };
                        changed = true;
                        discrete = true;
                    }
                }
            });

        match curve {
            CurveSpec::Constant(v) => {
                let r = ui.add(
                    egui::DragValue::new(v)
                        .speed(speed)
                        .range(min_val..=max_val),
                );
                changed |= r.changed();
                discrete |= r.drag_stopped();
            }
            CurveSpec::Linear { start, end } => {
                let r1 = ui.add(
                    egui::DragValue::new(start)
                        .speed(speed)
                        .range(min_val..=max_val)
                        .prefix("from "),
                );
                let r2 = ui.add(
                    egui::DragValue::new(end)
                        .speed(speed)
                        .range(min_val..=max_val)
                        .prefix("to "),
                );
                changed |= r1.changed() || r2.changed();
                discrete |= r1.drag_stopped() || r2.drag_stopped();
            }
            CurveSpec::Exp { start, end } => {
                let lo = min_val.max(0.01);
                let r1 = ui.add(
                    egui::DragValue::new(start)
                        .speed(speed)
                        .range(lo..=max_val)
                        .prefix("from "),
                );
                let r2 = ui.add(
                    egui::DragValue::new(end)
                        .speed(speed)
                        .range(lo..=max_val)
                        .prefix("to "),
                );
                changed |= r1.changed() || r2.changed();
                discrete |= r1.drag_stopped() || r2.drag_stopped();
            }
            CurveSpec::Pow { start, end, power } => {
                let r1 = ui.add(
                    egui::DragValue::new(start)
                        .speed(speed)
                        .range(min_val..=max_val)
                        .prefix("from "),
                );
                let r2 = ui.add(
                    egui::DragValue::new(end)
                        .speed(speed)
                        .range(min_val..=max_val)
                        .prefix("to "),
                );
                let r3 = ui.add(
                    egui::DragValue::new(power)
                        .speed(0.05)
                        .range(0.1..=4.0)
                        .prefix("pow "),
                );
                changed |= r1.changed() || r2.changed() || r3.changed();
                discrete |= r1.drag_stopped() || r2.drag_stopped() || r3.drag_stopped();
            }
            CurveSpec::Adsr {
                attack,
                decay,
                sustain,
                release,
            } => {
                let r1 = ui.add(
                    egui::DragValue::new(attack)
                        .speed(0.002)
                        .range(0.0005..=2.0)
                        .prefix("A "),
                );
                let r2 = ui.add(
                    egui::DragValue::new(decay)
                        .speed(0.005)
                        .range(0.001..=2.0)
                        .prefix("D "),
                );
                let r3 = ui.add(
                    egui::DragValue::new(sustain)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("S "),
                );
                let r4 = ui.add(
                    egui::DragValue::new(release)
                        .speed(0.005)
                        .range(0.001..=3.0)
                        .prefix("R "),
                );
                changed |= r1.changed() || r2.changed() || r3.changed() || r4.changed();
                discrete |= r1.drag_stopped()
                    || r2.drag_stopped()
                    || r3.drag_stopped()
                    || r4.drag_stopped();
            }
            CurveSpec::Percussive { attack, decay_rate } => {
                let r1 = ui.add(
                    egui::DragValue::new(attack)
                        .speed(0.001)
                        .range(0.0005..=0.5)
                        .prefix("Atk "),
                );
                let r2 = ui.add(
                    egui::DragValue::new(decay_rate)
                        .speed(0.5)
                        .range(0.5..=200.0)
                        .prefix("Rate "),
                );
                changed |= r1.changed() || r2.changed();
                discrete |= r1.drag_stopped() || r2.drag_stopped();
            }
            CurveSpec::Keyframes(pts) => {
                if ui.small_button("+Pt").clicked() {
                    pts.push((1.0, min_val));
                    changed = true;
                    discrete = true;
                }
                let mut remove_idx = None;
                for (idx, (t, v)) in pts.iter_mut().enumerate() {
                    let rt = ui.add(egui::DragValue::new(t).speed(0.02).range(0.0..=1.0));
                    let rv = ui.add(
                        egui::DragValue::new(v)
                            .speed(speed)
                            .range(min_val..=max_val),
                    );
                    changed |= rt.changed() || rv.changed();
                    discrete |= rt.drag_stopped() || rv.drag_stopped();
                    if ui.small_button("x").clicked() {
                        remove_idx = Some(idx);
                    }
                }
                if let Some(i) = remove_idx
                    && pts.len() > 1
                {
                    pts.remove(i);
                    changed = true;
                    discrete = true;
                }
            }
        }
    });

    (changed, discrete)
}

fn edit_filter_ui(ui: &mut egui::Ui, id_salt: &str, f: &mut FilterSpec) -> (bool, bool) {
    let mut changed = false;
    let mut discrete = false;

    ui.horizontal(|ui| {
        ui.label("Mode:");
        egui::ComboBox::from_id_salt(format!("{id_salt}_mode"))
            .selected_text(filter_mode_label(f.mode))
            .width(96.0)
            .show_ui(ui, |ui| {
                for m in [
                    FilterMode::Lowpass,
                    FilterMode::Highpass,
                    FilterMode::Bandpass,
                    FilterMode::Notch,
                    FilterMode::LowShelf,
                    FilterMode::HighShelf,
                ] {
                    if ui
                        .selectable_label(f.mode == m, filter_mode_label(m))
                        .clicked()
                    {
                        f.mode = m;
                        changed = true;
                        discrete = true;
                    }
                }
            });
        let rq = ui.add(
            egui::DragValue::new(&mut f.q)
                .speed(0.05)
                .range(0.4..=12.0)
                .prefix("Q "),
        );
        changed |= rq.changed();
        discrete |= rq.drag_stopped();

        if matches!(f.mode, FilterMode::LowShelf | FilterMode::HighShelf) {
            let rg = ui.add(
                egui::DragValue::new(&mut f.gain_db)
                    .speed(0.25)
                    .range(-18.0..=18.0)
                    .suffix(" dB"),
            );
            changed |= rg.changed();
            discrete |= rg.drag_stopped();
        }
    });

    let (c_ch, c_disc) = edit_curve_ui(
        ui,
        &format!("{id_salt}_cutoff"),
        "Cutoff (Hz):",
        &mut f.cutoff,
        40.0,
        18_000.0,
        25.0,
        false,
    );
    (changed || c_ch, discrete || c_disc)
}

fn edit_layer_source_ui(ui: &mut egui::Ui, layer_idx: usize, source: &mut SourceSpec) -> (bool, bool) {
    let mut changed = false;
    let mut discrete = false;

    ui.horizontal(|ui| {
        ui.label("Source:");
        let cur = source_kind_label(source);
        egui::ComboBox::from_id_salt(format!("sfx_src_{layer_idx}"))
            .selected_text(cur)
            .width(105.0)
            .show_ui(ui, |ui| {
                for kind in ["Osc", "Noise", "FM", "Modal", "Pluck", "Arpeggio"] {
                    if ui.selectable_label(cur == kind, kind).clicked() && cur != kind {
                        *source = default_source_for_kind(kind);
                        changed = true;
                        discrete = true;
                    }
                }
            });
    });

    match source {
        SourceSpec::Osc {
            wave,
            freq,
            duty,
            voices,
            detune_cents,
            stereo_spread,
            sub_gain,
        } => {
            ui.horizontal(|ui| {
                ui.label("Wave:");
                for w in [
                    WaveKind::Sine,
                    WaveKind::Saw,
                    WaveKind::Square,
                    WaveKind::Triangle,
                ] {
                    if ui.selectable_label(*wave == w, wave_label(w)).clicked() {
                        *wave = w;
                        changed = true;
                        discrete = true;
                    }
                }
            });
            let (f_ch, f_disc) = edit_curve_ui(
                ui,
                &format!("osc_freq_{layer_idx}"),
                "Freq (Hz):",
                freq,
                20.0,
                10_000.0,
                10.0,
                false,
            );
            changed |= f_ch;
            discrete |= f_disc;

            if *wave == WaveKind::Square {
                let (d_ch, d_disc) = edit_curve_ui(
                    ui,
                    &format!("osc_duty_{layer_idx}"),
                    "Duty:",
                    duty,
                    0.05,
                    0.95,
                    0.01,
                    false,
                );
                changed |= d_ch;
                discrete |= d_disc;
            }

            ui.horizontal(|ui| {
                let rv = ui.add(
                    egui::DragValue::new(voices)
                        .speed(0.1)
                        .range(1..=7)
                        .prefix("Voices "),
                );
                let rd = ui.add(
                    egui::DragValue::new(detune_cents)
                        .speed(0.5)
                        .range(0.0..=50.0)
                        .prefix("Detune "),
                );
                let rs = ui.add(
                    egui::DragValue::new(stereo_spread)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Spread "),
                );
                let rsub = ui.add(
                    egui::DragValue::new(sub_gain)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Sub "),
                );
                changed |= rv.changed() || rd.changed() || rs.changed() || rsub.changed();
                discrete |=
                    rv.drag_stopped() || rd.drag_stopped() || rs.drag_stopped() || rsub.drag_stopped();
            });
        }
        SourceSpec::Noise {
            color,
            lfsr_rate_hz,
            lfsr_short,
            stereo,
        } => {
            ui.horizontal(|ui| {
                ui.label(tr("Color:"));
                for c in [
                    NoiseColor::White,
                    NoiseColor::Pink,
                    NoiseColor::Brown,
                    NoiseColor::Lfsr,
                ] {
                    if ui.selectable_label(*color == c, noise_label(c)).clicked() {
                        *color = c;
                        changed = true;
                        discrete = true;
                    }
                }
                if ui.checkbox(stereo, "Stereo").changed() {
                    changed = true;
                    discrete = true;
                }
            });
            if *color == NoiseColor::Lfsr {
                ui.horizontal(|ui| {
                    let rr = ui.add(
                        egui::DragValue::new(lfsr_rate_hz)
                            .speed(100.0)
                            .range(200.0..=44_100.0)
                            .prefix("Clock Hz "),
                    );
                    changed |= rr.changed();
                    discrete |= rr.drag_stopped();
                    if ui.checkbox(lfsr_short, "Short Mode").changed() {
                        changed = true;
                        discrete = true;
                    }
                });
            }
        }
        SourceSpec::Fm {
            carrier_freq,
            mod_ratio,
            mod_index,
            feedback,
            stereo_detune_cents,
        } => {
            let (c_ch, c_disc) = edit_curve_ui(
                ui,
                &format!("fm_car_{layer_idx}"),
                "Carrier (Hz):",
                carrier_freq,
                20.0,
                10_000.0,
                10.0,
                false,
            );
            let (i_ch, i_disc) = edit_curve_ui(
                ui,
                &format!("fm_idx_{layer_idx}"),
                "Mod Index:",
                mod_index,
                0.0,
                16.0,
                0.1,
                false,
            );
            changed |= c_ch || i_ch;
            discrete |= c_disc || i_disc;

            ui.horizontal(|ui| {
                let rr = ui.add(
                    egui::DragValue::new(mod_ratio)
                        .speed(0.05)
                        .range(0.1..=12.0)
                        .prefix("Ratio "),
                );
                let rfb = ui.add(
                    egui::DragValue::new(feedback)
                        .speed(0.02)
                        .range(-1.2..=1.2)
                        .prefix("Feedback "),
                );
                let rdt = ui.add(
                    egui::DragValue::new(stereo_detune_cents)
                        .speed(0.5)
                        .range(0.0..=30.0)
                        .prefix("Detune "),
                );
                changed |= rr.changed() || rfb.changed() || rdt.changed();
                discrete |= rr.drag_stopped() || rfb.drag_stopped() || rdt.drag_stopped();
            });
        }
        SourceSpec::Modal {
            material,
            base_freq,
            decay,
            damping,
            brightness,
            exciter_ms,
        } => {
            ui.horizontal(|ui| {
                ui.label(tr("Material:"));
                egui::ComboBox::from_id_salt(format!("modal_mat_{layer_idx}"))
                    .selected_text(modal_label(*material))
                    .width(96.0)
                    .show_ui(ui, |ui| {
                        for m in [
                            ModalMaterial::Metal,
                            ModalMaterial::Wood,
                            ModalMaterial::Stone,
                            ModalMaterial::Glass,
                            ModalMaterial::Coin,
                            ModalMaterial::Bell,
                            ModalMaterial::Drum,
                        ] {
                            if ui
                                .selectable_label(*material == m, modal_label(m))
                                .clicked()
                            {
                                *material = m;
                                changed = true;
                                discrete = true;
                            }
                        }
                    });
                let rf = ui.add(
                    egui::DragValue::new(base_freq)
                        .speed(5.0)
                        .range(40.0..=6000.0)
                        .prefix("Freq "),
                );
                let rd = ui.add(
                    egui::DragValue::new(decay)
                        .speed(0.01)
                        .range(0.015..=3.0)
                        .prefix("Decay "),
                );
                changed |= rf.changed() || rd.changed();
                discrete |= rf.drag_stopped() || rd.drag_stopped();
            });
            ui.horizontal(|ui| {
                let rdp = ui.add(
                    egui::DragValue::new(damping)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Damp "),
                );
                let rbr = ui.add(
                    egui::DragValue::new(brightness)
                        .speed(0.02)
                        .range(0.1..=2.0)
                        .prefix("Bright "),
                );
                let rex = ui.add(
                    egui::DragValue::new(exciter_ms)
                        .speed(0.2)
                        .range(0.5..=25.0)
                        .prefix("Exc ms "),
                );
                changed |= rdp.changed() || rbr.changed() || rex.changed();
                discrete |= rdp.drag_stopped() || rbr.drag_stopped() || rex.drag_stopped();
            });
        }
        SourceSpec::Pluck {
            freq,
            decay,
            damping,
            pick_position,
            brightness,
        } => {
            ui.horizontal(|ui| {
                let rf = ui.add(
                    egui::DragValue::new(freq)
                        .speed(5.0)
                        .range(40.0..=6000.0)
                        .prefix("Freq "),
                );
                let rd = ui.add(
                    egui::DragValue::new(decay)
                        .speed(0.001)
                        .range(0.85..=0.999)
                        .prefix("Decay "),
                );
                let rdp = ui.add(
                    egui::DragValue::new(damping)
                        .speed(0.02)
                        .range(0.02..=0.92)
                        .prefix("Damp "),
                );
                changed |= rf.changed() || rd.changed() || rdp.changed();
                discrete |= rf.drag_stopped() || rd.drag_stopped() || rdp.drag_stopped();
            });
            ui.horizontal(|ui| {
                let rp = ui.add(
                    egui::DragValue::new(pick_position)
                        .speed(0.02)
                        .range(0.05..=0.95)
                        .prefix(tr("Pick ")),
                );
                let rbr = ui.add(
                    egui::DragValue::new(brightness)
                        .speed(0.02)
                        .range(0.05..=0.99)
                        .prefix("Bright "),
                );
                changed |= rp.changed() || rbr.changed();
                discrete |= rp.drag_stopped() || rbr.drag_stopped();
            });
        }
        SourceSpec::Arpeggio {
            wave,
            notes_hz,
            step_sec,
            duty,
            note_decay,
            stereo_spread,
        } => {
            ui.horizontal(|ui| {
                ui.label("Wave:");
                for w in [
                    WaveKind::Sine,
                    WaveKind::Saw,
                    WaveKind::Square,
                    WaveKind::Triangle,
                ] {
                    if ui.selectable_label(*wave == w, wave_label(w)).clicked() {
                        *wave = w;
                        changed = true;
                        discrete = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                let rs = ui.add(
                    egui::DragValue::new(step_sec)
                        .speed(0.002)
                        .range(0.01..=0.4)
                        .prefix("Step s "),
                );
                let rdu = ui.add(
                    egui::DragValue::new(duty)
                        .speed(0.02)
                        .range(0.05..=0.95)
                        .prefix("Duty "),
                );
                let rnd = ui.add(
                    egui::DragValue::new(note_decay)
                        .speed(0.2)
                        .range(0.0..=20.0)
                        .prefix("Decay "),
                );
                let rsp = ui.add(
                    egui::DragValue::new(stereo_spread)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Spread "),
                );
                changed |= rs.changed() || rdu.changed() || rnd.changed() || rsp.changed();
                discrete |=
                    rs.drag_stopped() || rdu.drag_stopped() || rnd.drag_stopped() || rsp.drag_stopped();
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Notes (Hz):");
                let mut remove_idx = None;
                let note_count = notes_hz.len();
                for (idx, note) in notes_hz.iter_mut().enumerate() {
                    let rn = ui.add(egui::DragValue::new(note).speed(4.0).range(30.0..=8000.0));
                    changed |= rn.changed();
                    discrete |= rn.drag_stopped();
                    if note_count > 1 && ui.small_button("x").clicked() {
                        remove_idx = Some(idx);
                    }
                }
                if let Some(i) = remove_idx {
                    notes_hz.remove(i);
                    changed = true;
                    discrete = true;
                }
                if ui.small_button("+Note").clicked() {
                    let next = notes_hz.last().copied().unwrap_or(440.0) * 1.25;
                    notes_hz.push(next.min(8000.0));
                    changed = true;
                    discrete = true;
                }
            });
        }
    }

    (changed, discrete)
}

fn edit_effect_ui(ui: &mut egui::Ui, id_salt: &str, fx: &mut EffectSpec) -> (bool, bool) {
    let mut changed = false;
    let mut discrete = false;
    match fx {
        EffectSpec::Filter(f) => {
            let (c, d) = edit_filter_ui(ui, id_salt, f);
            changed |= c;
            discrete |= d;
        }
        EffectSpec::Distortion { mode, drive, mix } => {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(format!("{id_salt}_dist"))
                    .selected_text(distortion_mode_label(*mode))
                    .width(105.0)
                    .show_ui(ui, |ui| {
                        for m in [
                            DistortionMode::Tanh,
                            DistortionMode::SoftClip,
                            DistortionMode::HardClip,
                            DistortionMode::Fold,
                            DistortionMode::Asymmetric,
                        ] {
                            if ui
                                .selectable_label(*mode == m, distortion_mode_label(m))
                                .clicked()
                            {
                                *mode = m;
                                changed = true;
                                discrete = true;
                            }
                        }
                    });
                let rd = ui.add(
                    egui::DragValue::new(drive)
                        .speed(0.05)
                        .range(0.1..=16.0)
                        .prefix("Drive "),
                );
                let rm = ui.add(
                    egui::DragValue::new(mix)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Mix "),
                );
                changed |= rd.changed() || rm.changed();
                discrete |= rd.drag_stopped() || rm.drag_stopped();
            });
        }
        EffectSpec::Bitcrush {
            bits,
            downsample,
            mix,
        } => {
            ui.horizontal(|ui| {
                let rb = ui.add(
                    egui::DragValue::new(bits)
                        .speed(0.2)
                        .range(1..=16)
                        .prefix("Bits "),
                );
                let rds = ui.add(
                    egui::DragValue::new(downsample)
                        .speed(0.2)
                        .range(1..=16)
                        .prefix("Down "),
                );
                let rm = ui.add(
                    egui::DragValue::new(mix)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Mix "),
                );
                changed |= rb.changed() || rds.changed() || rm.changed();
                discrete |= rb.drag_stopped() || rds.drag_stopped() || rm.drag_stopped();
            });
        }
        EffectSpec::Delay {
            delay_sec,
            feedback,
            damp,
            mix,
            ping_pong,
        } => {
            ui.horizontal(|ui| {
                let rd = ui.add(
                    egui::DragValue::new(delay_sec)
                        .speed(0.005)
                        .range(0.01..=1.0)
                        .prefix("Time s "),
                );
                let rfb = ui.add(
                    egui::DragValue::new(feedback)
                        .speed(0.02)
                        .range(0.0..=0.85)
                        .prefix("FB "),
                );
                let rdp = ui.add(
                    egui::DragValue::new(damp)
                        .speed(0.02)
                        .range(0.0..=0.95)
                        .prefix("Damp "),
                );
                let rm = ui.add(
                    egui::DragValue::new(mix)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Mix "),
                );
                changed |= rd.changed() || rfb.changed() || rdp.changed() || rm.changed();
                discrete |= rd.drag_stopped()
                    || rfb.drag_stopped()
                    || rdp.drag_stopped()
                    || rm.drag_stopped();
                if ui.checkbox(ping_pong, tr("Ping-Pong")).changed() {
                    changed = true;
                    discrete = true;
                }
            });
        }
        EffectSpec::Reverb {
            room_size,
            damp,
            pre_delay_ms,
            mix,
        } => {
            ui.horizontal(|ui| {
                let rr = ui.add(
                    egui::DragValue::new(room_size)
                        .speed(0.02)
                        .range(0.05..=1.0)
                        .prefix("Room "),
                );
                let rdp = ui.add(
                    egui::DragValue::new(damp)
                        .speed(0.02)
                        .range(0.0..=0.95)
                        .prefix("Damp "),
                );
                let rp = ui.add(
                    egui::DragValue::new(pre_delay_ms)
                        .speed(0.5)
                        .range(0.0..=80.0)
                        .prefix("Pre ms "),
                );
                let rm = ui.add(
                    egui::DragValue::new(mix)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Mix "),
                );
                changed |= rr.changed() || rdp.changed() || rp.changed() || rm.changed();
                discrete |= rr.drag_stopped()
                    || rdp.drag_stopped()
                    || rp.drag_stopped()
                    || rm.drag_stopped();
            });
        }
        EffectSpec::Chorus {
            rate_hz,
            depth_ms,
            mix,
        } => {
            ui.horizontal(|ui| {
                let rr = ui.add(
                    egui::DragValue::new(rate_hz)
                        .speed(0.05)
                        .range(0.1..=10.0)
                        .prefix("Rate Hz "),
                );
                let rd = ui.add(
                    egui::DragValue::new(depth_ms)
                        .speed(0.1)
                        .range(0.2..=10.0)
                        .prefix("Depth ms "),
                );
                let rm = ui.add(
                    egui::DragValue::new(mix)
                        .speed(0.02)
                        .range(0.0..=1.0)
                        .prefix("Mix "),
                );
                changed |= rr.changed() || rd.changed() || rm.changed();
                discrete |= rr.drag_stopped() || rd.drag_stopped() || rm.drag_stopped();
            });
        }
        EffectSpec::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
        } => {
            ui.horizontal(|ui| {
                let rt = ui.add(
                    egui::DragValue::new(threshold_db)
                        .speed(0.5)
                        .range(-40.0..=0.0)
                        .prefix("Thresh "),
                );
                let rr = ui.add(
                    egui::DragValue::new(ratio)
                        .speed(0.1)
                        .range(1.0..=16.0)
                        .prefix("Ratio "),
                );
                let ra = ui.add(
                    egui::DragValue::new(attack_ms)
                        .speed(0.2)
                        .range(0.2..=100.0)
                        .prefix("Atk "),
                );
                let rrel = ui.add(
                    egui::DragValue::new(release_ms)
                        .speed(1.0)
                        .range(5.0..=500.0)
                        .prefix("Rel "),
                );
                let rmk = ui.add(
                    egui::DragValue::new(makeup_db)
                        .speed(0.2)
                        .range(-6.0..=18.0)
                        .prefix("Gain "),
                );
                changed |= rt.changed()
                    || rr.changed()
                    || ra.changed()
                    || rrel.changed()
                    || rmk.changed();
                discrete |= rt.drag_stopped()
                    || rr.drag_stopped()
                    || ra.drag_stopped()
                    || rrel.drag_stopped()
                    || rmk.drag_stopped();
            });
        }
    }
    (changed, discrete)
}

fn effect_title(fx: &EffectSpec) -> &'static str {
    match fx {
        EffectSpec::Filter(_) => "SVF Filter",
        EffectSpec::Distortion { .. } => "Distortion",
        EffectSpec::Bitcrush { .. } => "Bitcrush",
        EffectSpec::Delay { .. } => "Delay",
        EffectSpec::Reverb { .. } => "Reverb",
        EffectSpec::Chorus { .. } => "Chorus",
        EffectSpec::Compressor { .. } => "Compressor",
    }
}

fn draw_waveform_widget(ui: &mut egui::Ui, rendered: Option<&RenderedSfx>) -> bool {
    let desired_w = ui.available_width().max(240.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(desired_w, 108.0), egui::Sense::click());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 18, 24));
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );

    let mid_y = rect.center().y;
    let half_h = (rect.height() * 0.44).max(4.0);
    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    painter.line_segment(
        [
            egui::pos2(rect.left() + 2.0, mid_y),
            egui::pos2(rect.right() - 2.0, mid_y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
    );
    for sign in [-0.5_f32, 0.5_f32] {
        let y = mid_y + sign * half_h;
        painter.line_segment(
            [
                egui::pos2(rect.left() + 2.0, y),
                egui::pos2(rect.right() - 2.0, y),
            ],
            Stroke::new(1.0, grid_col),
        );
    }

    if let Some(r) = rendered {
        let n = r.buffer.len();
        let cols = (rect.width().floor() as usize).max(1);
        if n > 0 {
            let right_col = Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 135);
            for col in 0..cols {
                let i0 = (col * n) / cols;
                let i1 = (((col + 1) * n) / cols).max(i0 + 1).min(n);
                let mut l_min = 0.0_f32;
                let mut l_max = 0.0_f32;
                let mut r_min = 0.0_f32;
                let mut r_max = 0.0_f32;
                for i in i0..i1 {
                    let lv = r.buffer.left[i];
                    let rv = r.buffer.right[i];
                    l_min = l_min.min(lv);
                    l_max = l_max.max(lv);
                    r_min = r_min.min(rv);
                    r_max = r_max.max(rv);
                }
                let x = rect.left() + col as f32 + 0.5;
                let ry0 = mid_y - r_max.clamp(-1.0, 1.0) * half_h;
                let ry1 = mid_y - r_min.clamp(-1.0, 1.0) * half_h;
                painter.line_segment(
                    [egui::pos2(x, ry0), egui::pos2(x, ry1.max(ry0 + 1.0))],
                    Stroke::new(1.0, right_col),
                );
                let ly0 = mid_y - l_max.clamp(-1.0, 1.0) * half_h;
                let ly1 = mid_y - l_min.clamp(-1.0, 1.0) * half_h;
                painter.line_segment(
                    [egui::pos2(x, ly0), egui::pos2(x, ly1.max(ly0 + 1.0))],
                    Stroke::new(1.0, PRIMARY),
                );
            }
        }
    }

    resp.on_hover_text(tr("Click waveform or press Space to play")).clicked()
}

fn normalize_sfx_rel_path(raw: &str, default_name: &str) -> String {
    let clean = raw.trim().replace('\\', "/");
    if clean.is_empty() {
        format!("assets/audio/{default_name}")
    } else if clean.contains('/') {
        clean
    } else {
        format!("assets/audio/{clean}")
    }
}

fn ensure_wav_rel(rel: &str) -> String {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".sfx.ron") {
        format!("{}.wav", &rel[..rel.len() - ".sfx.ron".len()])
    } else if lower.ends_with(".wav") {
        rel.to_string()
    } else if lower.ends_with(".ron") {
        format!("{}.wav", &rel[..rel.len() - 4])
    } else {
        format!("{rel}.wav")
    }
}

fn ensure_sfx_ron_rel(rel: &str) -> String {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".sfx.ron") {
        rel.to_string()
    } else if lower.ends_with(".wav") || lower.ends_with(".ron") {
        format!("{}.sfx.ron", &rel[..rel.len() - 4])
    } else {
        format!("{rel}.sfx.ron")
    }
}

impl EditorApp {
    pub(crate) fn open_sfx_in_editor(&mut self, rel_path: &str) {
        self.sfx_editor.open = true;
        let trimmed = rel_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let p = PathBuf::from(trimmed);
        let full = if p.is_absolute() {
            p
        } else if let Some(root) = &self.runtime.world.project_root {
            root.join(p)
        } else {
            p
        };
        if full.is_file() && trimmed.to_ascii_lowercase().ends_with(".sfx.ron") {
            match self.sfx_editor.load_from_ron(&full, trimmed) {
                Ok(()) => {
                    if self.sfx_editor.auto_play
                        && let Some(r) = &self.sfx_editor.rendered
                    {
                        let _ = self
                            .runtime
                            .audio
                            .play_sfx_buffer(&r.buffer, self.sfx_editor.preview_volume);
                    }
                }
                Err(err) => {
                    self.sfx_editor.status = format!("[ERR] {err}");
                }
            }
        } else {
            self.sfx_editor.save_path = trimmed.replace('\\', "/");
        }
    }

    pub(crate) fn draw_sfx_editor_window(&mut self, ctx: &egui::Context) {
        if !self.sfx_editor.open {
            return;
        }

        let (_, _, _, _, audio_files) = self.collect_project_assets();
        let ron_specs: Vec<String> = audio_files
            .into_iter()
            .filter(|a| a.to_ascii_lowercase().ends_with(".sfx.ron"))
            .collect();

        let mut open = self.sfx_editor.open;
        let mut play_requested = false;
        let mut save_wav_requested = false;
        let mut export_wav_as_requested = false;
        let mut save_ron_requested = false;
        let mut save_vars_requested = false;
        let mut load_rel_requested: Option<String> = None;

        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            play_requested = true;
        }

        egui::Window::new(tr("SFX Studio"))
            .open(&mut open)
            .default_size([920.0, 620.0])
            .min_size([680.0, 480.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("sfx_editor_open_ron")
                        .selected_text(tr("Open .sfx.ron..."))
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            if ron_specs.is_empty() {
                                ui.weak(tr("No .sfx.ron files in project"));
                            }
                            for r in &ron_specs {
                                if ui.button(r).clicked() {
                                    load_rel_requested = Some(r.clone());
                                    ui.close();
                                }
                            }
                        });
                    ui.separator();
                    ui.label(tr("Path:"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sfx_editor.save_path)
                            .desired_width(210.0),
                    );
                    if ui
                        .add(egui::Button::new(tr("Save WAV")).fill(PRIMARY))
                        .clicked()
                    {
                        save_wav_requested = true;
                    }
                    if ui.button(tr("Export WAV As...")).clicked() {
                        export_wav_as_requested = true;
                    }
                    if ui.button(tr("Save .sfx.ron")).clicked() {
                        save_ron_requested = true;
                    }
                    if ui.button(tr("Save x4 WAV")).clicked() {
                        save_vars_requested = true;
                    }
                    if !self.sfx_editor.status.is_empty() {
                        ui.label(
                            RichText::new(&self.sfx_editor.status)
                                .small()
                                .color(MUTED),
                        );
                    }
                });
                ui.separator();

                egui::Panel::left("sfx_editor_presets")
                    .resizable(false)
                    .exact_size(225.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(egui::Button::new(tr("Play (Space)")).fill(PRIMARY))
                                    .clicked()
                                {
                                    play_requested = true;
                                }
                                if ui
                                    .add(egui::Button::new("Mutate").fill(ACCENT))
                                    .clicked()
                                {
                                    self.sfx_editor.mutate_current();
                                    if self.sfx_editor.auto_play {
                                        play_requested = true;
                                    }
                                }
                                if ui.button("Seed").clicked() {
                                    self.sfx_editor.reroll_seed();
                                    if self.sfx_editor.auto_play {
                                        play_requested = true;
                                    }
                                }
                            });

                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        !self.sfx_editor.undo_stack.is_empty(),
                                        egui::Button::new(tr("Undo")),
                                    )
                                    .clicked()
                                    && self.sfx_editor.undo()
                                    && self.sfx_editor.auto_play
                                {
                                    play_requested = true;
                                }
                                if ui
                                    .add_enabled(
                                        !self.sfx_editor.redo_stack.is_empty(),
                                        egui::Button::new(tr("Redo")),
                                    )
                                    .clicked()
                                    && self.sfx_editor.redo()
                                    && self.sfx_editor.auto_play
                                {
                                    play_requested = true;
                                }
                                ui.checkbox(&mut self.sfx_editor.auto_play, tr("Auto-play"));
                            });

                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Style:");
                                for (s, lbl) in [
                                    (SfxStyle::Modern, "Modern"),
                                    (SfxStyle::Retro, "Retro"),
                                ] {
                                    if ui
                                        .selectable_label(self.sfx_editor.style == s, lbl)
                                        .clicked()
                                    {
                                        self.sfx_editor.style = s;
                                        let kind = self.sfx_editor.active_preset;
                                        self.sfx_editor.apply_preset(kind);
                                        if self.sfx_editor.auto_play {
                                            play_requested = true;
                                        }
                                    }
                                }
                            });

                            ui.strong("Presets");
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                                for &kind in PresetKind::ALL {
                                    let active = self.sfx_editor.active_preset == kind;
                                    if ui
                                        .selectable_label(active, preset_label(kind))
                                        .clicked()
                                    {
                                        self.sfx_editor.apply_preset(kind);
                                        if self.sfx_editor.auto_play {
                                            play_requested = true;
                                        }
                                    }
                                }
                            });

                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Surface:");
                                egui::ComboBox::from_id_salt("sfx_surface_combo")
                                    .selected_text(surface_label(self.sfx_editor.surface))
                                    .width(96.0)
                                    .show_ui(ui, |ui| {
                                        for s in [
                                            SurfaceKind::Grass,
                                            SurfaceKind::Stone,
                                            SurfaceKind::Metal,
                                            SurfaceKind::Wood,
                                            SurfaceKind::Dirt,
                                            SurfaceKind::Snow,
                                        ] {
                                            if ui
                                                .selectable_label(
                                                    self.sfx_editor.surface == s,
                                                    surface_label(s),
                                                )
                                                .clicked()
                                            {
                                                self.sfx_editor.surface = s;
                                                if self.sfx_editor.active_preset
                                                    == PresetKind::Footstep
                                                {
                                                    self.sfx_editor
                                                        .apply_preset(PresetKind::Footstep);
                                                    if self.sfx_editor.auto_play {
                                                        play_requested = true;
                                                    }
                                                }
                                            }
                                        }
                                    });
                            });
                            if ui
                                .checkbox(&mut self.sfx_editor.metallic, "Metallic Hit")
                                .changed()
                                && self.sfx_editor.active_preset == PresetKind::Hit
                            {
                                self.sfx_editor.apply_preset(PresetKind::Hit);
                                if self.sfx_editor.auto_play {
                                    play_requested = true;
                                }
                            }

                            ui.separator();
                            ui.strong("Master Settings");
                            let rs = ui.add(
                                egui::DragValue::new(&mut self.sfx_editor.spec.seed)
                                    .speed(1)
                                    .prefix("Seed: "),
                            );
                            if rs.changed() {
                                self.sfx_editor.dirty = true;
                            }
                            if rs.drag_stopped() && self.sfx_editor.auto_play {
                                play_requested = true;
                            }

                            let rv = ui.add(
                                egui::Slider::new(&mut self.sfx_editor.spec.variation, 0.0..=0.6)
                                    .text("Variation"),
                            );
                            if rv.changed() {
                                self.sfx_editor.dirty = true;
                            }
                            if rv.drag_stopped() && self.sfx_editor.auto_play {
                                play_requested = true;
                            }

                            ui.add(
                                egui::Slider::new(&mut self.sfx_editor.mutate_amount, 0.05..=0.8)
                                    .text("Mutate Amt"),
                            );

                            let rn = ui.add(
                                egui::Slider::new(
                                    &mut self.sfx_editor.spec.normalize_target,
                                    0.2..=0.98,
                                )
                                .text("Target Peak"),
                            );
                            if rn.changed() {
                                self.sfx_editor.dirty = true;
                            }
                            if rn.drag_stopped() && self.sfx_editor.auto_play {
                                play_requested = true;
                            }

                            if ui
                                .checkbox(&mut self.sfx_editor.spec.soft_limit, "Soft Limit")
                                .changed()
                            {
                                self.sfx_editor.dirty = true;
                                if self.sfx_editor.auto_play {
                                    play_requested = true;
                                }
                            }

                            ui.add(
                                egui::Slider::new(&mut self.sfx_editor.preview_volume, 0.1..=1.2)
                                    .text("Preview Vol"),
                            );
                        });
                    });

                egui::CentralPanel::default().show(ui, |ui| {
                    self.sfx_editor.ensure_rendered();

                    if draw_waveform_widget(ui, self.sfx_editor.rendered.as_ref()) {
                        play_requested = true;
                    }

                    if let Some(r) = &self.sfx_editor.rendered {
                        ui.label(
                            RichText::new(format!(
                                "Duration: {:.3}s  |  Peak: {:.3}  |  RMS: {:.3}  |  Crest: {:.2}  |  Layers: {}  |  Rate: {} Hz",
                                r.buffer.duration(),
                                r.peak,
                                r.rms,
                                r.crest_factor,
                                self.sfx_editor.spec.layers.len(),
                                r.buffer.sample_rate
                            ))
                            .small()
                            .color(MUTED),
                        );
                    }

                    ui.separator();
                    ui.horizontal(|ui| {
                        let l_count = self.sfx_editor.spec.layers.len();
                        let fx_count = self.sfx_editor.spec.master_fx.len();
                        if ui
                            .selectable_label(
                                self.sfx_editor.active_tab == SfxEditorTab::Layers,
                                format!("Layers ({l_count})"),
                            )
                            .clicked()
                        {
                            self.sfx_editor.active_tab = SfxEditorTab::Layers;
                        }
                        if ui
                            .selectable_label(
                                self.sfx_editor.active_tab == SfxEditorTab::MasterFx,
                                format!("Master FX ({fx_count})"),
                            )
                            .clicked()
                        {
                            self.sfx_editor.active_tab = SfxEditorTab::MasterFx;
                        }
                    });
                    ui.separator();

                    match self.sfx_editor.active_tab {
                        SfxEditorTab::Layers => {
                            let mut add_source: Option<&'static str> = None;
                            let mut dup_layer = false;
                            let mut del_layer = false;

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                                for i in 0..self.sfx_editor.spec.layers.len() {
                                    let l = &self.sfx_editor.spec.layers[i];
                                    let mark = if l.enabled { "[on]" } else { "[off]" };
                                    let fallback = format!("Layer {}", i + 1);
                                    let name = l.name.as_deref().unwrap_or(&fallback);
                                    let selected = i == self.sfx_editor.active_layer;
                                    if ui
                                        .selectable_label(selected, format!("{mark} {name}"))
                                        .clicked()
                                    {
                                        self.sfx_editor.active_layer = i;
                                    }
                                }
                            });

                            ui.horizontal_wrapped(|ui| {
                                for kind in ["Osc", "Noise", "FM", "Modal", "Pluck", "Arpeggio"] {
                                    if ui.small_button(format!("+ {kind}")).clicked() {
                                        add_source = Some(kind);
                                    }
                                }
                                if ui.small_button("Dup").clicked() {
                                    dup_layer = true;
                                }
                                if ui
                                    .add_enabled(
                                        self.sfx_editor.spec.layers.len() > 1,
                                        egui::Button::new("Del").small(),
                                    )
                                    .clicked()
                                {
                                    del_layer = true;
                                }
                            });

                            if let Some(kind) = add_source {
                                self.sfx_editor.push_undo();
                                let next_idx = self.sfx_editor.spec.layers.len() + 1;
                                self.sfx_editor.spec.layers.push(LayerSpec {
                                    name: Some(format!("{}_{}", kind.to_lowercase(), next_idx)),
                                    enabled: true,
                                    offset_sec: 0.0,
                                    duration: 0.25,
                                    gain: 0.8,
                                    pan: 0.0,
                                    source: default_source_for_kind(kind),
                                    amp_env: CurveSpec::Percussive {
                                        attack: 0.002,
                                        decay_rate: 12.0,
                                    },
                                    filter: None,
                                    fx: Vec::new(),
                                });
                                self.sfx_editor.active_layer =
                                    self.sfx_editor.spec.layers.len() - 1;
                                self.sfx_editor.dirty = true;
                                if self.sfx_editor.auto_play {
                                    play_requested = true;
                                }
                            } else if dup_layer {
                                self.sfx_editor.clamp_active_layer();
                                if let Some(cur) =
                                    self.sfx_editor.spec.layers.get(self.sfx_editor.active_layer).cloned()
                                {
                                    self.sfx_editor.push_undo();
                                    let insert_at = self.sfx_editor.active_layer + 1;
                                    self.sfx_editor.spec.layers.insert(insert_at, cur);
                                    self.sfx_editor.active_layer = insert_at;
                                    self.sfx_editor.dirty = true;
                                    if self.sfx_editor.auto_play {
                                        play_requested = true;
                                    }
                                }
                            } else if del_layer && self.sfx_editor.spec.layers.len() > 1 {
                                self.sfx_editor.push_undo();
                                let idx = self.sfx_editor.active_layer;
                                self.sfx_editor.spec.layers.remove(idx);
                                self.sfx_editor.clamp_active_layer();
                                self.sfx_editor.dirty = true;
                                if self.sfx_editor.auto_play {
                                    play_requested = true;
                                }
                            }

                            ui.separator();
                            self.sfx_editor.clamp_active_layer();
                            let active_idx = self.sfx_editor.active_layer;

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                if let Some(layer) =
                                    self.sfx_editor.spec.layers.get_mut(active_idx)
                                {
                                    let mut changed = false;
                                    let mut discrete = false;

                                    ui.horizontal(|ui| {
                                        if ui.checkbox(&mut layer.enabled, tr("Enabled")).changed() {
                                            changed = true;
                                            discrete = true;
                                        }
                                        let mut name_buf = layer.name.clone().unwrap_or_default();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut name_buf)
                                                    .desired_width(130.0),
                                            )
                                            .changed()
                                        {
                                            layer.name = if name_buf.trim().is_empty() {
                                                None
                                            } else {
                                                Some(name_buf)
                                            };
                                        }
                                        let ro = ui.add(
                                            egui::DragValue::new(&mut layer.offset_sec)
                                                .speed(0.002)
                                                .range(0.0..=5.0)
                                                .prefix("Offset "),
                                        );
                                        let rdu = ui.add(
                                            egui::DragValue::new(&mut layer.duration)
                                                .speed(0.005)
                                                .range(0.008..=6.0)
                                                .prefix("Dur "),
                                        );
                                        let rg = ui.add(
                                            egui::DragValue::new(&mut layer.gain)
                                                .speed(0.02)
                                                .range(0.0..=2.5)
                                                .prefix("Gain "),
                                        );
                                        let rp = ui.add(
                                            egui::DragValue::new(&mut layer.pan)
                                                .speed(0.02)
                                                .range(-1.0..=1.0)
                                                .prefix("Pan "),
                                        );
                                        changed |= ro.changed()
                                            || rdu.changed()
                                            || rg.changed()
                                            || rp.changed();
                                        discrete |= ro.drag_stopped()
                                            || rdu.drag_stopped()
                                            || rg.drag_stopped()
                                            || rp.drag_stopped();
                                    });

                                    ui.separator();
                                    let (s_ch, s_disc) =
                                        edit_layer_source_ui(ui, active_idx, &mut layer.source);
                                    changed |= s_ch;
                                    discrete |= s_disc;

                                    ui.separator();
                                    let (e_ch, e_disc) = edit_curve_ui(
                                        ui,
                                        &format!("amp_env_{active_idx}"),
                                        "Amp Envelope:",
                                        &mut layer.amp_env,
                                        0.0,
                                        1.5,
                                        0.02,
                                        true,
                                    );
                                    changed |= e_ch;
                                    discrete |= e_disc;

                                    ui.separator();
                                    let mut has_filter = layer.filter.is_some();
                                    if ui.checkbox(&mut has_filter, "Layer SVF Filter").changed() {
                                        if has_filter {
                                            layer.filter = Some(FilterSpec {
                                                mode: FilterMode::Lowpass,
                                                cutoff: CurveSpec::Exp {
                                                    start: 4500.0,
                                                    end: 600.0,
                                                },
                                                q: 1.1,
                                                gain_db: 0.0,
                                            });
                                        } else {
                                            layer.filter = None;
                                        }
                                        changed = true;
                                        discrete = true;
                                    }
                                    if let Some(f) = &mut layer.filter {
                                        let (f_ch, f_disc) = edit_filter_ui(
                                            ui,
                                            &format!("layer_flt_{active_idx}"),
                                            f,
                                        );
                                        changed |= f_ch;
                                        discrete |= f_disc;
                                    }

                                    if changed {
                                        self.sfx_editor.dirty = true;
                                    }
                                    if discrete && self.sfx_editor.auto_play {
                                        play_requested = true;
                                    }
                                }
                            });
                        }
                        SfxEditorTab::MasterFx => {
                            let mut add_fx: Option<EffectSpec> = None;
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Add:");
                                if ui.small_button("+ Filter").clicked() {
                                    add_fx = Some(EffectSpec::Filter(FilterSpec {
                                        mode: FilterMode::Lowpass,
                                        cutoff: CurveSpec::Constant(4000.0),
                                        q: 0.707,
                                        gain_db: 0.0,
                                    }));
                                }
                                if ui.small_button("+ Distortion").clicked() {
                                    add_fx = Some(EffectSpec::Distortion {
                                        mode: DistortionMode::Tanh,
                                        drive: 1.8,
                                        mix: 0.5,
                                    });
                                }
                                if ui.small_button("+ Bitcrush").clicked() {
                                    add_fx = Some(EffectSpec::Bitcrush {
                                        bits: 8,
                                        downsample: 2,
                                        mix: 0.5,
                                    });
                                }
                                if ui.small_button("+ Delay").clicked() {
                                    add_fx = Some(EffectSpec::Delay {
                                        delay_sec: 0.11,
                                        feedback: 0.35,
                                        damp: 0.4,
                                        mix: 0.25,
                                        ping_pong: true,
                                    });
                                }
                                if ui.small_button("+ Reverb").clicked() {
                                    add_fx = Some(EffectSpec::Reverb {
                                        room_size: 0.5,
                                        damp: 0.4,
                                        pre_delay_ms: 8.0,
                                        mix: 0.22,
                                    });
                                }
                                if ui.small_button("+ Chorus").clicked() {
                                    add_fx = Some(EffectSpec::Chorus {
                                        rate_hz: 1.6,
                                        depth_ms: 2.5,
                                        mix: 0.3,
                                    });
                                }
                                if ui.small_button("+ Compressor").clicked() {
                                    add_fx = Some(EffectSpec::Compressor {
                                        threshold_db: -12.0,
                                        ratio: 4.0,
                                        attack_ms: 1.5,
                                        release_ms: 60.0,
                                        makeup_db: 2.5,
                                    });
                                }
                            });
                            if let Some(fx) = add_fx {
                                self.sfx_editor.push_undo();
                                self.sfx_editor.spec.master_fx.push(fx);
                                self.sfx_editor.dirty = true;
                                if self.sfx_editor.auto_play {
                                    play_requested = true;
                                }
                            }

                            ui.separator();
                            let mut swap_action: Option<(usize, usize)> = None;
                            let mut remove_idx: Option<usize> = None;
                            let mut fx_changed = false;
                            let mut fx_discrete = false;
                            let fx_len = self.sfx_editor.spec.master_fx.len();

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                if fx_len == 0 {
                                    ui.weak("No Master FX. Add effects above.");
                                }
                                for idx in 0..fx_len {
                                    let fx = &mut self.sfx_editor.spec.master_fx[idx];
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.strong(format!("{}. {}", idx + 1, effect_title(fx)));
                                            if idx > 0 && ui.small_button("Up").clicked() {
                                                swap_action = Some((idx, idx - 1));
                                            }
                                            if idx + 1 < fx_len && ui.small_button("Down").clicked()
                                            {
                                                swap_action = Some((idx, idx + 1));
                                            }
                                            if ui.small_button(tr("Remove")).clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                        let (c, d) =
                                            edit_effect_ui(ui, &format!("master_fx_{idx}"), fx);
                                        fx_changed |= c;
                                        fx_discrete |= d;
                                    });
                                }
                            });

                            if let Some((a, b)) = swap_action {
                                self.sfx_editor.push_undo();
                                self.sfx_editor.spec.master_fx.swap(a, b);
                                fx_changed = true;
                                fx_discrete = true;
                            } else if let Some(idx) = remove_idx {
                                self.sfx_editor.push_undo();
                                self.sfx_editor.spec.master_fx.remove(idx);
                                fx_changed = true;
                                fx_discrete = true;
                            }

                            if fx_changed {
                                self.sfx_editor.dirty = true;
                            }
                            if fx_discrete && self.sfx_editor.auto_play {
                                play_requested = true;
                            }
                        }
                    }
                });
            });

        if !open {
            self.sfx_editor.open = false;
        }

        if let Some(rel) = load_rel_requested {
            self.open_sfx_in_editor(&rel);
        }

        if play_requested {
            self.sfx_editor.ensure_rendered();
            if let Some(r) = &self.sfx_editor.rendered
                && let Err(err) = self
                    .runtime
                    .audio
                    .play_sfx_buffer(&r.buffer, self.sfx_editor.preview_volume)
            {
                self.sfx_editor.status = format!("[ERR] {err}");
            }
        }

        if save_wav_requested {
            self.save_sfx_wav(None);
        }
        if export_wav_as_requested {
            let base_dir = self
                .runtime
                .world
                .project_root
                .as_ref()
                .map(|r| r.join("assets").join("audio"))
                .unwrap_or_else(|| PathBuf::from(&self.settings.exports_dir).join("sfx"));
            let default_name = Path::new(self.sfx_editor.save_path.trim())
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| format!("{s}.wav"))
                .unwrap_or_else(|| String::from("sfx.wav"));
            if let Some(chosen) =
                crate::config::save_file_dialog(&base_dir, &default_name, "WAV Audio", &["wav"])
            {
                self.save_sfx_wav(Some(chosen));
            }
        }
        if save_ron_requested {
            self.save_sfx_ron();
        }
        if save_vars_requested {
            self.save_sfx_variations();
        }
    }

    fn resolve_sfx_target(&self, default_name: &str, as_ron: bool) -> (PathBuf, String, Option<PathBuf>) {
        let project_root = self.runtime.world.project_root.clone();
        let raw = self.sfx_editor.save_path.trim();
        let raw_path = Path::new(raw);
        if raw_path.is_absolute() {
            let out = if as_ron {
                let s = raw_path.to_string_lossy();
                if s.to_ascii_lowercase().ends_with(".sfx.ron") {
                    raw_path.to_path_buf()
                } else {
                    raw_path.with_extension("sfx.ron")
                }
            } else {
                raw_path.with_extension("wav")
            };
            let disp = out.display().to_string();
            return (out, disp, project_root);
        }
        if let Some(root) = &project_root {
            let norm = normalize_sfx_rel_path(raw, default_name);
            let rel = if as_ron {
                ensure_sfx_ron_rel(&norm)
            } else {
                ensure_wav_rel(&norm)
            };
            return (root.join(&rel), rel, Some(root.clone()));
        }
        let stem = raw_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("new_sfx")
            .trim_end_matches(".sfx");
        let file_name = if as_ron {
            format!("{stem}.sfx.ron")
        } else {
            format!("{stem}.wav")
        };
        let out = PathBuf::from(&self.settings.exports_dir)
            .join("sfx")
            .join(file_name);
        let disp = out.display().to_string();
        (out, disp, None)
    }

    fn save_sfx_wav(&mut self, explicit_path: Option<PathBuf>) {
        self.sfx_editor.ensure_rendered();
        let Some(rendered) = self.sfx_editor.rendered.as_ref() else {
            return;
        };
        let (full, rel_disp, project_root) = if let Some(abs) = explicit_path {
            let disp = abs.display().to_string();
            (abs, disp, self.runtime.world.project_root.clone())
        } else {
            self.resolve_sfx_target("new_sfx.wav", false)
        };
        if let Some(parent) = full.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.sfx_editor.status = format!("[ERR] {err}");
            return;
        }
        match rendered.buffer.save_wav(&full) {
            Ok(()) => {
                self.sfx_editor.save_path = rel_disp.clone();
                self.sfx_editor.status = format!("Saved WAV: {rel_disp}");
                if let Some(root) = project_root {
                    self.runtime.audio.invalidate_audio(Some(&root), &rel_disp);
                }
                self.runtime.world.log(
                    LogLevel::Info,
                    "sfx_editor",
                    format!("Saved {rel_disp} ({:.3}s)", rendered.buffer.duration()),
                );
            }
            Err(err) => {
                self.sfx_editor.status = format!("[ERR] {err}");
            }
        }
    }

    fn save_sfx_ron(&mut self) {
        let (full, rel_disp, project_root) = self.resolve_sfx_target("new_sfx.sfx.ron", true);
        let ron_text = match self.sfx_editor.spec.to_ron_pretty() {
            Ok(t) => t,
            Err(err) => {
                self.sfx_editor.status = format!("[ERR] {err}");
                return;
            }
        };
        if let Some(parent) = full.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            self.sfx_editor.status = format!("[ERR] {err}");
            return;
        }
        match fs::write(&full, ron_text) {
            Ok(()) => {
                self.sfx_editor.save_path = rel_disp.clone();
                self.sfx_editor.status = format!("Saved spec: {rel_disp}");
                if let Some(root) = project_root {
                    self.runtime.audio.invalidate_audio(Some(&root), &rel_disp);
                }
                self.runtime
                    .world
                    .log(LogLevel::Info, "sfx_editor", format!("Saved {rel_disp}"));
            }
            Err(err) => {
                self.sfx_editor.status = format!("[ERR] {err}");
            }
        }
    }

    fn save_sfx_variations(&mut self) {
        let (base_full, rel_wav, project_root) = self.resolve_sfx_target("new_sfx.wav", false);
        let mut var_spec = self.sfx_editor.spec.clone();
        if var_spec.variation <= 1e-5 {
            var_spec.variation = self.sfx_editor.mutate_amount.max(0.18);
        }
        let vars = match render_variations(&var_spec, 4) {
            Ok(v) => v,
            Err(err) => {
                self.sfx_editor.status = format!("[ERR] {err}");
                return;
            }
        };
        let stem = base_full
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sfx");
        let parent_dir = base_full.parent().unwrap_or_else(|| Path::new("."));
        if !parent_dir.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent_dir)
        {
            self.sfx_editor.status = format!("[ERR] {err}");
            return;
        }
        let rel_p = Path::new(&rel_wav);
        let rel_parent = rel_p
            .parent()
            .filter(|par| !par.as_os_str().is_empty())
            .map(|par| par.display().to_string().replace('\\', "/"));

        for (i, r) in vars.iter().enumerate() {
            let full_i = parent_dir.join(format!("{stem}_{}.wav", i + 1));
            if let Err(err) = r.buffer.save_wav(&full_i) {
                self.sfx_editor.status = format!("[ERR] {err}");
                return;
            }
            if let Some(root) = &project_root {
                let rel_i = match &rel_parent {
                    Some(par) => format!("{par}/{stem}_{}.wav", i + 1),
                    None => format!("{stem}_{}.wav", i + 1),
                };
                self.runtime.audio.invalidate_audio(Some(root), &rel_i);
            }
        }
        self.sfx_editor.status = format!("Saved 4 variations ({stem}_1..4.wav)");
        self.runtime.world.log(
            LogLevel::Info,
            "sfx_editor",
            format!("Saved 4 variations for {rel_wav}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_editor_state_presets_mutate_undo_and_ron_roundtrip() {
        let mut state = SfxEditorState::default();
        assert!(!state.spec.layers.is_empty());
        assert!(state.rendered.is_some());

        state.apply_preset(PresetKind::Coin);
        assert_eq!(state.active_preset, PresetKind::Coin);
        assert!(state.rendered.as_ref().unwrap().peak > 0.1);

        let before_mutate = state.spec.clone();
        state.mutate_current();
        assert_ne!(state.spec, before_mutate);

        assert!(state.undo());
        assert_eq!(state.spec, before_mutate);
        assert!(state.redo());
        assert_ne!(state.spec, before_mutate);

        let tmp = std::env::temp_dir().join("flopr_editor_sfx_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let ron_path = tmp.join("sword.sfx.ron");
        let sword = SfxSpec::from_preset(PresetKind::Sword);
        fs::write(&ron_path, sword.to_ron_pretty().unwrap()).unwrap();

        state.load_from_ron(&ron_path, "assets/audio/sword.sfx.ron").unwrap();
        assert_eq!(state.save_path, "assets/audio/sword.sfx.ron");
        assert!(state.rendered.as_ref().unwrap().buffer.duration() > 0.05);

        let _ = fs::remove_dir_all(&tmp);
    }
}
