use crate::locale::tr;
use crate::{BORDER, EditorApp, MUTED, config::pick_files_dialog};
use egui::{Color32, RichText, TextureId, Vec2};
use flopr_core::{AudioCommand, EntityData, LogLevel, SceneData, Sprite2D};
use std::fs;
use std::path::{Path, PathBuf};

struct DirTreeNode {
    name: String,
    rel_path: String,
    children: Vec<DirTreeNode>,
}

impl EditorApp {
    pub(crate) fn collect_project_assets(
        &mut self,
    ) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let resp = self
            .runtime
            .execute_tool("list_assets", &serde_json::json!({}), None);
        let extract = |key: &str| -> Vec<String> {
            resp.result[key]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        (
            extract("scenes"),
            extract("scripts"),
            extract("prefabs"),
            extract("textures"),
            extract("audio"),
        )
    }

    pub(crate) fn collect_project_fonts(&mut self) -> Vec<String> {
        let resp = self
            .runtime
            .execute_tool("list_assets", &serde_json::json!({}), None);
        resp.result["fonts"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn import_asset_files(&mut self, paths: &[PathBuf]) {
        let Some(root) = self.runtime.world.project_root.clone() else {
            return;
        };
        let mut imported = 0usize;
        let mut skipped = 0usize;
        for src in paths {
            if !src.is_file() {
                skipped += 1;
                continue;
            }
            let ext = src
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let subdir = match ext.as_str() {
                "png" => "assets/textures",
                "wav" | "ogg" => "assets/audio",
                "ttf" | "otf" => "assets/fonts",
                _ => {
                    skipped += 1;
                    continue;
                }
            };
            let Some(file_name) = src.file_name() else {
                skipped += 1;
                continue;
            };
            let dst_dir = root.join(subdir);
            if let Err(err) = fs::create_dir_all(&dst_dir) {
                self.runtime.world.log(
                    LogLevel::Error,
                    "assets",
                    format!("Failed to create {}: {err}", dst_dir.display()),
                );
                continue;
            }
            let dst = dst_dir.join(file_name);
            match fs::copy(src, &dst) {
                Ok(_) => {
                    self.egui_textures.remove(&dst);
                    imported += 1;
                    self.runtime.world.log(
                        LogLevel::Info,
                        "assets",
                        format!("Imported {}/{}", subdir, file_name.to_string_lossy()),
                    );
                }
                Err(err) => {
                    self.runtime.world.log(
                        LogLevel::Error,
                        "assets",
                        format!("Failed to import {}: {err}", src.display()),
                    );
                }
            }
        }
        self.asset_import_status = if imported > 0 {
            format!("[OK] Imported {imported} asset(s)")
        } else if skipped > 0 {
            String::from("[WARN] Supported formats: PNG, WAV, OGG, TTF, OTF")
        } else {
            String::new()
        };
    }

    pub(crate) fn draw_assets_panel(&mut self, ui: &mut egui::Ui) {
        if self.runtime.world.playing {
            ui.disable();
        }
        let Some(root) = self.runtime.world.project_root.clone() else {
            ui.weak(tr("No project loaded."));
            return;
        };

        ui.horizontal(|ui| {
            ui.label(tr("Name:"));
            ui.add(egui::TextEdit::singleline(&mut self.new_asset_name).desired_width(115.0));
            if ui.button(tr("+ Script")).clicked() {
                let clean = sanitize_asset_stem(&self.new_asset_name);
                let target_dir = if self.assets_selected_dir.starts_with("scripts") {
                    self.assets_selected_dir.clone()
                } else {
                    String::from("scripts")
                };
                let rel = format!("{target_dir}/{clean}.rhai");
                let template = "fn on_start() {\n}\n\nfn on_update(dt) {\n}\n";
                let res = self.runtime.execute_tool(
                    "write_script",
                    &serde_json::json!({ "path": rel, "source": template }),
                    None,
                );
                if res.ok {
                    self.open_script_in_editor(&rel);
                }
            }
            if ui.button(tr("+ Scene")).clicked() {
                let clean = sanitize_asset_stem(&self.new_asset_name);
                let target_dir = if self.assets_selected_dir.starts_with("scenes") {
                    self.assets_selected_dir.clone()
                } else {
                    String::from("scenes")
                };
                let rel = format!("{target_dir}/{clean}.ron");
                let full = root.join(&rel);
                if !full.exists() {
                    if let Some(parent) = full.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let scene = SceneData {
                        name: clean,
                        ..Default::default()
                    };
                    if let Ok(encoded) = ron::ser::to_string_pretty(&scene, Default::default()) {
                        let _ = fs::write(&full, encoded);
                    }
                }
                let _ = self.runtime.execute_tool(
                    "load_scene",
                    &serde_json::json!({ "path": rel }),
                    None,
                );
                self.undo_history.clear();
            }
            if ui.button(tr("+ Sprite")).clicked() {
                let clean = sanitize_asset_stem(&self.new_asset_name);
                let target_dir = if self.assets_selected_dir.starts_with("assets/textures") {
                    self.assets_selected_dir.clone()
                } else {
                    String::from("assets/textures")
                };
                let rel = format!("{target_dir}/{clean}.png");
                self.open_sprite_in_editor(Some(&rel));
            }
            if ui
                .button("Import...")
                .on_hover_text(tr("Import PNG, WAV, OGG, TTF, OTF files (or drag-and-drop onto window)"))
                .clicked()
            {
                let picked = pick_files_dialog(
                    "Import Assets",
                    "Game Assets (*.png;*.wav;*.ogg;*.ttf;*.otf)|*.png;*.wav;*.ogg;*.ttf;*.otf|All Files (*.*)|*.*",
                    None,
                );
                if !picked.is_empty() {
                    self.import_asset_files(&picked);
                }
            }
            ui.separator();
            ui.add(
                egui::TextEdit::singleline(&mut self.new_folder_name)
                    .desired_width(95.0)
                    .hint_text("folder"),
            );
            if ui.button(tr("+ Folder")).clicked() {
                let clean = sanitize_asset_stem(&self.new_folder_name);
                let rel = if self.assets_selected_dir.is_empty() {
                    clean
                } else {
                    format!("{}/{}", self.assets_selected_dir, clean)
                };
                let target = root.join(&rel);
                match fs::create_dir_all(&target) {
                    Ok(()) => {
                        if !self.assets_selected_dir.is_empty() {
                            self.assets_collapsed_dirs.remove(&self.assets_selected_dir);
                        }
                        self.assets_selected_dir = rel.clone();
                        self.asset_import_status = format!("[OK] Created {rel}");
                    }
                    Err(err) => {
                        self.asset_import_status = format!("[ERROR] {err}");
                    }
                }
            }
            if !self.asset_import_status.is_empty() {
                ui.label(RichText::new(&self.asset_import_status).small().color(MUTED));
            }
        });
        ui.separator();

        if !self.assets_selected_dir.is_empty() && !root.join(&self.assets_selected_dir).is_dir() {
            self.assets_selected_dir.clear();
        }

        let tree = build_dir_tree(&root, &root);
        let avail_h = ui.available_height().max(70.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(210.0, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("assets_dir_tree")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.draw_dir_tree_node(ui, &tree, 0);
                        });
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                let current_label = if self.assets_selected_dir.is_empty() {
                    String::from("Project /")
                } else {
                    format!("Project / {}", self.assets_selected_dir)
                };
                ui.horizontal(|ui| {
                    if !self.assets_selected_dir.is_empty() && ui.small_button("Up").clicked() {
                        if let Some((parent, _)) = self.assets_selected_dir.rsplit_once('/') {
                            self.assets_selected_dir = parent.to_string();
                        } else {
                            self.assets_selected_dir.clear();
                        }
                    }
                    ui.strong(current_label);
                });
                ui.add_space(3.0);

                egui::ScrollArea::vertical()
                    .id_salt("assets_dir_contents")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.draw_selected_dir_contents(ui, &root);
                    });
            });
        });
    }

    fn draw_dir_tree_node(&mut self, ui: &mut egui::Ui, node: &DirTreeNode, depth: usize) {
        let has_children = !node.children.is_empty();
        let collapsed = self.assets_collapsed_dirs.contains(&node.rel_path);
        let selected = self.assets_selected_dir == node.rel_path;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if depth > 0 {
                ui.add_space((depth as f32) * 12.0);
            }
            if has_children {
                let arrow = if collapsed { ">" } else { "v" };
                if ui
                    .add_sized(
                        [16.0, 22.0],
                        egui::Button::new(RichText::new(arrow).small().color(MUTED))
                            .frame_when_inactive(false),
                    )
                    .clicked()
                {
                    if collapsed {
                        self.assets_collapsed_dirs.remove(&node.rel_path);
                    } else {
                        self.assets_collapsed_dirs.insert(node.rel_path.clone());
                    }
                }
            } else {
                ui.add_space(16.0);
            }
            if ui
                .add_sized(
                    [ui.available_width().max(40.0), 22.0],
                    egui::Button::selectable(selected, &node.name).truncate(),
                )
                .clicked()
            {
                self.assets_selected_dir = node.rel_path.clone();
            }
        });
        if !collapsed {
            for child in &node.children {
                self.draw_dir_tree_node(ui, child, depth + 1);
            }
        }
    }

    fn draw_selected_dir_contents(&mut self, ui: &mut egui::Ui, root: &Path) {
        let dir = if self.assets_selected_dir.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&self.assets_selected_dir)
        };
        let mut subdirs: Vec<(String, String)> = Vec::new();
        let mut files: Vec<(String, String)> = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let rel = p
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| name.clone());
                if p.is_dir() {
                    if self.assets_selected_dir.is_empty()
                        && matches!(name.as_str(), "export" | "saves" | "target")
                    {
                        continue;
                    }
                    subdirs.push((name, rel));
                } else if p.is_file() {
                    files.push((name, rel));
                }
            }
        }
        subdirs.sort_by(|a, b| a.0.cmp(&b.0));
        files.sort_by(|a, b| a.0.cmp(&b.0));

        if subdirs.is_empty() && files.is_empty() {
            ui.weak(tr("(Empty folder)"));
            return;
        }

        let mut clicked_tex: Option<String> = None;
        let mut edit_tex: Option<String> = None;
        let ctx = ui.ctx().clone();

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (name, rel) in subdirs {
                if ui.button(format!("[DIR] {name}")).clicked() {
                    if !self.assets_selected_dir.is_empty() {
                        self.assets_collapsed_dirs.remove(&self.assets_selected_dir);
                    }
                    self.assets_selected_dir = rel;
                }
            }
        });

        let mut image_files = Vec::new();
        let mut other_files = Vec::new();
        for (name, rel) in files {
            let ext = Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "png" {
                image_files.push((name, rel));
            } else {
                other_files.push((name, rel, ext));
            }
        }

        if !image_files.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for (name, rel) in image_files {
                    let tex_id = self.get_or_load_egui_texture(&ctx, &rel);
                    let resp = ui
                        .vertical(|ui| {
                            let (rect, r) =
                                ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::click());
                            ui.painter().rect_filled(
                                rect,
                                4.0,
                                Color32::from_rgb(16, 20, 28),
                            );
                            if let Some(tid) = tex_id {
                                ui.painter().image(
                                    tid,
                                    rect.shrink(3.0),
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            }
                            ui.painter().rect_stroke(
                                rect,
                                4.0,
                                egui::Stroke::new(1.0, BORDER),
                                egui::StrokeKind::Inside,
                            );
                            ui.add_sized(
                                [54.0, 14.0],
                                egui::Label::new(RichText::new(&name).small()).truncate(),
                            );
                            r
                        })
                        .inner;
                    let tip =
                        format!("{rel}\nClick: assign | Right-click: edit in Sprite Editor");
                    let resp = resp.on_hover_text(tip);
                    if resp.secondary_clicked() || resp.double_clicked() {
                        edit_tex = Some(rel);
                    } else if resp.clicked() {
                        clicked_tex = Some(rel);
                    }
                }
            });
        }

        if let Some(path) = edit_tex {
            self.open_sprite_in_editor(Some(&path));
        }
        if let Some(path) = clicked_tex {
            if let Some(sel_id) = self.selected_id
                && let Some(mut ent) = self.runtime.world.get_entity_data(sel_id)
            {
                self.push_undo();
                let mut sp = ent.sprite.unwrap_or_default();
                sp.texture = Some(path);
                ent.sprite = Some(sp);
                let _ = self.runtime.world.update_entity_data(ent);
            } else {
                self.push_undo();
                let stem = Path::new(&path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| String::from("Sprite"));
                let mut ent = EntityData::new_empty(0, stem);
                ent.transform.position = [self.cam_2d_center[0], self.cam_2d_center[1], 0.0];
                ent.sprite = Some(Sprite2D {
                    texture: Some(path),
                    ..Default::default()
                });
                let id = self.runtime.world.spawn_from_data(ent);
                self.select_single(Some(id));
            }
        }

        if !other_files.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                for (name, rel, ext) in other_files {
                    match ext.as_str() {
                        "rhai" => {
                            if ui.button(&name).on_hover_text(&rel).clicked() {
                                self.open_script_in_editor(&rel);
                            }
                        }
                        "ron" if rel.starts_with("scenes/") => {
                            if ui.button(&name).on_hover_text(format!("Load {rel}")).clicked() {
                                let _ = self.runtime.execute_tool(
                                    "load_scene",
                                    &serde_json::json!({ "path": rel }),
                                    None,
                                );
                                self.undo_history.clear();
                                let first = self.runtime.world.list_entities().first().map(|e| e.id);
                                self.select_single(first);
                            }
                        }
                        "ron" if rel.starts_with("prefabs/") => {
                            if ui
                                .add_enabled(
                                    !self.runtime.world.playing && !self.timeline.preview_active,
                                    egui::Button::new(&name),
                                )
                                .on_hover_text(format!("Spawn {rel}"))
                                .clicked()
                                && let Err(error) = self.insert_editor_prefab(&rel)
                            {
                                self.runtime.world.log(LogLevel::Error, "assets", error);
                            }
                        }
                        "wav" | "ogg" => {
                            if ui.button(&name).on_hover_text(format!("Preview {rel}")).clicked() {
                                let errs = self.runtime.audio.process_commands(
                                    self.runtime.world.project_root.as_deref(),
                                    vec![AudioCommand::PlaySfx {
                                        path: rel,
                                        volume: 0.8,
                                        pitch: 1.0,
                                    }],
                                );
                                for e in errs {
                                    self.runtime.world.log(LogLevel::Warn, "audio", e);
                                }
                            }
                        }
                        "ron" if rel.to_ascii_lowercase().ends_with(".sfx.ron") => {
                            let resp = ui
                                .button(&name)
                                .on_hover_text(tr("Click to preview, double-click or right-click to edit in SFX Studio"));
                            if resp.clicked() {
                                let errs = self.runtime.audio.process_commands(
                                    self.runtime.world.project_root.as_deref(),
                                    vec![AudioCommand::PlaySfx {
                                        path: rel.clone(),
                                        volume: 0.8,
                                        pitch: 1.0,
                                    }],
                                );
                                for e in errs {
                                    self.runtime.world.log(LogLevel::Warn, "audio", e);
                                }
                            }
                            if resp.double_clicked() {
                                self.open_sfx_in_editor(&rel);
                            }
                            resp.context_menu(|ui| {
                                if ui.button(tr("Open in SFX Studio")).clicked() {
                                    self.open_sfx_in_editor(&rel);
                                    ui.close();
                                }
                            });
                        }
                        _ => {
                            ui.label(RichText::new(name).small().color(MUTED))
                                .on_hover_text(&rel);
                        }
                    }
                }
            });
        }
    }

    pub(crate) fn get_or_load_egui_texture(
        &mut self,
        ctx: &egui::Context,
        rel_path: &str,
    ) -> Option<TextureId> {
        let trimmed = rel_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let p = PathBuf::from(trimmed);
        let full = if p.is_absolute() {
            p
        } else if let Some(root) = &self.runtime.world.project_root {
            root.join(p)
        } else {
            p
        };
        if let Some(handle) = self.egui_textures.get(&full) {
            return Some(handle.id());
        }
        let img = image::open(&full).ok()?.into_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let handle = ctx.load_texture(
            full.display().to_string(),
            color_img,
            egui::TextureOptions::NEAREST,
        );
        let id = handle.id();
        self.egui_textures.insert(full, handle);
        Some(id)
    }
}

fn build_dir_tree(dir: &Path, root: &Path) -> DirTreeNode {
    let rel_path = dir
        .strip_prefix(root)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let name = if rel_path.is_empty() {
        String::from("Project")
    } else {
        dir.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_path.clone())
    };
    let mut children = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let cname = entry.file_name().to_string_lossy().to_string();
            if cname.starts_with('.') {
                continue;
            }
            if rel_path.is_empty() && matches!(cname.as_str(), "export" | "saves" | "target") {
                continue;
            }
            children.push(build_dir_tree(&p, root));
        }
    }
    children.sort_by(|a, b| a.name.cmp(&b.name));
    DirTreeNode {
        name,
        rel_path,
        children,
    }
}

pub(crate) fn sanitize_asset_stem(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        String::from("new_item")
    } else {
        s
    }
}
