//! Shared validation of project source files, including active plugin exports.
use super::{EngineRuntime, EngineWorld, asset_exists_in_world, audio_assets};
use flopr_core::plugins::PluginRegistry;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

enum Index<'a> {
    Loose(&'a Path),
    Packed(Vec<&'a str>),
}

impl<'a> Index<'a> {
    fn new(world: &'a EngineWorld) -> Option<Self> {
        if let Some(pack) = world.asset_pack.as_deref() {
            return Some(Self::Packed(pack.list_paths()));
        }
        world.project_root.as_deref().map(Self::Loose)
    }

    fn files(&self, dir: &str) -> Vec<String> {
        match self {
            Self::Loose(root) => {
                let mut out = Vec::new();
                let mut dirs = vec![root.join(dir)];
                while let Some(folder) = dirs.pop() {
                    let Ok(entries) = fs::read_dir(folder) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        let Ok(kind) = entry.file_type() else {
                            continue;
                        };
                        if kind.is_dir() {
                            dirs.push(entry.path());
                        } else if kind.is_file()
                            && let Ok(rel) = entry.path().strip_prefix(root)
                        {
                            out.push(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
                out.sort_unstable();
                out
            }
            Self::Packed(paths) => {
                // AssetPack::list_paths is sorted. Search once per group, without rescanning the pack.
                let prefix = format!("{dir}/");
                let start = paths.partition_point(|p| *p < prefix.as_str());
                paths[start..]
                    .iter()
                    .take_while(|p| p.starts_with(&prefix))
                    .map(|p| (*p).to_owned())
                    .collect()
            }
        }
    }
}

pub(super) fn inventory(world: &EngineWorld) -> Result<Value, String> {
    let index = Index::new(world).ok_or("No project loaded")?;
    Ok(json!({
        "scenes": index.files("scenes"),
        "scripts": index.files("scripts"),
        "prefabs": index.files("prefabs"),
        "data": index.files("data"),
        "textures": index.files("assets/textures"),
        "audio": index.files("assets/audio"),
        "fonts": index.files("assets/fonts"),
        "models": index.files("assets/models"),
        "materials": index.files("assets/materials"),
        "shaders": index.files("assets/shaders"),
    }))
}

#[derive(Default)]
pub(super) struct Sources {
    pub scripts: BTreeSet<String>,
    pub scenes: BTreeSet<String>,
    pub prefabs: BTreeSet<String>,
}

impl Sources {
    pub fn gather(world: &EngineWorld, registry: &PluginRegistry) -> Self {
        let mut files = Self::default();
        if let Some(index) = Index::new(world) {
            let paths = |dir: &str, suffix: &'static str| {
                index
                    .files(dir)
                    .into_iter()
                    .filter(move |p| p.ends_with(suffix))
            };
            files.scripts.extend(paths("scripts", ".rhai"));
            files.scenes.extend(paths("scenes", ".ron"));
            files.prefabs.extend(paths("prefabs", ".ron"));
        }
        // Two public keys can legitimately refer to the same module or prefab.
        for plugin in registry.plugins.iter().filter(|p| p.active) {
            files.scripts.extend(plugin.modules.values().cloned());
            files.prefabs.extend(plugin.prefabs.values().cloned());
        }
        files
    }
}

pub(super) fn check_script(
    rt: &EngineRuntime,
    registry: &PluginRegistry,
    rel: &str,
    names: Option<&HashSet<String>>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let source = match rt.world.read_project_string(rel) {
        Ok(source) => source,
        Err(e) => {
            errors.push(format!("Cannot read script {rel}: {e}"));
            return;
        }
    };
    if let Err(e) = rt.scripts.validate_source(&source) {
        errors.push(format!("Script compile error in {rel}: {e}"));
    }
    for (name, literal) in audio_assets::references(&source) {
        match name {
            "import" => {
                if let Some(spec) = literal.strip_prefix("plugin:") {
                    let result = spec
                        .split_once('/')
                        .ok_or_else(|| "expected plugin:<id>/<key>".to_string())
                        .and_then(|(id, key)| registry.module_path(id, key));
                    if let Err(err) = result {
                        errors.push(format!("{rel}: import \"{literal}\": {err}"));
                    }
                }
            }
            "find_id"
            | "find_by_name"
            | "set_ui_text"
            | "set_ui_visible"
            | "set_ui_group_visible" => {
                if names.is_some_and(|names| !names.contains(&literal)) {
                    warnings.push(format!(
                        "{rel}: {name}(\"{literal}\") not found in active scene"
                    ));
                }
            }
            _ if asset_exists_in_world(&rt.world, &literal) => {}
            "spawn_prefab" => {
                errors.push(format!("{rel}: spawn_prefab(\"{literal}\") missing prefab"))
            }
            "load_scene" | "load_scene_additive" | "transition_to_scene" => {
                errors.push(format!("{rel}: {name}(\"{literal}\") missing scene"));
            }
            _ => errors.push(format!("{rel}: {name} missing asset: {literal}")),
        }
    }
}
