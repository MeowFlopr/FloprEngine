use crate::locale::tr;
use crate::icon::{Icon, icon_button};
use crate::theme::{
    self, lerp_color, modal_card_frame, paint_glass_sheen, spring_scalar, with_alpha,
};
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AddObjectCategory {
    #[default]
    All,
    Basic,
    Mode2D,
    Ui,
    Mode3D,
    Lights,
}

impl AddObjectCategory {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Basic,
        Self::Mode2D,
        Self::Ui,
        Self::Mode3D,
        Self::Lights,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Basic => "Basic",
            Self::Mode2D => "2D",
            Self::Ui => "UI",
            Self::Mode3D => "3D",
            Self::Lights => "Lights",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ObjectPreset {
    pub name: &'static str,
    pub short: &'static str,
    pub category: AddObjectCategory,
    pub icon: Icon,
}

pub const OBJECT_PRESETS: &[ObjectPreset] = &[
    ObjectPreset {
        name: "Folder / Group",
        short: "Folder / Group",
        category: AddObjectCategory::Basic,
        icon: Icon::Folder,
    },
    ObjectPreset {
        name: "Empty",
        short: "Empty",
        category: AddObjectCategory::Basic,
        icon: Icon::Entity,
    },
    ObjectPreset {
        name: "Camera",
        short: "Camera",
        category: AddObjectCategory::Basic,
        icon: Icon::Camera,
    },
    ObjectPreset {
        name: "Sprite",
        short: "Sprite",
        category: AddObjectCategory::Mode2D,
        icon: Icon::Sprite,
    },
    ObjectPreset {
        name: "Particles",
        short: "Particles",
        category: AddObjectCategory::Mode2D,
        icon: Icon::Particles,
    },
    ObjectPreset {
        name: "TileMap",
        short: "TileMap",
        category: AddObjectCategory::Mode2D,
        icon: Icon::Tile,
    },
    ObjectPreset {
        name: "UI Label",
        short: "Label",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Bar",
        short: "Progress Bar",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Keycap",
        short: "Keycap",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Button",
        short: "Button",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI HBox",
        short: "HBox Layout",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI VBox",
        short: "VBox Layout",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Margin",
        short: "Margin Box",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Scroll",
        short: "Scroll Box",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Grid",
        short: "Grid Box",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Slider",
        short: "Slider",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI Toggle",
        short: "Toggle",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "UI TextInput",
        short: "Text Input",
        category: AddObjectCategory::Ui,
        icon: Icon::Screen,
    },
    ObjectPreset {
        name: "Cube",
        short: "Cube",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Plane",
        short: "Plane",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Sphere",
        short: "Sphere",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Capsule",
        short: "Capsule",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Cylinder",
        short: "Cylinder",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Torus",
        short: "Torus",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "GLTF Model",
        short: "GLTF Model",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: wall_corner",
        short: "Wall Corner",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: window_frame",
        short: "Window Frame",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: pipe_bracket",
        short: "Pipe Bracket",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: floor_drain",
        short: "Floor Drain",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: wall_lamp",
        short: "Wall Lamp",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: sign_plate",
        short: "Sign Plate",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Kit: metal_grate",
        short: "Metal Grate",
        category: AddObjectCategory::Mode3D,
        icon: Icon::Cube,
    },
    ObjectPreset {
        name: "Sun Light 3D",
        short: "Sun Light",
        category: AddObjectCategory::Lights,
        icon: Icon::Scene,
    },
    ObjectPreset {
        name: "Point Light 3D",
        short: "Point Light",
        category: AddObjectCategory::Lights,
        icon: Icon::Scene,
    },
];

#[derive(Default)]
pub struct AddObjectState {
    pub open: bool,
    pub search: String,
    pub category: AddObjectCategory,
    pub focus_search: bool,
    pub anchor_pos: Option<Pos2>,
}

impl AddObjectState {
    pub fn open_at(&mut self, pos: Option<Pos2>) {
        self.open = true;
        self.search.clear();
        self.category = AddObjectCategory::All;
        self.focus_search = true;
        self.anchor_pos = pos;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.focus_search = false;
    }
}

pub fn filter_presets(category: AddObjectCategory, query: &str) -> Vec<&'static ObjectPreset> {
    let q = query.trim().to_lowercase();
    OBJECT_PRESETS
        .iter()
        .filter(|preset| {
            let cat_ok = category == AddObjectCategory::All || preset.category == category;
            let text_ok = q.is_empty()
                || [preset.name, preset.short, preset.category.label()]
                    .into_iter()
                    .any(|label| label.to_lowercase().contains(&q) || tr(label).to_lowercase().contains(&q));
            cat_ok && text_ok
        })
        .collect()
}

pub fn draw_add_object_popover(
    ctx: &egui::Context,
    state: &mut AddObjectState,
) -> Option<&'static str> {
    let anim_id = egui::Id::unique("add_object_pop_t");
    if !state.open {
        theme::reset_motion(ctx, anim_id, 0.0);
        return None;
    }

    let p = theme::palette();
    let pop_raw = spring_scalar(ctx, anim_id, 1.0, 380.0, 22.0);
    let screen = ctx.content_rect();
    let card_w = 368.0_f32.min((screen.width() - 24.0).max(240.0));
    let est_h = 410.0_f32.min((screen.height() - 24.0).max(220.0));
    let default_pos = Pos2::new(screen.center().x - card_w * 0.5, screen.center().y - est_h * 0.5);
    let raw_pos = state.anchor_pos.unwrap_or(default_pos);
    let clamped_x = raw_pos.x.clamp(screen.left() + 10.0, (screen.right() - card_w - 10.0).max(screen.left() + 10.0));
    let clamped_y = raw_pos.y.clamp(screen.top() + 10.0, (screen.bottom() - est_h - 10.0).max(screen.top() + 10.0));
    let pos = Pos2::new(clamped_x, clamped_y + (1.0 - pop_raw) * 14.0);

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.close();
        return None;
    }

    let mut chosen: Option<&'static str> = None;
    let mut card_rect = Rect::NOTHING;

    egui::Area::new(egui::Id::unique("add_object_popover"))
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(card_w);
            let frame_resp = modal_card_frame()
                .inner_margin(14)
                .show(ui, |ui| {
                    egui::Sides::new().show(
                        ui,
                        |ui| {
                            Icon::Plus.show(ui, p.accent);
                            ui.label(theme::heading(tr("Add Object"), 16.0));
                        },
                        |ui| {
                            egui::Frame::new()
                                .fill(p.header)
                                .corner_radius(8)
                                .inner_margin(egui::Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new("Shift+A").small().color(p.muted));
                                });
                            if icon_button(ui, Icon::Close, "Close", true, false).clicked() {
                                state.close();
                            }
                        },
                    );

                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(if p.is_glass() {
                            with_alpha(p.shell, 195)
                        } else {
                            p.shell
                        })
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(12)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                Icon::Search.show(ui, p.muted);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.search)
                                        .frame(egui::Frame::NONE)
                                        .hint_text(tr("Search Sprite, Cube, UI Button, Light..."))
                                        .desired_width(ui.available_width()),
                                );
                                if state.focus_search {
                                    resp.request_focus();
                                    state.focus_search = false;
                                }
                            });
                        });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                        for cat in AddObjectCategory::ALL {
                            let active = state.category == cat;
                            let (pill_rect, pill_resp) = ui.allocate_exact_size(
                                Vec2::new(if cat == AddObjectCategory::All { 40.0 } else { 52.0 }, 24.0),
                                egui::Sense::click(),
                            );
                            let fill = if active {
                                p.primary
                            } else if pill_resp.hovered() {
                                p.elevated
                            } else {
                                p.header
                            };
                            let text_col = if active {
                                p.on_primary
                            } else if pill_resp.hovered() {
                                p.text
                            } else {
                                p.muted
                            };
                            ui.painter().rect_filled(pill_rect, CornerRadius::same(12), fill);
                            ui.painter().text(
                                pill_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                tr(cat.label()),
                                egui::FontId::new(12.0, egui::FontFamily::Name("editor heading".into())),
                                text_col,
                            );
                            if pill_resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                state.category = cat;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    let items = filter_presets(state.category, &state.search);
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !items.is_empty() {
                        chosen = Some(items[0].name);
                    }

                    let max_scroll_h = (screen.height() - 180.0).clamp(120.0, 260.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_scroll_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if items.is_empty() {
                                ui.weak(tr("No matching objects"));
                                return;
                            }
                            let col_gap = 6.0;
                            let col_w = ((ui.available_width() - col_gap) * 0.5).max(120.0);
                            for pair in items.chunks(2) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = col_gap;
                                    for preset in pair {
                                        if draw_preset_tile(ui, preset, Vec2::new(col_w, 34.0))
                                            .clicked()
                                        {
                                            chosen = Some(preset.name);
                                        }
                                    }
                                });
                                ui.add_space(5.0);
                            }
                        });
                });
            card_rect = frame_resp.response.rect;
            paint_glass_sheen(ui.painter(), card_rect, 20);
        });

    if chosen.is_some() {
        state.close();
        return chosen;
    }

    let clicked_outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pt| !card_rect.contains(pt))
    });
    if clicked_outside {
        state.close();
    }
    None
}

fn draw_preset_tile(ui: &mut egui::Ui, preset: &ObjectPreset, size: Vec2) -> egui::Response {
    let p = theme::palette();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("preset_h"),
        if response.hovered() { 1.0 } else { 0.0 },
        420.0,
        26.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let fill = lerp_color(p.header, p.elevated, hover_t);
        let stroke = lerp_color(
            with_alpha(p.border, 100),
            p.accent,
            hover_t * 0.85,
        );
        ui.painter().rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let ic_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            Vec2::splat(15.0),
        );
        preset.icon.paint(
            ui,
            ic_rect,
            lerp_color(p.muted, p.accent, 0.35 + 0.65 * hover_t),
        );
        ui.painter().text(
            egui::pos2(rect.left() + 34.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(preset.short),
            egui::FontId::proportional(13.0),
            lerp_color(p.text, Color32::WHITE, hover_t * 0.3),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_catalog_filters_by_category_and_search() {
        assert_eq!(OBJECT_PRESETS.len(), 34);
        assert_eq!(filter_presets(AddObjectCategory::All, "").len(), 34);
        assert_eq!(filter_presets(AddObjectCategory::Lights, "").len(), 2);
        assert_eq!(filter_presets(AddObjectCategory::Mode3D, "").len(), 14);
        let all = filter_presets(AddObjectCategory::All, "");
        for name in [
            "Folder / Group", "Empty", "Camera", "Sprite", "Particles", "TileMap",
            "UI Label", "UI Bar", "UI Keycap", "UI Button", "UI HBox", "UI VBox", "UI Margin",
            "UI Scroll", "UI Grid", "UI Slider", "UI Toggle", "UI TextInput",
            "Cube", "Plane", "Sphere", "Capsule", "Cylinder", "Torus", "GLTF Model",
            "Sun Light 3D", "Point Light 3D",
        ] {
            assert_eq!(all.iter().filter(|p| p.name == name).count(), 1, "{name}");
        }
        let kit = flopr_mesh::env_kit::env_kit_catalog();
        assert_eq!(kit.len(), 7);
        for piece in kit {
            let name = format!("Kit: {}", piece.id);
            assert_eq!(all.iter().filter(|p| p.name == name).count(), 1, "{name}");
            for query in [piece.id.to_owned(), piece.id.replace('_', " ")] {
                let hits = filter_presets(AddObjectCategory::Mode3D, &query);
                assert_eq!(hits.len(), 1, "{query}");
                assert_eq!(hits[0].name, name);
            }
        }
        let hits = filter_presets(AddObjectCategory::All, "slider");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "UI Slider");
    }
}
