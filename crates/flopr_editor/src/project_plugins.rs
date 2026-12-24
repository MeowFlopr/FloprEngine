use crate::{EditorApp, ViewportTab, locale::tr, undo::UndoHistory};
use flopr_core::{
    EngineWorld, LogLevel, ViewMode,
    plugins::{PluginInfo, PluginRegistry, discover_plugins, set_plugin_enabled},
};
use std::path::{Path, PathBuf};

pub(crate) struct PluginBrowser {
    root: PathBuf,
    registry: PluginRegistry,
    search: String,
    error: Option<String>,
}

enum Action {
    Close,
    Refresh,
    Toggle(String, bool),
    Spawn(String, String),
}

impl PluginBrowser {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            registry: discover_plugins(root),
            search: String::new(),
            error: None,
        }
    }

    fn refresh(&mut self) {
        self.registry = discover_plugins(&self.root);
        self.error = None;
    }

    fn toggle(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        self.registry = set_plugin_enabled(&self.root, id, enabled)?;
        self.error = None;
        Ok(())
    }

    fn resolve_prefab(&mut self, id: &str, key: &str) -> Result<&str, String> {
        self.refresh();
        self.registry.prefab_path(id, key)
    }

    fn show(&mut self, ctx: &egui::Context, editable: bool) -> Option<Action> {
        let mut open = true;
        let mut action = None;
        egui::Window::new(tr("Project Plugins"))
            .id(egui::Id::unique("flopr_project_plugins"))
            .open(&mut open)
            .default_width(510.0)
            .default_height(440.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(tr("Refresh")).clicked() {
                        action = Some(Action::Refresh);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text(tr("Filter plugins or exports..."))
                            .desired_width(ui.available_width()),
                    );
                });
                if !editable {
                    ui.weak(tr("Stop playback and timeline preview to edit plugins."));
                }
                if let Some(err) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                }
                if !self.registry.load_order.is_empty() {
                    ui.label(format!(
                        "{}: {}",
                        tr("Load order"),
                        self.registry.load_order.join(" > ")
                    ));
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for warning in &self.registry.diagnostics {
                            ui.colored_label(ui.visuals().warn_fg_color, warning);
                        }
                        if self.registry.plugins.is_empty() {
                            ui.label(tr("Place a manifest in your project to add a plugin:"));
                            ui.monospace("plugins/<id>/plugin.ron");
                            ui.weak(tr("New plugins are disabled by default."));
                            return;
                        }
                        let needle = self.search.trim().to_lowercase();
                        let mut matched = false;
                        for plugin in &self.registry.plugins {
                            if !matches_plugin(plugin, &needle) {
                                continue;
                            }
                            matched = true;
                            ui.push_id(&plugin.id, |ui| {
                                ui.group(|ui| {
                                    ui.set_min_width(ui.available_width());
                                    draw_plugin(ui, plugin, editable, &mut action);
                                });
                            });
                        }
                        if !matched {
                            ui.weak(tr("No matching plugins"));
                        }
                    });
            });
        if !open {
            return Some(Action::Close);
        }
        action
    }
}

fn matches_plugin(plugin: &PluginInfo, needle: &str) -> bool {
    needle.is_empty()
        || [&plugin.id, &plugin.name, &plugin.description]
            .into_iter()
            .chain(plugin.prefabs.keys())
            .chain(plugin.modules.keys())
            .any(|field| field.to_lowercase().contains(needle))
}

fn draw_plugin(
    ui: &mut egui::Ui,
    plugin: &PluginInfo,
    editable: bool,
    action: &mut Option<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        let mut enabled = plugin.enabled;
        if ui
            .add_enabled(editable, egui::Checkbox::new(&mut enabled, tr("Enabled")))
            .changed()
        {
            *action = Some(Action::Toggle(plugin.id.clone(), enabled));
        }
        ui.strong(&plugin.name);
        ui.weak(format!("{}  {}", plugin.id, plugin.version));
        if plugin.active {
            ui.colored_label(crate::theme::palette().accent, tr("Active"));
        } else if plugin.enabled {
            ui.colored_label(ui.visuals().warn_fg_color, tr("Blocked"));
        } else {
            ui.weak(tr("Disabled"));
        }
    });
    if !plugin.description.is_empty() {
        ui.label(&plugin.description);
    }
    if !plugin.dependencies.is_empty() {
        ui.label(format!(
            "{}: {}",
            tr("Dependencies"),
            plugin.dependencies.join(", ")
        ));
    }
    if !plugin.prefabs.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Add to scene"));
            for (key, path) in &plugin.prefabs {
                if ui
                    .add_enabled(editable && plugin.active, egui::Button::new(key))
                    .on_hover_text(path)
                    .clicked()
                {
                    *action = Some(Action::Spawn(plugin.id.clone(), key.clone()));
                }
            }
        });
    }
    for (key, path) in &plugin.modules {
        ui.horizontal_wrapped(|ui| {
            let address = format!("plugin:{}/{key}", plugin.id);
            let import = import_line(&address);
            ui.monospace(address).on_hover_text(path);
            if ui
                .add_enabled(plugin.active, egui::Button::new(tr("Copy import")))
                .on_hover_text(&import)
                .clicked()
            {
                ui.ctx().copy_text(import);
            }
        });
    }
}

fn import_line(address: &str) -> String {
    format!("import {address:?} as plugin_module;")
}

fn spawn_prefab_edit(
    world: &mut EngineWorld,
    history: &mut UndoHistory,
    path: &str,
    center_2d: [f32; 2],
    target_3d: [f32; 3],
) -> Result<u64, String> {
    if world.playing {
        return Err(tr("Stop playback and timeline preview to insert a prefab.").to_owned());
    }
    let position = match world.view_mode {
        ViewMode::Mode2D => [center_2d[0], center_2d[1], 0.0],
        ViewMode::Mode3D => target_3d,
    };
    let before = world.to_scene_data();
    let id = world
        .spawn_prefab(path, Some(position), None)
        .map_err(|error| format!("{path}: {error}"))?;
    history.commit_before_edit(before);
    Ok(id)
}

impl EditorApp {
    pub(crate) fn insert_editor_prefab(&mut self, path: &str) -> Result<(), String> {
        if self.timeline.preview_active {
            return Err(tr("Stop playback and timeline preview to insert a prefab.").to_owned());
        }
        let id = spawn_prefab_edit(
            &mut self.runtime.world,
            &mut self.undo_history,
            path,
            self.cam_2d_center,
            self.cam_3d_target,
        )?;
        self.scene_dirty = true;
        self.select_single(Some(id));
        self.select_viewport(ViewportTab::Scene);
        self.hierarchy_filter.clear();
        Ok(())
    }

    pub(crate) fn draw_project_plugins(&mut self, ctx: &egui::Context) {
        let Some(mut browser) = self.plugin_browser.take() else {
            return;
        };
        if self.runtime.world.project_root.as_ref() != Some(&browser.root) {
            return;
        }
        let editable = !self.runtime.world.playing && !self.timeline.preview_active;
        match browser.show(ctx, editable) {
            Some(Action::Close) => return,
            Some(Action::Refresh) => browser.refresh(),
            Some(Action::Toggle(id, enabled)) if editable => match browser.toggle(&id, enabled) {
                Ok(()) => {
                    self.runtime.scripts.invalidate_all();
                    self.runtime
                        .scripts
                        .reload_if_changed(&mut self.runtime.world);
                }
                Err(error) => browser.error = Some(error),
            },
            Some(Action::Spawn(id, key)) if editable => {
                match browser
                    .resolve_prefab(&id, &key)
                    .and_then(|path| self.insert_editor_prefab(path))
                {
                    Ok(()) => return,
                    Err(error) => {
                        self.runtime.world.log(LogLevel::Error, "plugins", &error);
                        browser.error = Some(error);
                    }
                }
            }
            _ => {}
        }
        self.plugin_browser = Some(browser);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::{EntityData, PrefabData};
    use std::fs;

    #[test]
    fn copied_import_escapes_module_names() {
        assert_eq!(
            import_line(r#"plugin:demo/math"tools\sum"#),
            r#"import "plugin:demo/math\"tools\\sum" as plugin_module;"#
        );
    }

    #[test]
    fn plugin_panel_discovers_toggles_and_inserts_only_live_exports() {
        let project = tempfile::tempdir().unwrap();
        let package = project.path().join("plugins/buildings");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("plugin.ron"),
            r#"(api_version:1,id:"buildings",name:"Buildings",version:"1.0.0",prefabs:{"shed":"shed.ron"},modules:{"math":"math.rhai"})"#,
        )
        .unwrap();
        fs::write(package.join("math.rhai"), "fn twice(n) { n * 2 }").unwrap();
        let mut door = EntityData::new_empty(2, "Door");
        door.parent = Some(1);
        let prefab = PrefabData {
            root: EntityData::new_empty(1, "Shed"),
            children: vec![door],
        };
        fs::write(package.join("shed.ron"), ron::to_string(&prefab).unwrap()).unwrap();
        let mut panel = PluginBrowser::new(project.path());
        assert_eq!(
            panel.registry.plugins.len(),
            1,
            "{:?}",
            panel.registry.diagnostics
        );
        assert!(panel.resolve_prefab("buildings", "shed").is_err());
        panel.toggle("buildings", true).unwrap();
        assert!(matches_plugin(&panel.registry.plugins[0], "shed"));
        assert!(matches_plugin(&panel.registry.plugins[0], "math"));
        assert!(!matches_plugin(&panel.registry.plugins[0], "not_exported"));
        let ctx = egui::Context::default();
        for editable in [false, true] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(panel.show(ui.ctx(), editable).is_none());
            });
            assert!(!output.shapes.is_empty());
            output.textures_delta.clear();
        }
        let mut world = EngineWorld::new();
        world.project_root = Some(project.path().to_owned());
        world.view_mode = ViewMode::Mode3D;
        let mut history = UndoHistory::new();
        let path = panel.resolve_prefab("buildings", "shed").unwrap();
        let id = spawn_prefab_edit(&mut world, &mut history, path, [3., 4.], [1., 2., 3.]).unwrap();
        assert_eq!(
            world.get_entity_data(id).unwrap().transform.position,
            [1., 2., 3.]
        );
        assert_eq!(world.children_of(Some(id)).len(), 1);
        assert!(history.undo(&mut world));
        assert!(world.id_to_entity.is_empty());
        assert!(history.redo(&mut world));
        assert_eq!(world.children_of(Some(id)).len(), 1);
        set_plugin_enabled(project.path(), "buildings", false).unwrap();
        assert!(panel.resolve_prefab("buildings", "shed").is_err());
    }

    #[test]
    fn failed_prefab_edit_keeps_redo_and_2d_placement() {
        let project = tempfile::tempdir().unwrap();
        fs::write(
            project.path().join("box.ron"),
            ron::to_string(&EntityData::new_empty(1, "Box")).unwrap(),
        )
        .unwrap();
        let mut world = EngineWorld::new();
        world.project_root = Some(project.path().to_owned());
        world.view_mode = ViewMode::Mode2D;
        let mut history = UndoHistory::new();
        let id = spawn_prefab_edit(&mut world, &mut history, "box.ron", [5., 8.], [1.; 3]).unwrap();
        assert!(history.undo(&mut world));
        assert!(
            spawn_prefab_edit(&mut world, &mut history, "missing.ron", [0.; 2], [0.; 3]).is_err()
        );
        world.playing = true;
        assert!(spawn_prefab_edit(&mut world, &mut history, "box.ron", [0.; 2], [0.; 3]).is_err());
        world.playing = false;
        assert!(world.id_to_entity.is_empty());
        assert!(!history.can_undo());
        assert!(history.redo(&mut world));
        assert_eq!(
            world.get_entity_data(id).unwrap().transform.position,
            [5., 8., 0.]
        );
    }
}
