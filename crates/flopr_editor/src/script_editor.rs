use crate::locale::tr;
use crate::{ACCENT, BORDER, EditorApp, HEADER, MUTED, PRIMARY, SHELL, TEXT, ViewportTab};
use egui::{
    Color32, RichText, TextFormat,
    text::{CCursor, CCursorRange, LayoutJob},
};
use flopr_core::LogLevel;
use std::fs;
use std::path::Path;

#[derive(Clone)]
pub(crate) struct ScriptTab {
    pub(crate) path: String,
    pub(crate) text: String,
    pub(crate) saved_text: String,
    pub(crate) status: String,
    pub(crate) is_error: bool,
    pub(crate) error_line: Option<usize>,
}

impl ScriptTab {
    pub(crate) fn is_dirty(&self) -> bool {
        self.text != self.saved_text
    }

    pub(crate) fn title(&self) -> String {
        let base = Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&self.path);
        if self.is_dirty() {
            format!("{base}*")
        } else {
            base.to_string()
        }
    }
}

#[derive(Default)]
pub(crate) struct ScriptEditorState {
    pub(crate) tabs: Vec<ScriptTab>,
    pub(crate) active_idx: Option<usize>,
    pub(crate) find_open: bool,
    pub(crate) find_query: String,
    pub(crate) find_case_sensitive: bool,
    pub(crate) find_match_idx: usize,
    pub(crate) focus_find_input: bool,
    pub(crate) pending_cursor_range: Option<(usize, usize)>,
}

impl ScriptEditorState {
    pub(crate) fn active_path(&self) -> Option<&str> {
        self.active_idx
            .and_then(|idx| self.tabs.get(idx))
            .map(|t| t.path.as_str())
    }
}

impl EditorApp {
    pub(crate) fn draw_script_editor(&mut self, ui: &mut egui::Ui) {
        if self.script_editor.tabs.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.weak(tr("Open a .rhai script from Assets or Inspector to edit it here."));
            });
            return;
        }

        let ctrl_s = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::S)
        });
        let ctrl_f = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::F)
        });
        if ctrl_f {
            self.script_editor.find_open = true;
            self.script_editor.focus_find_input = true;
        }

        let mut close_idx: Option<usize> = None;
        let mut switch_idx: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (idx, tab) in self.script_editor.tabs.iter().enumerate() {
                let active = self.script_editor.active_idx == Some(idx);
                let fill = if active { HEADER } else { SHELL };
                let stroke = if active {
                    egui::Stroke::new(1.0, ACCENT)
                } else {
                    egui::Stroke::new(1.0, BORDER)
                };
                egui::Frame::new()
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(4)
                    .inner_margin(egui::Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let lbl = if active {
                                RichText::new(tab.title()).strong().color(TEXT)
                            } else {
                                RichText::new(tab.title()).color(MUTED)
                            };
                            if ui
                                .add(egui::Button::new(lbl).frame_when_inactive(false))
                                .on_hover_text(&tab.path)
                                .clicked()
                            {
                                switch_idx = Some(idx);
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("x").small().color(MUTED))
                                        .frame_when_inactive(false),
                                )
                                .on_hover_text(tr("Close tab"))
                                .clicked()
                            {
                                close_idx = Some(idx);
                            }
                        });
                    });
            }
        });
        if let Some(idx) = switch_idx {
            self.script_editor.active_idx = Some(idx);
        }
        if let Some(idx) = close_idx {
            self.script_editor.tabs.remove(idx);
            if self.script_editor.tabs.is_empty() {
                self.script_editor.active_idx = None;
                return;
            }
            let cur = self.script_editor.active_idx.unwrap_or(0);
            self.script_editor.active_idx = Some(
                if idx < cur {
                    cur.saturating_sub(1)
                } else {
                    cur.min(self.script_editor.tabs.len() - 1)
                },
            );
        }

        let Some(active_idx) = self.script_editor.active_idx else {
            return;
        };
        if active_idx >= self.script_editor.tabs.len() {
            return;
        }

        let mut save_requested = ctrl_s;
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(tr("Save & Reload (Ctrl+S)")).fill(PRIMARY))
                .clicked()
            {
                save_requested = true;
            }
            if ui.button(tr("Find (Ctrl+F)")).clicked() {
                self.script_editor.find_open = !self.script_editor.find_open;
                if self.script_editor.find_open {
                    self.script_editor.focus_find_input = true;
                }
            }
            let tab = &self.script_editor.tabs[active_idx];
            if !tab.status.is_empty() {
                let col = if tab.is_error {
                    Color32::from_rgb(245, 118, 118)
                } else {
                    Color32::from_rgb(113, 214, 164)
                };
                ui.label(RichText::new(&tab.status).color(col));
            }
        });

        if save_requested {
            let (rel, source) = {
                let tab = &self.script_editor.tabs[active_idx];
                (tab.path.clone(), tab.text.clone())
            };
            let res = self.runtime.execute_tool(
                "write_script",
                &serde_json::json!({
                    "path": rel,
                    "source": source
                }),
                None,
            );
            let tab = &mut self.script_editor.tabs[active_idx];
            if res.ok {
                tab.saved_text = tab.text.clone();
                tab.is_error = false;
                tab.error_line = None;
                tab.status = String::from("[OK] Compiled & reloaded");
            } else {
                let err = res.error.unwrap_or_default();
                let err_line = parse_rhai_error_line(&err);
                tab.is_error = true;
                tab.error_line = err_line;
                tab.status = match err_line {
                    Some(ln) => format!("[ERROR line {ln}] {err}"),
                    None => format!("[ERROR] {err}"),
                };
            }
        }

        if self.script_editor.find_open {
            let matches = find_match_ranges(
                &self.script_editor.tabs[active_idx].text,
                &self.script_editor.find_query,
                self.script_editor.find_case_sensitive,
            );
            if !matches.is_empty() {
                self.script_editor.find_match_idx %= matches.len();
            } else {
                self.script_editor.find_match_idx = 0;
            }
            let mut jump_to_match = false;
            ui.horizontal(|ui| {
                ui.label(tr("Find:"));
                let find_id = ui.make_persistent_id("script_find_input");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.script_editor.find_query)
                        .id(find_id)
                        .desired_width(180.0)
                        .hint_text("search..."),
                );
                if self.script_editor.focus_find_input {
                    resp.request_focus();
                    self.script_editor.focus_find_input = false;
                }
                if resp.changed() {
                    self.script_editor.find_match_idx = 0;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if !matches.is_empty() {
                        self.script_editor.find_match_idx =
                            (self.script_editor.find_match_idx + 1) % matches.len();
                        jump_to_match = true;
                    }
                    resp.request_focus();
                }
                if ui
                    .selectable_label(self.script_editor.find_case_sensitive, "Aa")
                    .on_hover_text(tr("Case sensitive"))
                    .clicked()
                {
                    self.script_editor.find_case_sensitive =
                        !self.script_editor.find_case_sensitive;
                    self.script_editor.find_match_idx = 0;
                }
                if ui
                    .add_enabled(!matches.is_empty(), egui::Button::new(tr("Prev")))
                    .clicked()
                {
                    self.script_editor.find_match_idx = if self.script_editor.find_match_idx == 0 {
                        matches.len() - 1
                    } else {
                        self.script_editor.find_match_idx - 1
                    };
                    jump_to_match = true;
                }
                if ui
                    .add_enabled(!matches.is_empty(), egui::Button::new(tr("Next")))
                    .clicked()
                {
                    self.script_editor.find_match_idx =
                        (self.script_editor.find_match_idx + 1) % matches.len();
                    jump_to_match = true;
                }
                let counter = if matches.is_empty() {
                    String::from("0 / 0")
                } else {
                    format!("{} / {}", self.script_editor.find_match_idx + 1, matches.len())
                };
                ui.label(RichText::new(counter).small().color(MUTED));
                if ui.button("X").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.script_editor.find_open = false;
                }
            });
            if jump_to_match && let Some(&(b0, b1)) = matches.get(self.script_editor.find_match_idx) {
                let text = &self.script_editor.tabs[active_idx].text;
                let c0 = text[..b0].chars().count();
                let c1 = text[..b1].chars().count();
                self.script_editor.pending_cursor_range = Some((c0, c1));
            }
        }

        ui.separator();

        let tab_path = self.script_editor.tabs[active_idx].path.clone();
        let error_line = self.script_editor.tabs[active_idx].error_line;
        let editor_id = ui.make_persistent_id(("script_code_editor", &tab_path));

        if ui.ctx().memory(|m| m.has_focus(editor_id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            let tab = &mut self.script_editor.tabs[active_idx];
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id) {
                let range = state
                    .cursor
                    .char_range()
                    .unwrap_or(CCursorRange::one(CCursor::new(tab.text.chars().count())));
                let [min_c, max_c] = range.sorted_cursors();
                let min_idx: usize = min_c.index.into();
                let max_idx: usize = max_c.index.into();
                let b0 = char_idx_to_byte(&tab.text, min_idx);
                let b1 = char_idx_to_byte(&tab.text, max_idx);
                tab.text.replace_range(b0..b1, "    ");
                let new_idx = min_idx + 4;
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(new_idx))));
                state.store(ui.ctx(), editor_id);
            }
        }

        if let Some((c0, c1)) = self.script_editor.pending_cursor_range.take() {
            let mut state = egui::TextEdit::load_state(ui.ctx(), editor_id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(c0), CCursor::new(c1))));
            state.store(ui.ctx(), editor_id);
            ui.ctx().memory_mut(|m| m.request_focus(editor_id));
        }

        let font_id = egui::TextStyle::Monospace.resolve(ui.style());
        let search_ranges = if self.script_editor.find_open {
            find_match_ranges(
                &self.script_editor.tabs[active_idx].text,
                &self.script_editor.find_query,
                self.script_editor.find_case_sensitive,
            )
        } else {
            Vec::new()
        };
        let active_match = self.script_editor.find_match_idx;

        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap_width: f32| {
            let mut job = highlight_rhai_with_search(
                buf.as_str(),
                font_id.clone(),
                &search_ranges,
                active_match,
            );
            job.wrap.max_width = f32::INFINITY;
            ui.fonts_mut(|f| f.layout_job(job))
        };

        let text_buf = &mut self.script_editor.tabs[active_idx].text;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let row_height = ui.fonts_mut(|f| f.row_height(&font_id));
                let line_count = text_buf.split('\n').count().max(1);
                let total_h = (line_count as f32 * row_height + 16.0).max(ui.available_height());

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (gutter_rect, _) =
                        ui.allocate_exact_size(egui::vec2(46.0, total_h), egui::Sense::hover());
                    ui.painter().rect_filled(gutter_rect, 2.0, SHELL);

                    let output = egui::TextEdit::multiline(text_buf)
                        .id(editor_id)
                        .code_editor()
                        .lock_focus(true)
                        .desired_width(f32::INFINITY)
                        .desired_rows(line_count.max(24))
                        .layouter(&mut layouter)
                        .show(ui);

                    for (idx, placed) in output.galley.rows.iter().enumerate() {
                        let line_num = idx + 1;
                        let y = output.galley_pos.y + placed.pos.y;
                        let is_err = error_line == Some(line_num);
                        if is_err {
                            let err_bg = egui::Rect::from_min_size(
                                egui::pos2(gutter_rect.min.x, y),
                                egui::vec2(gutter_rect.width(), row_height),
                            );
                            ui.painter().rect_filled(
                                err_bg,
                                0.0,
                                Color32::from_rgba_unmultiplied(160, 42, 42, 120),
                            );
                        }
                        let num_color = if is_err {
                            Color32::from_rgb(255, 130, 130)
                        } else {
                            MUTED
                        };
                        ui.painter().text(
                            egui::pos2(gutter_rect.max.x - 6.0, y),
                            egui::Align2::RIGHT_TOP,
                            format!("{line_num}"),
                            font_id.clone(),
                            num_color,
                        );
                    }
                });
            });
    }

    pub(crate) fn open_script_in_editor(&mut self, rel_path: &str) {
        if let Some(existing_idx) = self
            .script_editor
            .tabs
            .iter()
            .position(|t| t.path == rel_path)
        {
            self.script_editor.active_idx = Some(existing_idx);
            self.select_viewport(ViewportTab::Script);
            return;
        }
        if let Some(root) = &self.runtime.world.project_root {
            let full = root.join(rel_path);
            match fs::read_to_string(&full) {
                Ok(text) => {
                    self.script_editor.tabs.push(ScriptTab {
                        path: rel_path.to_string(),
                        saved_text: text.clone(),
                        text,
                        status: String::from("Loaded"),
                        is_error: false,
                        error_line: None,
                    });
                    self.script_editor.active_idx = Some(self.script_editor.tabs.len() - 1);
                    self.select_viewport(ViewportTab::Script);
                }
                Err(e) => {
                    self.runtime.world.log(
                        LogLevel::Error,
                        "editor",
                        format!("Failed to open {rel_path}: {e}"),
                    );
                }
            }
        }
    }
}

fn char_idx_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

pub(crate) fn parse_rhai_error_line(err: &str) -> Option<usize> {
    if let Some(pos) = err.find("line ") {
        let rest = &err[pos + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>()
            && n > 0
        {
            return Some(n);
        }
    }
    None
}

pub(crate) fn find_match_ranges(
    text: &str,
    query: &str,
    case_sensitive: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        text.match_indices(query)
            .map(|(s, m)| (s, s + m.len()))
            .collect()
    } else {
        let low_text = text.to_lowercase();
        let low_query = query.to_lowercase();
        if low_query.is_empty() || low_text.len() != text.len() {
            return Vec::new();
        }
        low_text
            .match_indices(&low_query)
            .map(|(s, m)| (s, s + m.len()))
            .collect()
    }
}

#[cfg(test)]
pub(crate) fn highlight_rhai(text: &str, font_id: egui::FontId) -> LayoutJob {
    highlight_rhai_with_search(text, font_id, &[], 0)
}

pub(crate) fn highlight_rhai_with_search(
    text: &str,
    font_id: egui::FontId,
    search_ranges: &[(usize, usize)],
    active_match: usize,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    let col_text = Color32::from_rgb(230, 234, 245);
    let col_kw = Color32::from_rgb(198, 138, 255);
    let col_builtin = Color32::from_rgb(122, 186, 255);
    let col_str = Color32::from_rgb(152, 224, 148);
    let col_num = Color32::from_rgb(245, 190, 112);
    let col_comment = Color32::from_rgb(125, 136, 160);
    let col_punct = Color32::from_rgb(168, 178, 200);
    let bg_match = Color32::from_rgba_unmultiplied(180, 140, 40, 95);
    let bg_active = Color32::from_rgba_unmultiplied(235, 165, 45, 165);

    let push_seg = |job: &mut LayoutJob, seg_start: usize, seg_end: usize, color: Color32| {
        if seg_start >= seg_end {
            return;
        }
        if search_ranges.is_empty() {
            job.append(
                &text[seg_start..seg_end],
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    ..Default::default()
                },
            );
            return;
        }
        let mut cur = seg_start;
        for (m_idx, &(ms, me)) in search_ranges.iter().enumerate() {
            if me <= cur || ms >= seg_end {
                continue;
            }
            let os = ms.max(cur);
            let oe = me.min(seg_end);
            if os > cur {
                job.append(
                    &text[cur..os],
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color,
                        ..Default::default()
                    },
                );
            }
            if oe > os {
                job.append(
                    &text[os..oe],
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color,
                        background: if m_idx == active_match {
                            bg_active
                        } else {
                            bg_match
                        },
                        ..Default::default()
                    },
                );
            }
            cur = oe;
        }
        if cur < seg_end {
            job.append(
                &text[cur..seg_end],
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    ..Default::default()
                },
            );
        }
    };

    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            push_seg(&mut job, start, i, col_comment);
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            push_seg(&mut job, start, i, col_comment);
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == quote {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            push_seg(&mut job, start, i, col_str);
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            push_seg(&mut job, start, i, col_num);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            let color = if is_rhai_keyword(word) {
                col_kw
            } else if is_engine_builtin(word) {
                col_builtin
            } else {
                col_text
            };
            push_seg(&mut job, start, i, color);
            continue;
        }
        if b.is_ascii_whitespace() {
            let start = i;
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            push_seg(&mut job, start, i, col_text);
            continue;
        }
        let start = i;
        let ch_len = text[start..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        push_seg(&mut job, start, i, col_punct);
    }

    job
}

fn is_rhai_keyword(w: &str) -> bool {
    matches!(
        w,
        "fn" | "let"
            | "const"
            | "if"
            | "else"
            | "while"
            | "for"
            | "in"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "switch"
            | "match"
            | "true"
            | "false"
            | "import"
            | "export"
            | "as"
            | "try"
            | "catch"
            | "throw"
            | "private"
            | "this"
    )
}

fn is_engine_builtin(w: &str) -> bool {
    matches!(
        w,
        "on_start"
            | "on_update"
            | "on_collision"
            | "on_collision_enter"
            | "on_collision_exit"
            | "on_trigger"
            | "on_trigger_enter"
            | "on_trigger_exit"
            | "on_event"
            | "self_id"
            | "self_name"
            | "self_tag"
            | "get_x"
            | "get_y"
            | "get_z"
            | "get_world_x"
            | "get_world_y"
            | "set_position"
            | "set_position_2d"
            | "get_vx"
            | "get_vy"
            | "get_vz"
            | "set_velocity"
            | "set_vx"
            | "set_vy"
            | "set_rotation"
            | "get_rot_y"
            | "get_rot_z"
            | "set_scale"
            | "set_color"
            | "set_flip_x"
            | "set_flip_y"
            | "set_frame"
            | "play_anim"
            | "stop_anim"
            | "get_anim"
            | "set_uv_offset"
            | "set_uv_scale"
            | "emit_particles"
            | "emit_particles_on"
            | "set_emitting"
            | "set_emitting_on"
            | "start_timer"
            | "start_timer_repeat"
            | "cancel_timer"
            | "has_timer"
            | "tween"
            | "tween_entity"
            | "tween_ui"
            | "tween_ui_by_id"
            | "cancel_tweens"
            | "cancel_tweens_on"
            | "cancel_ui_tweens"
            | "ease"
            | "move_and_slide"
            | "move_and_slide_mask"
            | "move_entity_and_slide"
            | "move_entity_and_slide_mask"
            | "spawn_particle_burst"
            | "set_entity_flip_y"
            | "set_entity_texture"
            | "set_entity_layer"
            | "set_entity_uv"
            | "play_anim_on"
            | "stop_anim_on"
            | "play_anim_player_on"
            | "crossfade_anim_player_on"
            | "stop_anim_player_on"
            | "set_anim_player_speed_on"
            | "set_ui_group_visible"
            | "set_ui_group_visible_by_id"
            | "unload_scene"
            | "transition_to_scene"
            | "is_transitioning"
            | "set_light_cone"
            | "set_entity_light_cone"
            | "is_grounded"
            | "get_param"
            | "get_param_or"
            | "despawn_self"
            | "set_parent"
            | "clear_parent"
            | "set_tile"
            | "clear_tile"
            | "get_tile"
            | "set_ui_text"
            | "set_ui_progress"
            | "set_ui_visible"
            | "set_ui_visible_chars"
            | "set_ui_alpha"
            | "is_ui_button_clicked"
            | "play_sfx"
            | "play_music"
            | "pause_music"
            | "resume_music"
            | "stop_music"
            | "set_master_volume"
            | "set_sfx_volume"
            | "set_music_volume"
            | "is_key_down"
            | "is_key_just_pressed"
            | "is_key_just_released"
            | "is_action_down"
            | "is_action_just_pressed"
            | "is_action_just_released"
            | "is_mouse_down"
            | "is_mouse_just_pressed"
            | "is_mouse_just_released"
            | "mouse_x"
            | "mouse_y"
            | "mouse_world_x"
            | "mouse_world_y"
            | "set_camera_pos"
            | "set_camera_zoom"
            | "camera_shake"
            | "set_time_scale"
            | "get_time_scale"
            | "quit_game"
            | "rand"
            | "rand_range"
            | "rand_int"
            | "seed_rng"
            | "save_data"
            | "load_data"
            | "dt"
            | "time"
            | "find_id"
            | "find_position"
            | "find_by_name"
            | "find_by_tag"
            | "get_entity"
            | "set_entity_pos"
            | "set_entity_vel"
            | "set_entity_active"
            | "raycast"
            | "raycast_mask"
            | "spawn_sprite"
            | "spawn_prefab"
            | "load_scene"
            | "despawn_by_id"
            | "despawn_by_name"
            | "emit"
            | "get_global"
            | "get_global_or"
            | "set_global"
            | "log"
            | "log_warn"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_rhai_preserves_text_and_splits_tokens() {
        let src = "fn on_update(dt) { let x = 42; set_vx(\"ok\"); // c\n}";
        let job = highlight_rhai(src, egui::FontId::monospace(14.0));
        assert_eq!(job.text, src);
        assert!(job.sections.len() >= 8);
    }

    #[test]
    fn parse_error_line_and_find_matches_work() {
        assert_eq!(
            parse_rhai_error_line("Syntax error: Unexpected token (line 14, position 3)"),
            Some(14)
        );
        assert_eq!(parse_rhai_error_line("Unknown error"), None);

        let ranges = find_match_ranges("let Foo = foo + FOO;", "foo", false);
        assert_eq!(ranges, vec![(4, 7), (10, 13), (16, 19)]);
        let exact = find_match_ranges("let Foo = foo + FOO;", "foo", true);
        assert_eq!(exact, vec![(10, 13)]);
    }
}
