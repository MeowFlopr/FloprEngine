use crate::icon::{Icon, describe_icon_button};
use crate::{ACCENT, EditorApp, MUTED, TEXT, ViewportTab, editor_panel, heading};
use egui::{Color32, RichText};
use flopr_core::{
    Camera, EntityData, Mesh3D, MeshKind, ParticleEmitter2D, Sprite2D, TileMap2D, UiAnchor,
    UiElement, UiKind, UiTextAlign, ViewMode,
};

enum DropAction {
    Reparent(Option<u64>),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum HierarchySortMode {
    #[default]
    CreationOrder,
    NameAsc,
    NameDesc,
    TypeGroup,
}

impl EditorApp {
    pub(crate) fn draw_hierarchy(&mut self, ui: &mut egui::Ui) {
        let max_width = (ui.available_width() * 0.26).max(152.0);
        egui::Panel::left("hierarchy")
            .show_separator_line(false)
            .default_size(232.0)
            .size_range(152.0..=max_width)
            .frame(editor_panel())
            .show(ui, |ui| {
                let header_rect = ui
                    .scope(|ui| {
                        egui::Sides::new().show(
                            ui,
                            |ui| {
                                Icon::Hierarchy.show(ui, MUTED);
                                ui.label(heading("Hierarchy", 15.0));
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let parent_ids: Vec<u64> = self
                                        .runtime
                                        .world
                                        .list_entities()
                                        .into_iter()
                                        .filter(|e| {
                                            !self
                                                .runtime
                                                .world
                                                .children_of(Some(e.id))
                                                .is_empty()
                                        })
                                        .map(|e| e.id)
                                        .collect();
                                    let all_collapsed = !parent_ids.is_empty()
                                        && parent_ids
                                            .iter()
                                            .all(|id| self.hierarchy_collapsed.contains(id));
                                    let (collapse_icon, collapse_tip) = if all_collapsed {
                                        (Icon::ChevronDown, "Expand all groups")
                                    } else {
                                        (Icon::ChevronRight, "Collapse all groups")
                                    };
                                    let collapse_btn = ui.add_enabled(
                                        !parent_ids.is_empty(),
                                        egui::Button::new(collapse_icon.tinted(MUTED))
                                            .min_size(egui::vec2(22.0, 22.0)),
                                    );
                                    if describe_icon_button(collapse_btn, collapse_tip, false)
                                        .clicked()
                                    {
                                        if all_collapsed {
                                            self.hierarchy_collapsed.clear();
                                        } else {
                                            self.hierarchy_collapsed
                                                .extend(parent_ids.iter().copied());
                                        }
                                    }

                                    let sort_label = match self.hierarchy_sort {
                                        HierarchySortMode::CreationOrder => "Sort",
                                        HierarchySortMode::NameAsc => "A-Z",
                                        HierarchySortMode::NameDesc => "Z-A",
                                        HierarchySortMode::TypeGroup => "Type",
                                    };
                                    let sort_active = self.hierarchy_sort
                                        != HierarchySortMode::CreationOrder
                                        || !self.hierarchy_folders_first;
                                    let sort_resp = ui
                                        .menu_button(RichText::new(sort_label).small(), |ui| {
                                            for (mode, label) in [
                                                (
                                                    HierarchySortMode::CreationOrder,
                                                    "Creation order",
                                                ),
                                                (HierarchySortMode::NameAsc, "Name (A-Z)"),
                                                (HierarchySortMode::NameDesc, "Name (Z-A)"),
                                                (HierarchySortMode::TypeGroup, "By type"),
                                            ] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.hierarchy_sort,
                                                        mode,
                                                        label,
                                                    )
                                                    .clicked()
                                                {
                                                    ui.close();
                                                }
                                            }
                                            ui.separator();
                                            ui.checkbox(
                                                &mut self.hierarchy_folders_first,
                                                "Folders first",
                                            );
                                        })
                                        .response;
                                    describe_icon_button(
                                        sort_resp,
                                        "Sort hierarchy",
                                        sort_active,
                                    );

                                    self.draw_add_object(ui);
                                });
                            },
                        );
                    })
                    .response
                    .rect;

                let mut drop_action: Option<DropAction> = None;
                let pointer_pos = ui.input(|i| i.pointer.interact_pos());
                let released = ui.input(|i| i.pointer.any_released());

                if self.hierarchy_drag_id.is_some()
                    && pointer_pos.is_some_and(|p| header_rect.contains(p))
                {
                    ui.painter().rect_stroke(
                        header_rect,
                        4.0,
                        egui::Stroke::new(1.5, ACCENT),
                        egui::StrokeKind::Inside,
                    );
                    if released {
                        drop_action = Some(DropAction::Reparent(None));
                    }
                }

                ui.separator();
                ui.horizontal(|ui| {
                    Icon::Search.show(ui, MUTED);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.hierarchy_filter)
                            .hint_text("Filter entities…")
                            .desired_width(ui.available_width()),
                    );
                });
                ui.add_space(3.0);

                let filter = self.hierarchy_filter.to_lowercase();
                let playing = self.runtime.world.playing;
                let mut visible_order = Vec::new();
                let scroll_resp = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if filter.is_empty() {
                            let mut roots = self.runtime.world.children_of(None);
                            self.sort_hierarchy_ids(&mut roots);
                            for root_id in roots {
                                self.collect_visible_tree(root_id, 0, &mut visible_order);
                            }
                        } else {
                            let mut matches: Vec<u64> = self
                                .runtime
                                .world
                                .list_entities()
                                .into_iter()
                                .filter(|ent| ent.name.to_lowercase().contains(&filter))
                                .map(|ent| ent.id)
                                .collect();
                            self.sort_hierarchy_ids(&mut matches);
                            for id in matches {
                                visible_order.push((id, 0));
                            }
                        }
                        if visible_order.is_empty() {
                            ui.weak(if filter.is_empty() {
                                "No entities"
                            } else {
                                "No matching entities"
                            });
                        } else {
                            let mut range_select: Option<(u64, u64)> = None;
                            let mut row_hit_hovered = false;
                            for &(id, depth) in &visible_order {
                                if let Some(ent) = self.runtime.world.get_entity_data(id) {
                                    let (anchor, row_drop, hovered_row) =
                                        self.draw_hierarchy_row(ui, &ent, depth, playing);
                                    if let Some(a) = anchor {
                                        range_select = Some((a, id));
                                    }
                                    if let Some(target_parent) = row_drop {
                                        drop_action = Some(DropAction::Reparent(target_parent));
                                    }
                                    row_hit_hovered |= hovered_row;
                                }
                            }
                            if let Some((anchor, target)) = range_select {
                                let a_idx = visible_order.iter().position(|(id, _)| *id == anchor);
                                let b_idx = visible_order.iter().position(|(id, _)| *id == target);
                                if let (Some(i0), Some(i1)) = (a_idx, b_idx) {
                                    let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
                                    self.selected_ids.clear();
                                    for &(eid, _) in &visible_order[lo..=hi] {
                                        self.selected_ids.insert(eid);
                                    }
                                    self.selected_id = Some(target);
                                }
                            }
                            if self.hierarchy_drag_id.is_some() && !row_hit_hovered {
                                let avail = ui.available_size();
                                if avail.y > 16.0 {
                                    let (_, empty_rect) = ui
                                        .allocate_space(egui::vec2(ui.available_width(), avail.y));
                                    if pointer_pos.is_some_and(|p| empty_rect.contains(p)) {
                                        ui.painter().rect_stroke(
                                            empty_rect.shrink(2.0),
                                            4.0,
                                            egui::Stroke::new(1.5, ACCENT),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().text(
                                            empty_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "Drop here to move to root",
                                            egui::FontId::proportional(12.0),
                                            ACCENT,
                                        );
                                        if released {
                                            drop_action = Some(DropAction::Reparent(None));
                                        }
                                    }
                                }
                            }
                        }
                    });

                let _ = scroll_resp;

                if let Some(drag_id) = self.hierarchy_drag_id {
                    if let Some(pos) = pointer_pos
                        && let Some(ent) = self.runtime.world.get_entity_data(drag_id)
                    {
                        egui::Area::new(ui.make_persistent_id("hierarchy_drag_tooltip"))
                            .order(egui::Order::Tooltip)
                            .fixed_pos(pos + egui::vec2(12.0, 12.0))
                            .interactable(false)
                            .show(ui.ctx(), |ui| {
                                egui::Frame::popup(ui.style())
                                    .stroke(egui::Stroke::new(1.0, ACCENT))
                                    .show(ui, |ui| {
                                        ui.label(format!("Move: {}", ent.name));
                                    });
                            });
                    }
                    if released {
                        if let Some(DropAction::Reparent(new_parent)) = drop_action {
                            let current_parent = self
                                .runtime
                                .world
                                .get_entity_data(drag_id)
                                .and_then(|e| e.parent);
                            if current_parent != new_parent {
                                self.push_undo();
                                if self.runtime.world.set_parent(drag_id, new_parent).is_ok()
                                    && let Some(pid) = new_parent
                                {
                                    self.hierarchy_collapsed.remove(&pid);
                                }
                            }
                        }
                        self.hierarchy_drag_id = None;
                    }
                }
            });
    }

    fn is_hierarchy_folder(&self, ent: &EntityData) -> bool {
        ent.ui.is_none()
            && ent.tilemap.is_none()
            && ent.particles.is_none()
            && ent.camera.is_none()
            && ent.mesh.is_none()
            && ent.sprite.is_none()
            && (!self.runtime.world.children_of(Some(ent.id)).is_empty()
                || ent.tag.eq_ignore_ascii_case("group")
                || ent.tag.eq_ignore_ascii_case("folder"))
    }

    fn hierarchy_kind_rank(&self, ent: &EntityData) -> u8 {
        if self.is_hierarchy_folder(ent) {
            0
        } else if ent.camera.is_some() {
            1
        } else if ent.tilemap.is_some() {
            2
        } else if ent.sprite.is_some() {
            3
        } else if ent.particles.is_some() {
            4
        } else if ent.mesh.is_some() {
            5
        } else if ent.ui.is_some() {
            6
        } else {
            7
        }
    }

    fn sort_hierarchy_ids(&self, ids: &mut [u64]) {
        if ids.len() <= 1 {
            return;
        }
        let sort_mode = self.hierarchy_sort;
        let folders_first = self.hierarchy_folders_first;
        ids.sort_by(|a_id, b_id| {
            let a = self.runtime.world.get_entity_data(*a_id);
            let b = self.runtime.world.get_entity_data(*b_id);
            match (a, b) {
                (Some(a), Some(b)) => {
                    if folders_first {
                        let fa = self.is_hierarchy_folder(&a);
                        let fb = self.is_hierarchy_folder(&b);
                        if fa != fb {
                            return fb.cmp(&fa);
                        }
                    }
                    match sort_mode {
                        HierarchySortMode::CreationOrder => a.id.cmp(&b.id),
                        HierarchySortMode::NameAsc => a
                            .name
                            .to_lowercase()
                            .cmp(&b.name.to_lowercase())
                            .then_with(|| a.id.cmp(&b.id)),
                        HierarchySortMode::NameDesc => b
                            .name
                            .to_lowercase()
                            .cmp(&a.name.to_lowercase())
                            .then_with(|| a.id.cmp(&b.id)),
                        HierarchySortMode::TypeGroup => self
                            .hierarchy_kind_rank(&a)
                            .cmp(&self.hierarchy_kind_rank(&b))
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                            .then_with(|| a.id.cmp(&b.id)),
                    }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a_id.cmp(b_id),
            }
        });
    }

    fn collect_visible_tree(&self, id: u64, depth: usize, out: &mut Vec<(u64, usize)>) {
        if self.runtime.world.get_entity_data(id).is_none() {
            return;
        }
        out.push((id, depth));
        if depth < 16 && !self.hierarchy_collapsed.contains(&id) {
            let mut children = self.runtime.world.children_of(Some(id));
            self.sort_hierarchy_ids(&mut children);
            for child_id in children {
                self.collect_visible_tree(child_id, depth + 1, out);
            }
        }
    }

    fn draw_hierarchy_row(
        &mut self,
        ui: &mut egui::Ui,
        ent: &EntityData,
        depth: usize,
        playing: bool,
    ) -> (Option<u64>, Option<Option<u64>>, bool) {
        let mut range_anchor = None;
        let mut drop_target: Option<Option<u64>> = None;
        let has_children = !self.runtime.world.children_of(Some(ent.id)).is_empty();
        let (icon, kind, color) = if ent.ui.is_some() {
            (Icon::Screen, "UI element", Color32::from_rgb(191, 171, 232))
        } else if ent.tilemap.is_some() {
            (Icon::Tile, "Tilemap", Color32::from_rgb(133, 175, 219))
        } else if ent.particles.is_some() {
            (
                Icon::Particles,
                "Particle emitter",
                Color32::from_rgb(209, 178, 130),
            )
        } else if ent.camera.is_some() {
            (Icon::Camera, "Camera", Color32::from_rgb(153, 185, 227))
        } else if ent.mesh.is_some() {
            (Icon::Cube, "Mesh", Color32::from_rgb(140, 198, 170))
        } else if ent.sprite.is_some() {
            (Icon::Sprite, "Sprite", Color32::from_rgb(146, 196, 183))
        } else if has_children
            || ent.tag.eq_ignore_ascii_case("group")
            || ent.tag.eq_ignore_ascii_case("folder")
        {
            (Icon::Folder, "Group", Color32::from_rgb(208, 180, 140))
        } else {
            (Icon::Entity, "Entity", MUTED)
        };
        let selected = self.is_selected(ent.id);
        let indent = (depth as f32) * 14.0;
        let collapsed = self.hierarchy_collapsed.contains(&ent.id);
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                if has_children {
                    let (arrow, label) = if collapsed {
                        (Icon::ChevronRight, "Expand children")
                    } else {
                        (Icon::ChevronDown, "Collapse children")
                    };
                    let response = ui.add_sized(
                        [18.0, 24.0],
                        egui::Button::new(arrow.tinted(MUTED)).frame_when_inactive(false),
                    );
                    if describe_icon_button(response, label, false).clicked() {
                        if collapsed {
                            self.hierarchy_collapsed.remove(&ent.id);
                        } else {
                            self.hierarchy_collapsed.insert(ent.id);
                        }
                    }
                } else {
                    ui.add_space(18.0);
                }
                let color = if ent.active {
                    color
                } else {
                    MUTED.gamma_multiply(0.72)
                };
                let text = RichText::new(&ent.name).color(if selected || ent.active {
                    TEXT
                } else {
                    MUTED
                });
                ui.add_sized(
                    [ui.available_width().max(24.0), 27.0],
                    egui::Button::selectable(
                        selected,
                        (icon.tinted(color), text, egui::Atom::grow()),
                    )
                    .truncate()
                    .sense(egui::Sense::click_and_drag()),
                )
                .on_hover_text(format!("{} · {kind} · #{}", ent.name, ent.id))
            })
            .inner;

        let hovered_row = response.hovered();
        if !playing && response.drag_started_by(egui::PointerButton::Primary) {
            self.hierarchy_drag_id = Some(ent.id);
        }

        if let Some(drag_id) = self.hierarchy_drag_id
            && drag_id != ent.id
            && !self.runtime.world.would_create_cycle(drag_id, ent.id)
        {
            let ptr = ui.input(|i| i.pointer.interact_pos());
            if ptr.is_some_and(|p| response.rect.contains(p)) {
                ui.painter().rect_stroke(
                    response.rect,
                    4.0,
                    egui::Stroke::new(1.5, ACCENT),
                    egui::StrokeKind::Inside,
                );
                if ui.input(|i| i.pointer.any_released()) {
                    drop_target = Some(Some(ent.id));
                }
            }
        }

        if response.clicked() && !playing {
            let (ctrl, shift) =
                ui.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift));
            if shift && let Some(anchor) = self.selected_id {
                range_anchor = Some(anchor);
            } else if ctrl {
                self.toggle_select(ent.id);
            } else {
                self.select_single(Some(ent.id));
            }
            self.select_viewport(ViewportTab::Scene);
        }
        if !playing {
            response.context_menu(|ui| {
                ui.label(RichText::new(format!("Entity #{}", ent.id)).color(MUTED));
                if ui.button("Add Child").clicked() {
                    self.push_undo();
                    let mut child = EntityData::new_empty(0, format!("{}_child", ent.name));
                    child.parent = Some(ent.id);
                    let cid = self.runtime.world.spawn_from_data(child);
                    self.hierarchy_collapsed.remove(&ent.id);
                    self.select_single(Some(cid));
                    ui.close();
                }
                if ent.parent.is_some() && ui.button("Unparent").clicked() {
                    self.push_undo();
                    let _ = self.runtime.world.set_parent(ent.id, None);
                    ui.close();
                }
                if ui.button("Duplicate").clicked() {
                    if !self.is_selected(ent.id) {
                        self.select_single(Some(ent.id));
                    }
                    self.duplicate_selected();
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    if self.is_selected(ent.id) && self.selected_ids.len() > 1 {
                        self.delete_selected();
                    } else {
                        self.delete_entity(ent.id);
                    }
                    ui.close();
                }
            });
        }
        (range_anchor, drop_target, hovered_row)
    }

    fn draw_add_object(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.runtime.world.playing, |ui| {
            let menu = ui
                .menu_button(Icon::Plus.atom(), |ui| {
                    ui.strong("Add Object");
                    for name in [
                        "Folder / Group",
                        "Empty",
                        "Sprite",
                        "Particles",
                        "TileMap",
                        "Camera",
                        "UI Label",
                        "UI Bar",
                        "UI Button",
                        "UI HBox",
                        "UI VBox",
                        "UI Margin",
                        "UI Scroll",
                        "UI Grid",
                        "UI Slider",
                        "UI Toggle",
                        "UI TextInput",
                        "Cube",
                        "Plane",
                    ] {
                        let button = if name == "Folder / Group" {
                            egui::Button::new((Icon::Folder.atom(), name))
                        } else {
                            egui::Button::new(name)
                        };
                        if ui.add(button).clicked() {
                            let initial_name = if name == "Folder / Group" {
                                String::from("Group")
                            } else {
                                name.replace(' ', "")
                            };
                            let mut ent = EntityData::new_empty(0, initial_name);
                            match name {
                                "Folder / Group" => {
                                    ent.tag = String::from("group");
                                }
                                "Sprite" => ent.sprite = Some(Sprite2D::default()),
                                "Particles" => ent.particles = Some(ParticleEmitter2D::default()),
                                "TileMap" => {
                                    let mut tm = TileMap2D::default();
                                    tm.tiles.insert((0, 0), 0);
                                    ent.tilemap = Some(tm);
                                }
                                "Camera" => {
                                    ent.camera = Some(Camera {
                                        active: self.runtime.world.active_camera().is_none(),
                                        ..Camera::default()
                                    });
                                }
                                "UI Label" => {
                                    ent.ui = Some(UiElement {
                                        kind: UiKind::Label {
                                            text: String::from("Label"),
                                            font_size: 16.0,
                                            color: [1.0, 1.0, 1.0, 1.0],
                                            font: None,
                                            align: UiTextAlign::Left,
                                            wrap: false,
                                            visible_chars: None,
                                            shadow_color: None,
                                            shadow_offset: [0.0, 0.0],
                                        },
                                        ..UiElement::default()
                                    });
                                }
                                "UI Bar" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 52.0],
                                        size: [180.0, 18.0],
                                        kind: UiKind::ProgressBar {
                                            value: 80.0,
                                            max: 100.0,
                                            fill_color: [0.30, 0.85, 0.45, 1.0],
                                            bg_color: [0.14, 0.16, 0.22, 0.90],
                                        },
                                        layer: 1,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Button" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::Center,
                                        offset: [0.0, 0.0],
                                        size: [160.0, 40.0],
                                        kind: UiKind::Button {
                                            text: String::from("Play"),
                                            font_size: 16.0,
                                            color: [0.28, 0.24, 0.56, 1.0],
                                            hover_color: [0.40, 0.34, 0.78, 1.0],
                                            text_color: [1.0, 1.0, 1.0, 1.0],
                                            event: String::from("ui_click"),
                                            font: None,
                                            texture: None,
                                            pixel_art: true,
                                            nine_slice: None,
                                            corner_radius: 0.0,
                                            border_color: [0.0; 4],
                                            border_width: 0.0,
                                            pressed_color: None,
                                        },
                                        layer: 1,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI HBox" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 16.0],
                                        size: [320.0, 56.0],
                                        kind: UiKind::HBox {
                                            spacing: 8.0,
                                            padding: [8.0, 8.0, 8.0, 8.0],
                                            bg_color: [0.08, 0.10, 0.16, 0.65],
                                        },
                                        layer: 0,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI VBox" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 16.0],
                                        size: [220.0, 200.0],
                                        kind: UiKind::VBox {
                                            spacing: 8.0,
                                            padding: [8.0, 8.0, 8.0, 8.0],
                                            bg_color: [0.08, 0.10, 0.16, 0.65],
                                        },
                                        layer: 0,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Margin" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::Center,
                                        offset: [0.0, 0.0],
                                        size: [260.0, 140.0],
                                        kind: UiKind::Margin {
                                            padding: [12.0, 12.0, 12.0, 12.0],
                                            bg_color: [0.08, 0.10, 0.16, 0.55],
                                        },
                                        layer: 0,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Scroll" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::Center,
                                        offset: [0.0, 0.0],
                                        size: [260.0, 180.0],
                                        kind: UiKind::ScrollContainer {
                                            scroll_y: 0.0,
                                            content_height: 360.0,
                                            spacing: 8.0,
                                            padding: [8.0; 4],
                                            bg_color: [0.08, 0.10, 0.16, 0.65],
                                        },
                                        layer: 0,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Grid" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::Center,
                                        offset: [0.0, 0.0],
                                        size: [260.0, 180.0],
                                        kind: UiKind::GridContainer {
                                            columns: 3,
                                            spacing: [8.0, 8.0],
                                            padding: [8.0; 4],
                                            bg_color: [0.08, 0.10, 0.16, 0.65],
                                        },
                                        layer: 0,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Slider" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 88.0],
                                        size: [200.0, 28.0],
                                        kind: UiKind::Slider {
                                            value: 0.5,
                                            min: 0.0,
                                            max: 1.0,
                                            track_color: [0.22, 0.25, 0.30, 0.95],
                                            fill_color: [0.35, 0.65, 0.95, 1.0],
                                            knob_color: [1.0, 1.0, 1.0, 1.0],
                                            event: String::from("slider_changed"),
                                        },
                                        layer: 1,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI Toggle" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 124.0],
                                        size: [180.0, 28.0],
                                        kind: UiKind::Toggle {
                                            checked: false,
                                            label: String::from("Option"),
                                            font_size: 16.0,
                                            box_color: [0.22, 0.25, 0.30, 0.95],
                                            check_color: [0.35, 0.85, 0.45, 1.0],
                                            text_color: [1.0, 1.0, 1.0, 1.0],
                                            event: String::from("toggle_changed"),
                                            font: None,
                                        },
                                        layer: 1,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "UI TextInput" => {
                                    ent.ui = Some(UiElement {
                                        anchor: UiAnchor::TopLeft,
                                        offset: [16.0, 160.0],
                                        size: [220.0, 34.0],
                                        kind: UiKind::TextInput {
                                            text: String::new(),
                                            placeholder: String::from("Type here..."),
                                            font_size: 16.0,
                                            bg_color: [0.14, 0.16, 0.20, 0.95],
                                            border_color: [0.35, 0.65, 0.95, 1.0],
                                            text_color: [1.0, 1.0, 1.0, 1.0],
                                            event: String::from("input_submit"),
                                            font: None,
                                            max_len: 64,
                                        },
                                        layer: 1,
                                        visible: true,
                                        ..Default::default()
                                    });
                                }
                                "Cube" => ent.mesh = Some(Mesh3D::default()),
                                "Plane" => {
                                    ent.transform.scale = [8.0, 1.0, 8.0];
                                    ent.mesh = Some(Mesh3D {
                                        kind: MeshKind::Plane,
                                        color: [0.35, 0.38, 0.44, 1.0],
                                        unlit: false,
                                    });
                                }
                                _ => {}
                            }
                            self.push_undo();
                            if ent.sprite.is_some()
                                || ent.tilemap.is_some()
                                || ent.particles.is_some()
                            {
                                self.runtime.world.view_mode = ViewMode::Mode2D;
                                if self.use_editor_camera {
                                    ent.transform.position[..2]
                                        .copy_from_slice(&self.cam_2d_center);
                                }
                            } else if ent.mesh.is_some() {
                                self.runtime.world.view_mode = ViewMode::Mode3D;
                            }
                            let spawned_id = self.runtime.world.spawn_from_data(ent);
                            self.select_single(Some(spawned_id));
                            self.select_viewport(ViewportTab::Scene);
                            self.hierarchy_filter.clear();
                            ui.close();
                        }
                    }
                })
                .response;
            describe_icon_button(menu, "Add Object or Group", false);
        });
    }
}
