pub(crate) mod dopesheet;
pub(crate) mod export_modal;
pub(crate) mod graph;

use crate::config::{pick_file_dialog, save_file_dialog};
use crate::icon::Icon;
use crate::locale::tr;
use flopr_core::world::EngineWorld;
use flopr_timeline::{
    EntityProperty, EvalContext, Interpolation, Keyframe, PropertyTarget, SceneBaseSnapshot,
    Sequence, Track, TrackKind, TrackValue, compile_rhai_sequence, evaluate_sequence,
};
use flopr_video::VideoExportConfig;
use flopr_video::audio_mix::load_audio_clip;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineViewMode {
    Dopesheet,
    GraphEditor,
}

pub(crate) enum TimelineAction {
    None,
    ExportVideo(VideoExportConfig),
}

pub(crate) struct TimelineEditorState {
    pub sequence: Sequence,
    pub sequence_path: Option<PathBuf>,
    pub playhead_sec: f32,
    pub playing: bool,
    pub zoom_px_per_sec: f32,
    pub scroll_sec: f32,
    pub view_mode: TimelineViewMode,
    pub selected_track: Option<usize>,
    pub selected_keyframe: Option<(usize, usize)>,
    pub graph_channel: usize,
    pub preview_active: bool,
    pub base_snapshot: Option<SceneBaseSnapshot>,
    pub export_modal: export_modal::ExportVideoModalState,
    pub rhai_editor_open: bool,
    pub rhai_source: String,
    pub rhai_error: Option<String>,
    pub status_msg: Option<String>,
    pub audio_waveforms: HashMap<String, Vec<f32>>,
}

impl Default for TimelineEditorState {
    fn default() -> Self {
        Self {
            sequence: Sequence::default(),
            sequence_path: None,
            playhead_sec: 0.0,
            playing: false,
            zoom_px_per_sec: 120.0,
            scroll_sec: 0.0,
            view_mode: TimelineViewMode::Dopesheet,
            selected_track: None,
            selected_keyframe: None,
            graph_channel: 0,
            preview_active: false,
            base_snapshot: None,
            export_modal: export_modal::ExportVideoModalState::default(),
            rhai_editor_open: false,
            rhai_source: String::from(
                "sequence(\"Clip\", 30, 4.0);\nresolution(1280, 720);\n// track_pos(\"Entity\", [[0.0, [0,0,0], \"ease_out\"], [2.0, [200,0,0]]]);\n",
            ),
            rhai_error: None,
            status_msg: None,
            audio_waveforms: HashMap::new(),
        }
    }
}

impl TimelineEditorState {
    pub fn load_sequence_from_path(&mut self, world: &mut EngineWorld, path: PathBuf) {
        self.exit_preview(world);
        match Sequence::load_file(&path) {
            Ok(seq) => {
                self.sequence = seq;
                self.sequence_path = Some(path);
                self.playhead_sec = 0.0;
                self.playing = false;
                self.selected_track = (!self.sequence.tracks.is_empty()).then_some(0);
                self.selected_keyframe = None;
                self.audio_waveforms.clear();
                self.status_msg = Some(format!("Loaded {}", self.sequence.name));
            }
            Err(err) => {
                self.status_msg = Some(format!("Sequence load error: {err}"));
            }
        }
    }

    pub fn enter_preview(&mut self, world: &EngineWorld) {
        if !self.preview_active {
            self.base_snapshot = Some(SceneBaseSnapshot::capture(world));
            self.preview_active = true;
        }
    }

    pub fn evaluate_at_playhead(&mut self, world: &mut EngineWorld) {
        self.enter_preview(world);
        if let Some(base) = &self.base_snapshot {
            let root = world.project_root.clone();
            let ctx = EvalContext::new(root.as_deref(), &[]);
            let _ = evaluate_sequence(world, base, &self.sequence, self.playhead_sec, &ctx);
        }
    }

    pub fn exit_preview(&mut self, world: &mut EngineWorld) {
        self.playing = false;
        if self.preview_active {
            if let Some(base) = self.base_snapshot.take() {
                base.restore(world);
            }
            self.preview_active = false;
        }
    }

    pub fn tick_playback(&mut self, world: &mut EngineWorld, dt: f32) {
        if !self.playing {
            return;
        }
        self.playhead_sec += dt.max(0.0);
        if self.playhead_sec >= self.sequence.duration {
            if self.sequence.looping {
                self.playhead_sec = self.playhead_sec.rem_euclid(self.sequence.duration.max(0.01));
            } else {
                self.playhead_sec = self.sequence.duration;
                self.playing = false;
            }
        }
        self.evaluate_at_playhead(world);
    }

    pub fn warmup_audio_waveforms(&mut self) {
        let paths: Vec<String> = self
            .sequence
            .tracks
            .iter()
            .filter_map(|t| match &t.kind {
                TrackKind::Audio { clips } => Some(clips.iter().map(|c| c.path.clone())),
                _ => None,
            })
            .flatten()
            .collect();
        for path in paths {
            let _ = self.audio_waveform_for(&path);
        }
    }

    pub fn audio_waveform_for(&mut self, path: &str) -> Option<&[f32]> {
        if !self.audio_waveforms.contains_key(path) {
            let peaks = match load_audio_clip(path, None, 22_050) {
                Ok(buf) if !buf.is_empty() => {
                    let bins = 96usize;
                    let step = (buf.len() / bins).max(1);
                    (0..bins)
                        .map(|i| {
                            let s0 = i * step;
                            let s1 = ((i + 1) * step).min(buf.len());
                            buf.left[s0..s1]
                                .iter()
                                .zip(&buf.right[s0..s1])
                                .map(|(l, r)| l.abs().max(r.abs()))
                                .fold(0.0f32, f32::max)
                                .min(1.0)
                        })
                        .collect()
                }
                _ => vec![0.15; 24],
            };
            self.audio_waveforms.insert(path.to_string(), peaks);
        }
        self.audio_waveforms.get(path).map(|v| v.as_slice())
    }

    fn key_selected_entity(&mut self, world: &EngineWorld, selected_id: Option<u64>) -> bool {
        let Some(id) = selected_id else {
            self.status_msg = Some(tr("Select an entity first to insert keyframe.").to_string());
            return false;
        };
        let Some(data) = world.get_entity_data(id) else {
            return false;
        };
        let t = self.playhead_sec;
        upsert_property_key(
            &mut self.sequence,
            &data.name,
            EntityProperty::Position,
            t,
            TrackValue::Vec3(data.transform.position),
        );
        if let Some(sh) = &data.shape2d {
            upsert_property_key(
                &mut self.sequence,
                &data.name,
                EntityProperty::ShapeTrimEnd,
                t,
                TrackValue::Scalar(sh.trim_end),
            );
        }
        if let Some(lgt) = &data.light3d {
            upsert_property_key(
                &mut self.sequence,
                &data.name,
                EntityProperty::LightIntensity,
                t,
                TrackValue::Scalar(lgt.intensity),
            );
        }
        self.status_msg = Some(format!("Keyframed {} @ {t:.2}s", data.name));
        true
    }

    pub fn draw_panel(
        &mut self,
        ui: &mut egui::Ui,
        world: &mut EngineWorld,
        selected_id: Option<u64>,
        exports_dir: &str,
    ) -> TimelineAction {
        let mut scrub_dirty = false;
        let action = TimelineAction::None;

        ui.horizontal_wrapped(|ui| {
            let play_icon = if self.playing { Icon::Pause } else { Icon::Play };
            if ui
                .button((play_icon.atom(), if self.playing { tr("Pause") } else { tr("Play") }))
                .clicked()
            {
                if !self.playing && self.playhead_sec >= self.sequence.duration - 0.005 {
                    self.playhead_sec = 0.0;
                }
                self.playing = !self.playing;
                if self.playing {
                    self.evaluate_at_playhead(world);
                }
            }
            if ui.button((Icon::Stop.atom(), tr("Stop"))).clicked() {
                self.playhead_sec = 0.0;
                self.exit_preview(world);
            }
            if self.preview_active && ui.button(tr("Restore Base")).clicked() {
                self.exit_preview(world);
            }

            ui.separator();
            ui.add(
                egui::DragValue::new(&mut self.playhead_sec)
                    .range(0.0..=self.sequence.duration)
                    .speed(0.02)
                    .prefix("t: ")
                    .suffix("s"),
            )
            .changed()
            .then(|| scrub_dirty = true);

            ui.add(
                egui::DragValue::new(&mut self.sequence.duration)
                    .range(0.2..=600.0)
                    .speed(0.1)
                    .prefix(tr("Len: ")),
            );
            ui.checkbox(&mut self.sequence.looping, tr("Loop"));

            ui.separator();
            ui.selectable_value(&mut self.view_mode, TimelineViewMode::Dopesheet, tr("Dopesheet"));
            ui.selectable_value(&mut self.view_mode, TimelineViewMode::GraphEditor, tr("Curve Graph"));

            ui.separator();
            if ui.button((Icon::Plus.atom(), tr("Key Selected"))).clicked() {
                self.key_selected_entity(world, selected_id);
            }
            if ui.button((Icon::Script.atom(), tr("Rhai DSL"))).clicked() {
                self.rhai_editor_open = !self.rhai_editor_open;
            }
            if ui.button((Icon::Folder.atom(), tr("Load"))).clicked() {
                let start_dir = world
                    .project_root
                    .as_ref()
                    .map(|r| r.join("sequences"))
                    .unwrap_or_else(|| PathBuf::from(exports_dir));
                if let Some(p) = pick_file_dialog(&start_dir, "Sequence", &["ron"]) {
                    self.load_sequence_from_path(world, p);
                }
            }
            if ui.button((Icon::Save.atom(), tr("Save"))).clicked() {
                let target = self.sequence_path.clone().or_else(|| {
                    let base = world
                        .project_root
                        .as_ref()
                        .map(|r| r.join("sequences"))
                        .unwrap_or_else(|| PathBuf::from(exports_dir));
                    save_file_dialog(&base, "clip.seq.ron", "ron", &["ron"])
                });
                if let Some(p) = target {
                    match self.sequence.save_file(&p) {
                        Ok(()) => {
                            self.sequence_path = Some(p.clone());
                            self.status_msg = Some(format!("Saved {}", p.display()));
                        }
                        Err(e) => self.status_msg = Some(format!("Save error: {e}")),
                    }
                }
            }
            if ui
                .add(
                    egui::Button::new((Icon::Camera.atom(), tr("Export Video")))
                        .fill(egui::Color32::from_rgb(56, 130, 210)),
                )
                .clicked()
            {
                self.export_modal.open_for_sequence(
                    &self.sequence,
                    world.project_root.as_deref(),
                    exports_dir,
                );
            }

            if let Some(msg) = &self.status_msg {
                ui.weak(msg);
            }
        });

        ui.separator();
        match self.view_mode {
            TimelineViewMode::Dopesheet => {
                scrub_dirty |= dopesheet::draw_dopesheet(self, ui);
            }
            TimelineViewMode::GraphEditor => {
                scrub_dirty |= graph::draw_graph_editor(self, ui);
            }
        }

        if scrub_dirty {
            self.evaluate_at_playhead(world);
        }
        action
    }

    pub fn draw_windows(
        &mut self,
        ctx: &egui::Context,
        world: &mut EngineWorld,
        exports_dir: &str,
    ) -> TimelineAction {
        if self.rhai_editor_open {
            let mut open = self.rhai_editor_open;
            egui::Window::new(tr("Sequence Rhai DSL"))
                .id(egui::Id::unique("flopr_seq_rhai_editor"))
                .open(&mut open)
                .default_size([480.0, 320.0])
                .show(ctx, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.rhai_source)
                            .code_editor()
                            .desired_rows(12)
                            .desired_width(f32::INFINITY),
                    );
                    if let Some(err) = &self.rhai_error {
                        ui.colored_label(egui::Color32::from_rgb(235, 95, 95), err);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("Compile Sequence")).clicked() {
                            match compile_rhai_sequence(&self.rhai_source) {
                                Ok(seq) => {
                                    self.exit_preview(world);
                                    self.sequence = seq;
                                    self.playhead_sec = 0.0;
                                    self.selected_track =
                                        (!self.sequence.tracks.is_empty()).then_some(0);
                                    self.selected_keyframe = None;
                                    self.rhai_error = None;
                                    self.status_msg = Some(tr("Compiled Rhai sequence.").to_string());
                                }
                                Err(e) => self.rhai_error = Some(e.to_string()),
                            }
                        }
                    });
                });
            if !open {
                self.rhai_editor_open = false;
            }
        }

        self.export_modal.draw(
            ctx,
            &self.sequence,
            world.project_root.as_deref(),
            exports_dir,
        )
    }
}

fn upsert_property_key(
    seq: &mut Sequence,
    entity: &str,
    property: EntityProperty,
    time: f32,
    value: TrackValue,
) {
    let kf = Keyframe {
        time,
        value,
        interp: Interpolation::ease_in_out(),
    };
    for track in &mut seq.tracks {
        if let TrackKind::Property {
            target: PropertyTarget::Entity { entity: e, property: p },
            keyframes,
            ..
        } = &mut track.kind
            && e == entity
            && *p == property
        {
            if let Some(existing) = keyframes.iter_mut().find(|k| (k.time - time).abs() < 0.01) {
                existing.value = kf.value;
            } else {
                keyframes.push(kf);
                keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
            }
            return;
        }
    }
    seq.tracks.push(Track {
        name: format!("{entity}.{property:?}"),
        enabled: true,
        muted: false,
        kind: TrackKind::Property {
            target: PropertyTarget::Entity {
                entity: entity.to_string(),
                property,
            },
            keyframes: vec![kf],
            modifiers: Vec::new(),
        },
    });
}
