use crate::locale::tr;
use crate::icon::{Icon, describe_icon_button};
use crate::{ACCENT, EditorApp, MUTED, TEXT, ViewportTab, editor_panel, heading};
use egui::{Color32, RichText};
use flopr_core::{
    Camera, EngineWorld, EntityData, EntityMeta, Mesh3D, MeshKind, ParticleEmitter2D, Sprite2D,
    TileMap2D, Transform, UiAnchor, UiElement, UiKind, UiTextAlign, ViewMode,
};
use std::collections::{HashMap, HashSet};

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

struct HierarchyRow {
    id: u64,
    parent: Option<u64>,
    name: String,
    name_key: String,
    active: bool,
    kind: HierarchyKind,
    rank: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HierarchyKind {
    Ui,
    Tilemap,
    Particles,
    Camera,
    Mesh,
    Sprite,
    Folder,
    Entity,
}

impl HierarchyKind {
    fn keyword(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Tilemap => "tilemap",
            Self::Particles => "particles",
            Self::Camera => "camera",
            Self::Mesh => "mesh",
            Self::Sprite => "sprite",
            Self::Folder => "folder",
            Self::Entity => "entity",
        }
    }
}

enum SearchTerm<'a> {
    Id(u64),
    Type(&'a str),
    Tag(&'a str),
    Active(bool),
    Name(&'a str),
}

impl<'a> SearchTerm<'a> {
    fn parse(filter: &'a str) -> Vec<Self> {
        let terms: Vec<_> = filter
            .split_whitespace()
            .map(|word| {
                if let Some(id) = word.strip_prefix('#').and_then(|v| v.parse::<u64>().ok()) {
                    return Self::Id(id);
                }
                match word.split_once(':') {
                    Some(("type", kind)) if !kind.is_empty() => Self::Type(kind),
                    Some(("tag", tag)) if !tag.is_empty() => Self::Tag(tag),
                    Some(("active", "true")) => Self::Active(true),
                    Some(("active", "false")) => Self::Active(false),
                    _ => Self::Name(word),
                }
            })
            .collect();
        if terms.len() > 1 && terms.iter().all(|term| matches!(term, Self::Name(_))) {
            return vec![Self::Name(filter)];
        }
        terms
    }

    fn matches(&self, row: &HierarchyRow, world: &EngineWorld) -> bool {
        match self {
            Self::Id(id) => row.id == *id,
            Self::Type(kind) => row.kind.keyword() == *kind,
            Self::Active(active) => row.active == *active,
            Self::Tag(tag) => world
                .id_to_entity
                .get(&row.id)
                .and_then(|entity| world.ecs.get::<&EntityMeta>(*entity).ok())
                .is_some_and(|meta| meta.tag.to_lowercase() == *tag),
            Self::Name(name) => row.name_key.contains(*name),
        }
    }
}

struct HierarchySnapshot {
    rows: HashMap<u64, HierarchyRow>,
    children: HashMap<Option<u64>, Vec<u64>>,
}

impl HierarchySnapshot {
    fn new(world: &EngineWorld) -> Self {
        let mut snapshot = Self {
            rows: HashMap::with_capacity(world.id_to_entity.len()),
            children: HashMap::new(),
        };
        for (meta, _, camera, tilemap, sprite, particles, mesh, ui) in world
            .ecs
            .query::<(
                &EntityMeta,
                &Transform,
                Option<&Camera>,
                Option<&TileMap2D>,
                Option<&Sprite2D>,
                Option<&ParticleEmitter2D>,
                Option<&Mesh3D>,
                Option<&UiElement>,
            )>()
            .iter()
        {
            let parent = meta.parent.filter(|id| world.id_to_entity.contains_key(id));
            snapshot.children.entry(parent).or_default().push(meta.id);
            let tagged_group =
                meta.tag.eq_ignore_ascii_case("group") || meta.tag.eq_ignore_ascii_case("folder");
            let kind = if ui.is_some() {
                HierarchyKind::Ui
            } else if tilemap.is_some() {
                HierarchyKind::Tilemap
            } else if particles.is_some() {
                HierarchyKind::Particles
            } else if camera.is_some() {
                HierarchyKind::Camera
            } else if mesh.is_some() {
                HierarchyKind::Mesh
            } else if sprite.is_some() {
                HierarchyKind::Sprite
            } else if tagged_group {
                HierarchyKind::Folder
            } else {
                HierarchyKind::Entity
            };
            let rank = if camera.is_some() {
                1
            } else if tilemap.is_some() {
                2
            } else if sprite.is_some() {
                3
            } else if particles.is_some() {
                4
            } else if mesh.is_some() {
                5
            } else if ui.is_some() {
                6
            } else if tagged_group {
                0
            } else {
                7
            };
            snapshot.rows.insert(
                meta.id,
                HierarchyRow {
                    id: meta.id,
                    parent: meta.parent,
                    name: meta.name.clone(),
                    name_key: String::new(),
                    active: meta.active,
                    kind,
                    rank,
                },
            );
        }
        for id in snapshot.children.keys().flatten() {
            if let Some(row) = snapshot.rows.get_mut(id)
                && row.kind == HierarchyKind::Entity
            {
                row.kind = HierarchyKind::Folder;
                row.rank = 0;
            }
        }
        snapshot
    }

    fn visible_order(
        &mut self,
        world: &EngineWorld,
        filter: &str,
        collapsed: &HashSet<u64>,
        sort: HierarchySortMode,
        folders_first: bool,
    ) -> Vec<(u64, usize)> {
        let terms = SearchTerm::parse(filter);
        if sort != HierarchySortMode::CreationOrder
            || terms.iter().any(|term| matches!(term, SearchTerm::Name(_)))
        {
            for row in self.rows.values_mut() {
                if row.name_key.is_empty() && !row.name.is_empty() {
                    row.name_key = row.name.to_lowercase();
                }
            }
        }
        let rows = &self.rows;
        let sort_ids = |ids: &mut [u64]| {
            ids.sort_unstable_by(|a, b| {
                let a = &rows[a];
                let b = &rows[b];
                let folder_order = if folders_first {
                    (b.kind == HierarchyKind::Folder).cmp(&(a.kind == HierarchyKind::Folder))
                } else {
                    std::cmp::Ordering::Equal
                };
                folder_order
                    .then_with(|| match sort {
                        HierarchySortMode::CreationOrder => std::cmp::Ordering::Equal,
                        HierarchySortMode::NameAsc => a.name_key.cmp(&b.name_key),
                        HierarchySortMode::NameDesc => b.name_key.cmp(&a.name_key),
                        HierarchySortMode::TypeGroup => a
                            .rank
                            .cmp(&b.rank)
                            .then_with(|| a.name_key.cmp(&b.name_key)),
                    })
                    .then_with(|| a.id.cmp(&b.id))
            });
        };
        if !filter.is_empty() {
            let mut ids: Vec<_> = rows
                .values()
                .filter(|row| terms.iter().all(|term| term.matches(row, world)))
                .map(|row| row.id)
                .collect();
            sort_ids(&mut ids);
            return ids.into_iter().map(|id| (id, 0)).collect();
        }

        for siblings in self.children.values_mut() {
            sort_ids(siblings);
        }
        let mut out = Vec::with_capacity(rows.len());
        let mut pending = Vec::new();
        if let Some(roots) = self.children.get(&None) {
            pending.extend(roots.iter().rev().map(|&id| (id, 0)));
        }
        while let Some((id, depth)) = pending.pop() {
            out.push((id, depth));
            if !collapsed.contains(&id)
                && let Some(children) = self.children.get(&Some(id))
            {
                pending.extend(children.iter().rev().map(|&child| (child, depth + 1)));
            }
        }
        out
    }
}

impl EditorApp {
    pub(crate) fn draw_hierarchy(&mut self, ui: &mut egui::Ui) {
        let mut hierarchy = HierarchySnapshot::new(&self.runtime.world);
        let max_width = (ui.available_width() * 0.26).max(152.0);
        let panel = egui::Panel::left("hierarchy")
            .show_separator_line(false)
            .default_size(232.0)
            .size_range(152.0..=max_width);
        crate::theme::show_dock_panel(panel, editor_panel(), ui, |ui| {
                let header_rect = ui
                    .scope(|ui| {
                        egui::Sides::new().show(
                            ui,
                            |ui| {
                                Icon::Hierarchy.show(ui, MUTED);
                                ui.label(heading(tr("Hierarchy"), 15.0));
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let parent_ids = || hierarchy.children.keys().flatten().copied();
                                    let has_groups = parent_ids().next().is_some();
                                    let all_collapsed = has_groups
                                        && parent_ids()
                                            .all(|id| self.hierarchy_collapsed.contains(&id));
                                    let (collapse_icon, collapse_tip) = if all_collapsed {
                                        (Icon::ChevronDown, "Expand all groups")
                                    } else {
                                        (Icon::ChevronRight, "Collapse all groups")
                                    };
                                    let collapse_btn = ui.add_enabled(
                                        has_groups,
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
                                                .extend(parent_ids());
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
                let mut submit_search = false;
                ui.horizontal(|ui| {
                    Icon::Search.show(ui, MUTED);
                    let can_focus = !self.runtime.world.playing
                        && self.viewport_tab != ViewportTab::Script
                        && !self.has_modal_open()
                        && !ui.ctx().text_edit_focused();
                    let focus = can_focus
                        && ui.input_mut(|input| {
                            input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
                        });
                    let has_query = !self.hierarchy_filter.is_empty();
                    let width = (ui.available_width() - if has_query { 36.0 } else { 0.0 }).max(24.0);
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.hierarchy_filter)
                            .id(egui::Id::unique("flopr_entity_search"))
                            .hint_text(tr("Filter entities…"))
                            .desired_width(width),
                    ).on_hover_text(tr("Ctrl+F to search, Enter to select the first result, Esc to clear.\nCombine #42, tag:player, active:false, type:camera.\nTypes: camera, mesh, sprite, folder, ui, tilemap, particles, entity."));
                    if focus {
                        response.request_focus();
                    }
                    submit_search = response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if (response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)))
                        || (has_query
                            && crate::icon::icon_button(ui, Icon::Close, "Clear search", true, false)
                                .clicked())
                    {
                        self.hierarchy_filter.clear();
                    }
                });
                ui.add_space(3.0);

                let filter = self.hierarchy_filter.trim().to_lowercase();
                let playing = self.runtime.world.playing;
                let visible_order = hierarchy.visible_order(
                    &self.runtime.world,
                    &filter,
                    &self.hierarchy_collapsed,
                    self.hierarchy_sort,
                    self.hierarchy_folders_first,
                );
                if !filter.is_empty() {
                    ui.weak(format!("{} / {}", visible_order.len(), hierarchy.rows.len()));
                    if submit_search && !playing && let Some(&(id, _)) = visible_order.first() {
                        self.select_single(Some(id));
                        self.select_viewport(ViewportTab::Scene);
                    }
                }
                let scroll_resp = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if visible_order.is_empty() {
                            ui.weak(if filter.is_empty() {
                                tr("No entities")
                            } else {
                                tr("No matching entities")
                            });
                        } else {
                            let mut range_select: Option<(u64, u64)> = None;
                            let mut row_hit_hovered = false;
                            for &(id, depth) in &visible_order {
                                if self.runtime.world.id_to_entity.contains_key(&id)
                                    && let Some(ent) = hierarchy.rows.get(&id)
                                {
                                    let (anchor, row_drop, hovered_row) = self.draw_hierarchy_row(
                                        ui,
                                        ent,
                                        filter.is_empty() && hierarchy.children.contains_key(&Some(id)),
                                        depth,
                                        playing,
                                    );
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
                                } else {
                                    self.select_single(Some(target));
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
                        && let Some(ent) = hierarchy.rows.get(&drag_id)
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

    fn draw_hierarchy_row(
        &mut self,
        ui: &mut egui::Ui,
        ent: &HierarchyRow,
        has_children: bool,
        depth: usize,
        playing: bool,
    ) -> (Option<u64>, Option<Option<u64>>, bool) {
        let mut range_anchor = None;
        let mut drop_target: Option<Option<u64>> = None;
        let (icon, kind, color) = match ent.kind {
            HierarchyKind::Ui => (Icon::Screen, "UI element", Color32::from_rgb(191, 171, 232)),
            HierarchyKind::Tilemap => (Icon::Tile, "Tilemap", Color32::from_rgb(133, 175, 219)),
            HierarchyKind::Particles => (
                Icon::Particles,
                "Particle emitter",
                Color32::from_rgb(209, 178, 130),
            ),
            HierarchyKind::Camera => (Icon::Camera, "Camera", Color32::from_rgb(153, 185, 227)),
            HierarchyKind::Mesh => (Icon::Cube, "Mesh", Color32::from_rgb(140, 198, 170)),
            HierarchyKind::Sprite => (Icon::Sprite, "Sprite", Color32::from_rgb(146, 196, 183)),
            HierarchyKind::Folder => (Icon::Folder, "Group", Color32::from_rgb(208, 180, 140)),
            HierarchyKind::Entity => (Icon::Entity, "Entity", MUTED),
        };
        let selected = self.is_selected(ent.id);
        let indent = (depth as f32 * 14.0).min((ui.available_width() - 112.0).max(0.0));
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
            && ui.input(|i| i.pointer.interact_pos())
                .is_some_and(|p| response.rect.contains(p))
            && !self.runtime.world.would_create_cycle(drag_id, ent.id)
        {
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
                if ui.button(tr("Add Child")).clicked() {
                    self.push_undo();
                    let mut child = EntityData::new_empty(0, format!("{}_child", ent.name));
                    child.parent = Some(ent.id);
                    let cid = self.runtime.world.spawn_from_data(child);
                    self.hierarchy_collapsed.remove(&ent.id);
                    self.select_single(Some(cid));
                    ui.close();
                }
                if ent.parent.is_some() && ui.button(tr("Unparent")).clicked() {
                    self.push_undo();
                    let _ = self.runtime.world.set_parent(ent.id, None);
                    ui.close();
                }
                if ui.button(tr("Duplicate")).clicked() {
                    if !self.is_selected(ent.id) {
                        self.select_single(Some(ent.id));
                    }
                    self.duplicate_selected();
                    ui.close();
                }
                if ui.button(tr("Delete")).clicked() {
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
        let enabled = !self.runtime.world.playing;
        let resp = crate::icon::icon_button(
            ui,
            Icon::Plus,
            "Add Object or Group (Shift+A)",
            enabled,
            self.add_object.open,
        );
        if resp.clicked() && enabled {
            if self.add_object.open {
                self.add_object.close();
            } else {
                let anchor = resp.rect.left_bottom() + egui::vec2(0.0, 6.0);
                self.add_object.open_at(Some(anchor));
            }
        }
    }

    pub(crate) fn spawn_preset_by_name(&mut self, name: &str) {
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
                        outline_color: None,
                        outline_width: 0.0,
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
                        trail_value: None,
                        trail_color: [1.0, 0.90, 0.35, 0.85],
                        segments: 0,
                        slant_deg: 0.0,
                    },
                    layer: 1,
                    visible: true,
                    ..Default::default()
                });
            }
            "UI Keycap" => {
                ent.ui = Some(UiElement {
                    anchor: UiAnchor::BottomCenter,
                    offset: [0.0, -24.0],
                    size: [44.0, 40.0],
                    kind: UiKind::Keycap {
                        key: String::from("E"),
                        label: Some(String::from("Interact")),
                        bg_color: [0.14, 0.16, 0.22, 0.92],
                        border_color: [0.55, 0.62, 0.78, 0.95],
                        text_color: [1.0, 1.0, 1.0, 1.0],
                        font_size: 16.0,
                    },
                    layer: 2,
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
                        align: flopr_core::UiAlign::Start,
                        justify: flopr_core::UiAlign::Start,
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
                        align: flopr_core::UiAlign::Start,
                        justify: flopr_core::UiAlign::Start,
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
                    ..Default::default()
                });
            }
            other => {
                if let Some(piece_id) = other.strip_prefix("Kit: ")
                    && let Some(meta) = flopr_mesh::env_kit::find_env_kit_spec(piece_id)
                {
                    if let Some(root) = &self.runtime.world.project_root {
                        let abs = root.join(meta.default_asset_rel);
                        if !abs.is_file()
                            && let Ok((bytes, _)) = flopr_mesh::env_kit::build_env_kit_glb(meta.id)
                        {
                            if let Some(parent) = abs.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let _ = std::fs::write(&abs, bytes);
                        }
                    }
                    ent.name = meta.id.to_string();
                    ent.mesh = Some(Mesh3D {
                        kind: MeshKind::Asset,
                        asset_path: Some(meta.default_asset_rel.to_string()),
                        ..Default::default()
                    });
                } else if let Some(p3d) = crate::editor3d::templates3d::build_3d_entity_preset(other) {
                    ent = p3d;
                }
            }
        }
        self.push_undo();
        if ent.sprite.is_some()
            || ent.tilemap.is_some()
            || ent.particles.is_some()
        {
            self.runtime.world.view_mode = ViewMode::Mode2D;
            if self.use_editor_camera {
                ent.transform.position[..2].copy_from_slice(&self.cam_2d_center);
            }
        } else if ent.mesh.is_some() || ent.light3d.is_some() {
            self.runtime.world.view_mode = ViewMode::Mode3D;
        }
        let spawned_id = self.runtime.world.spawn_from_data(ent);
        self.select_single(Some(spawned_id));
        self.select_viewport(ViewportTab::Scene);
        self.hierarchy_filter.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchy_snapshot_preserves_tree_order_and_filtering() {
        let mut world = EngineWorld::new();
        world.spawn_from_data(EntityData::new_empty(10, "alpha"));
        world.spawn_from_data(EntityData::new_empty(20, "ALPHA"));
        world.spawn_from_data(EntityData::new_empty(30, "z group"));
        let mut child = EntityData::new_empty(40, "Alpha child");
        child.parent = Some(30);
        world.spawn_from_data(child);
        let mut orphan = EntityData::new_empty(50, "orphan");
        orphan.parent = Some(100);
        world.spawn_from_data(orphan);

        let mut hierarchy = HierarchySnapshot::new(&world);
        let mut collapsed = HashSet::new();
        assert_eq!(
            hierarchy.visible_order(&world, "", &collapsed, HierarchySortMode::CreationOrder, true),
            vec![(30, 0), (40, 1), (10, 0), (20, 0), (50, 0)]
        );
        collapsed.insert(30);
        assert_eq!(
            hierarchy.visible_order(&world, "", &collapsed, HierarchySortMode::NameDesc, false),
            vec![(30, 0), (50, 0), (10, 0), (20, 0)]
        );
        assert_eq!(
            hierarchy.visible_order(&world, "alpha", &collapsed, HierarchySortMode::NameAsc, true),
            vec![(10, 0), (20, 0), (40, 0)]
        );
    }

    #[test]
    fn search_combines_kind_tag_state_and_id_without_affecting_plain_names() {
        let mut world = EngineWorld::new();
        let mut item = EntityData::new_empty(12, "Lamp Front");
        item.tag = "Свет".to_owned();
        item.active = false;
        item.sprite = Some(Sprite2D::default());
        world.spawn_from_data(item);
        world.spawn_from_data(EntityData::new_empty(13, "Lamp Rear Front"));
        let mut hierarchy = HierarchySnapshot::new(&world);
        let mut search = |filter: &str| {
            hierarchy.visible_order(
                &world,
                filter,
                &HashSet::new(),
                HierarchySortMode::CreationOrder,
                false,
            )
        };
        assert_eq!(search("lamp front"), vec![(12, 0)]);
        assert_eq!(search("tag:свет type:sprite active:false lamp"), vec![(12, 0)]);
        assert_eq!(search("#13"), vec![(13, 0)]);
        assert_eq!(search("active:true lamp"), vec![(13, 0)]);
        assert!(search("type:camera lamp").is_empty());
        assert!(search("#1").is_empty());
    }

    #[test]
    fn nested_hierarchy_keeps_rows_beyond_sixteen_levels() {
        let mut world = EngineWorld::new();
        for id in 1..=28 {
            let mut item = EntityData::new_empty(id, "Node");
            item.parent = (id > 1).then_some(id - 1);
            world.spawn_from_data(item);
        }
        let mut hierarchy = HierarchySnapshot::new(&world);
        let order = |collapsed: &HashSet<u64>, hierarchy: &mut HierarchySnapshot| {
            hierarchy.visible_order(&world, "", collapsed, HierarchySortMode::CreationOrder, true)
        };
        let all = order(&HashSet::new(), &mut hierarchy);
        assert_eq!(all.last(), Some(&(28, 27)));
        assert_eq!(order(&HashSet::from([19]), &mut hierarchy).len(), 19);
    }

    #[test]
    fn hierarchy_type_sort_keeps_icon_priority_separate_from_sort_priority() {
        let mut world = EngineWorld::new();
        let mut mesh = EntityData::new_empty(10, "alpha");
        mesh.mesh = Some(Mesh3D::default());
        world.spawn_from_data(mesh);
        let mut camera_with_ui = EntityData::new_empty(20, "camera with overlay");
        camera_with_ui.camera = Some(Camera::default());
        camera_with_ui.ui = Some(UiElement::default());
        world.spawn_from_data(camera_with_ui);
        let mut folder = EntityData::new_empty(30, "empty folder");
        folder.tag = "FOLDER".to_owned();
        world.spawn_from_data(folder);

        let mut hierarchy = HierarchySnapshot::new(&world);
        assert!(hierarchy.rows[&20].kind == HierarchyKind::Ui);
        assert_eq!(
            hierarchy.visible_order(&world, "", &HashSet::new(), HierarchySortMode::TypeGroup, false),
            vec![(30, 0), (20, 0), (10, 0)]
        );
    }
}
