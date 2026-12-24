//! Fuzzy-searchable Command Palette (`Ctrl+K`) spanning entities, commands, modes, themes, and quick-add presets.

use crate::config::{ExperienceMode, UiThemeStyle};
use crate::icon::Icon;
use crate::locale::tr;
use crate::theme::{self, SpringConfig, lerp_color, spring_scalar, with_alpha};
use egui::{Color32, CornerRadius, Key, Rect, RichText, Stroke, StrokeKind, Vec2};
use flopr_core::ViewMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteCategory {
    Entity,
    Command,
    Mode,
    Theme,
    Add,
}

impl PaletteCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Entity => "Entity",
            Self::Command => "Command",
            Self::Mode => "Mode",
            Self::Theme => "Theme",
            Self::Add => "Add",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    SelectEntity(u64),
    SaveScene,
    TogglePlay,
    ToggleGrid,
    ToggleColliders,
    OpenSettings,
    OpenExport,
    OpenHub,
    OpenProjectNewWindow,
    SetExperienceMode(ExperienceMode),
    SetTheme(UiThemeStyle),
    SpawnPreset(&'static str),
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub category: PaletteCategory,
    pub action: PaletteAction,
}

pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub focus_pending: bool,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected: 0,
            focus_pending: false,
        }
    }
}

impl CommandPaletteState {
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus_pending = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected = 0;
        self.focus_pending = false;
    }

    #[allow(dead_code)]
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }
}

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_ascii_lowercase();
    if let Some(pos) = c.find(&q) {
        let boundary = if pos == 0
            || c.as_bytes()
                .get(pos.wrapping_sub(1))
                .is_some_and(|b| !b.is_ascii_alphanumeric())
        {
            40
        } else {
            0
        };
        return Some(200 + boundary - (pos as i32 * 2) - (c.len() as i32 / 8));
    }

    let mut score = 0i32;
    let mut c_chars = c.char_indices().peekable();
    let mut last_match_idx: Option<usize> = None;
    for qc in q.chars() {
        let mut found = None;
        for (idx, cc) in c_chars.by_ref() {
            if cc == qc {
                found = Some(idx);
                break;
            }
        }
        let idx = found?;
        score += 10;
        if let Some(prev) = last_match_idx {
            if idx == prev + 1 {
                score += 12;
            } else {
                score -= ((idx - prev) as i32).min(8);
            }
        } else if idx == 0 {
            score += 15;
        }
        if idx > 0
            && c.as_bytes()
                .get(idx - 1)
                .is_some_and(|b| !b.is_ascii_alphanumeric())
        {
            score += 8;
        }
        last_match_idx = Some(idx);
    }
    Some(score - (c.len() as i32 / 10))
}

pub fn build_items(
    entities: &[(u64, String, String)],
    view_mode: ViewMode,
    playing: bool,
    has_project_root: bool,
) -> Vec<PaletteItem> {
    let mut items = Vec::with_capacity(entities.len() + 32);

    items.push(PaletteItem {
        title: String::from("Save Scene"),
        subtitle: String::from("Ctrl+S"),
        category: PaletteCategory::Command,
        action: PaletteAction::SaveScene,
    });
    items.push(PaletteItem {
        title: String::from(if playing { "Stop Game" } else { "Play Game" }),
        subtitle: String::from("Run or stop active scene"),
        category: PaletteCategory::Command,
        action: PaletteAction::TogglePlay,
    });
    items.push(PaletteItem {
        title: String::from("Toggle Grid"),
        subtitle: String::from("Show or hide viewport grid"),
        category: PaletteCategory::Command,
        action: PaletteAction::ToggleGrid,
    });
    items.push(PaletteItem {
        title: String::from("Toggle Colliders"),
        subtitle: String::from("Show or hide physics colliders"),
        category: PaletteCategory::Command,
        action: PaletteAction::ToggleColliders,
    });
    items.push(PaletteItem {
        title: String::from("Open Settings"),
        subtitle: String::from("Editor appearance and behavior"),
        category: PaletteCategory::Command,
        action: PaletteAction::OpenSettings,
    });
    items.push(PaletteItem {
        title: String::from("Open Export"),
        subtitle: String::from("Export game build"),
        category: PaletteCategory::Command,
        action: PaletteAction::OpenExport,
    });
    items.push(PaletteItem {
        title: String::from("Open Hub"),
        subtitle: String::from("Return to project hub"),
        category: PaletteCategory::Command,
        action: PaletteAction::OpenHub,
    });
    if has_project_root {
        items.push(PaletteItem {
            title: String::from("Open Project in New Window"),
            subtitle: String::from("Launch parallel editor window"),
            category: PaletteCategory::Command,
            action: PaletteAction::OpenProjectNewWindow,
        });
    }

    for mode in ExperienceMode::ALL {
        items.push(PaletteItem {
            title: format!("Mode: {}", mode.label()),
            subtitle: String::from(mode.subtitle()),
            category: PaletteCategory::Mode,
            action: PaletteAction::SetExperienceMode(mode),
        });
    }

    for style in UiThemeStyle::ALL {
        items.push(PaletteItem {
            title: format!("Theme: {}", style.label()),
            subtitle: String::from(style.subtitle()),
            category: PaletteCategory::Theme,
            action: PaletteAction::SetTheme(style),
        });
    }

    let add_presets: &[(&'static str, &'static str)] = match view_mode {
        ViewMode::Mode3D => &[
            ("Cube", "Add 3D cube mesh"),
            ("Sphere", "Add 3D sphere mesh"),
            ("Plane", "Add 3D ground plane"),
            ("Sun Light 3D", "Add directional sun light"),
            ("Point Light 3D", "Add point light 3D"),
            ("Camera", "Add camera entity"),
            ("GLTF Model", "Add 3D model entity"),
            ("UI Keycap", "Add HUD keycap prompt"),
        ],
        ViewMode::Mode2D => &[
            ("Sprite", "Add 2D sprite entity"),
            ("Particles", "Add 2D particle emitter"),
            ("TileMap", "Add 2D tilemap"),
            ("Camera", "Add camera entity"),
            ("UI Label", "Add UI text label"),
            ("UI Button", "Add UI button"),
            ("UI Bar", "Add UI progress bar"),
            ("UI Keycap", "Add HUD keycap prompt"),
        ],
    };
    for &(preset, desc) in add_presets {
        items.push(PaletteItem {
            title: format!("Add {preset}"),
            subtitle: String::from(desc),
            category: PaletteCategory::Add,
            action: PaletteAction::SpawnPreset(preset),
        });
    }

    for (id, name, tag) in entities {
        let subtitle = if tag.is_empty() {
            format!("Entity #{id}")
        } else {
            format!("{tag} · #{id}")
        };
        items.push(PaletteItem {
            title: name.clone(),
            subtitle,
            category: PaletteCategory::Entity,
            action: PaletteAction::SelectEntity(*id),
        });
    }

    items
}

pub fn filter_items<'a>(items: &'a [PaletteItem], query: &str) -> Vec<&'a PaletteItem> {
    let mut scored: Vec<(i32, usize, &'a PaletteItem)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let best_title = fuzzy_score(query, &item.title);
            let best_sub = fuzzy_score(query, &item.subtitle).map(|s| s - 25);
            let best_cat = fuzzy_score(query, item.category.label()).map(|s| s - 40);
            let score = [best_title, best_sub, best_cat].into_iter().flatten().max()?;
            Some((score, idx, item))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.truncate(40);
    scored.into_iter().map(|(_, _, item)| item).collect()
}

pub fn draw_command_palette(
    ctx: &egui::Context,
    state: &mut CommandPaletteState,
    items: &[PaletteItem],
) -> Option<PaletteAction> {
    let open_t = spring_scalar(
        ctx,
        egui::Id::unique("cmd_palette_open_t"),
        if state.open { 1.0 } else { 0.0 },
        SpringConfig::SPATIAL.stiffness,
        SpringConfig::SPATIAL.damping,
    )
    .clamp(0.0, 1.0);

    if !state.open && open_t <= 0.02 {
        return None;
    }

    let p = theme::palette();
    let screen = ctx.content_rect();
    let filtered = filter_items(items, &state.query);
    if filtered.is_empty() {
        state.selected = 0;
    } else if state.selected >= filtered.len() {
        state.selected = filtered.len() - 1;
    }

    let mut chosen: Option<PaletteAction> = None;
    let mut close_now = false;

    if state.open {
        let (up, down, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        if esc {
            close_now = true;
        } else if !filtered.is_empty() {
            if down {
                state.selected = (state.selected + 1) % filtered.len();
            }
            if up {
                state.selected = if state.selected == 0 {
                    filtered.len() - 1
                } else {
                    state.selected - 1
                };
            }
            if enter {
                chosen = Some(filtered[state.selected].action.clone());
                close_now = true;
            }
        }
    }

    let scrim_layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("cmd_pal_scrim"));
    let scrim_painter = ctx.layer_painter(scrim_layer);
    scrim_painter.rect_filled(screen, 0.0, Color32::from_black_alpha((open_t * 110.0).round() as u8));

    let width = (screen.width() * 0.52).clamp(380.0, 620.0);
    let y_off = (1.0 - open_t) * -14.0;
    let anchor = egui::pos2(screen.center().x, screen.top() + screen.height() * 0.16 + y_off);

    let area_resp = egui::Area::new(egui::Id::unique("cmd_palette_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .pivot(egui::Align2::CENTER_TOP)
        .interactable(state.open)
        .show(ctx, |ui| {
            ui.set_width(width);
            let frame = if p.is_glass() {
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(20)
                    .inner_margin(12)
                    .shadow(egui::Shadow {
                        offset: [0, 18],
                        blur: 36,
                        spread: 0,
                        color: Color32::from_black_alpha(155),
                    })
            } else {
                theme::modal_card_frame().inner_margin(12)
            };
            frame.show(ui, |ui| {
                let mut draw_body = |ui: &mut egui::Ui| {
                    ui.set_width(width - 24.0);
                    ui.horizontal(|ui| {
                        Icon::Search.show(ui, p.muted);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut state.query)
                                .hint_text(tr("Type a command, entity, mode, or asset..."))
                                .frame(egui::Frame::NONE)
                                .font(egui::FontId::proportional(15.0))
                                .desired_width(ui.available_width() - 48.0),
                        );
                        if state.focus_pending {
                            resp.request_focus();
                            state.focus_pending = false;
                        }
                        if resp.changed() {
                            state.selected = 0;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::new()
                                .fill(p.surface_high)
                                .corner_radius(6)
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Esc").small().color(p.muted));
                                });
                        });
                    });
                    ui.add_space(6.0);
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        ui.cursor().top(),
                        Stroke::new(1.0, with_alpha(p.border, 120)),
                    );
                    ui.add_space(6.0);

                    if filtered.is_empty() {
                        ui.add_space(12.0);
                        ui.centered_and_justified(|ui| {
                            ui.label(RichText::new(tr("No matching commands")).color(p.muted));
                        });
                        ui.add_space(12.0);
                        return;
                    }

                    egui::ScrollArea::vertical()
                        .max_height((screen.height() * 0.46).clamp(220.0, 420.0))
                        .show(ui, |ui| {
                            let row_r = if p.is_pro_studio() { 5 } else { 10 };
                            for (idx, item) in filtered.iter().enumerate() {
                                let is_sel = idx == state.selected;
                                let (row_rect, row_resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 36.0),
                                    egui::Sense::click(),
                                );
                                if row_resp.hovered() {
                                    state.selected = idx;
                                }
                                let bg = if is_sel {
                                    if p.is_glass() {
                                        with_alpha(p.accent, 52)
                                    } else {
                                        p.selected
                                    }
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if bg.a() > 0 {
                                    ui.painter().rect(
                                        row_rect,
                                        CornerRadius::same(row_r),
                                        bg,
                                        if is_sel {
                                            Stroke::new(1.0, with_alpha(p.accent, 110))
                                        } else {
                                            Stroke::NONE
                                        },
                                        StrokeKind::Inside,
                                    );
                                }
                                let title_col = if is_sel { p.text } else { lerp_color(p.text, p.muted, 0.12) };
                                ui.painter().text(
                                    egui::pos2(row_rect.left() + 12.0, row_rect.center().y - 6.0),
                                    egui::Align2::LEFT_CENTER,
                                    tr(&item.title),
                                    egui::FontId::new(13.5, egui::FontFamily::Name("editor heading".into())),
                                    title_col,
                                );
                                ui.painter().text(
                                    egui::pos2(row_rect.left() + 12.0, row_rect.center().y + 8.5),
                                    egui::Align2::LEFT_CENTER,
                                    &item.subtitle,
                                    egui::FontId::proportional(11.0),
                                    p.muted,
                                );
                                let badge = Rect::from_min_size(
                                    egui::pos2(row_rect.right() - 74.0, row_rect.center().y - 9.0),
                                    Vec2::new(62.0, 18.0),
                                );
                                ui.painter().rect_filled(
                                    badge,
                                    CornerRadius::same(6),
                                    with_alpha(p.surface_high, 190),
                                );
                                ui.painter().text(
                                    badge.center(),
                                    egui::Align2::CENTER_CENTER,
                                    item.category.label(),
                                    egui::FontId::proportional(10.5),
                                    if is_sel { p.accent } else { p.muted },
                                );
                                if is_sel {
                                    row_resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                if row_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    chosen = Some(item.action.clone());
                                    close_now = true;
                                }
                            }
                        });
                };

                if p.is_glass() {
                    crate::glass::frosted_contents(
                        ui,
                        frame,
                        false,
                        crate::glass::GlassVariant::FloatingPill,
                        None,
                        draw_body,
                    );
                } else {
                    draw_body(ui);
                }
            });
        });

    if state.open
        && !close_now
        && ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| !area_resp.response.rect.contains(pos))
    {
        close_now = true;
    }

    if close_now {
        state.close();
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_scoring_ranks_exact_prefix_above_subsequence() {
        let exact = fuzzy_score("save", "Save Scene").expect("prefix matches");
        let sub = fuzzy_score("save", "Shadow Volume").unwrap_or(-1000);
        assert!(exact > sub);
        assert!(fuzzy_score("zzz", "Save Scene").is_none());
        assert_eq!(fuzzy_score("", "Anything"), Some(0));
    }

    #[test]
    fn filter_items_returns_relevant_modes_themes_and_entities() {
        let entities = vec![
            (1, String::from("Player"), String::from("hero")),
            (2, String::from("Floor"), String::new()),
        ];
        let items = build_items(&entities, ViewMode::Mode3D, false, true);
        let player_hits = filter_items(&items, "plr");
        assert!(player_hits.iter().any(|i| i.action == PaletteAction::SelectEntity(1)));

        let pro_hits = filter_items(&items, "pro studio");
        assert!(
            pro_hits
                .iter()
                .any(|i| i.action == PaletteAction::SetTheme(UiThemeStyle::ProStudio))
        );

        let vibe_hits = filter_items(&items, "vibe");
        assert!(
            vibe_hits
                .iter()
                .any(|i| i.action == PaletteAction::SetExperienceMode(ExperienceMode::VibeCoder))
        );

        let cube_hits = filter_items(&items, "add cube");
        assert!(
            cube_hits
                .iter()
                .any(|i| i.action == PaletteAction::SpawnPreset("Cube"))
        );
    }
}
