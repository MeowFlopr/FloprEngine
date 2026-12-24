//! Desktop preflight: load the same manifest and ECS data as the player without
//! creating a window, initializing devices, compiling code, or running scripts.

use flopr_core::plugins::{discover_packed_plugins, discover_plugins};
use flopr_core::{AssetPack, EngineWorld, SceneData, project_asset_key};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "Usage: flopr_player --check [--json] (--project DIR | --pack FILE)...";

struct Target {
    path: PathBuf,
    packed: bool,
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Option<(bool, Vec<Target>)> {
    let mut json = false;
    let mut targets = Vec::new();
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--check" => continue,
            "--json" => json = true,
            "--project" | "--pack" => {
                let path = args.next()?;
                if path.is_empty() || path.to_string_lossy().starts_with("--") {
                    return None;
                }
                targets.push(Target {
                    path: path.into(),
                    packed: arg == "--pack",
                });
            }
            _ => return None,
        }
    }
    (!targets.is_empty()).then_some((json, targets))
}

pub(super) fn run(args: impl Iterator<Item = OsString>) -> ExitCode {
    let Some((as_json, targets)) = parse(args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut results = Vec::with_capacity(targets.len());
    let mut success = true;
    for target in targets {
        let path = target.path.display();
        let mut row = match inspect(&target) {
            Ok(report) => {
                if !as_json {
                    println!(
                        "OK {path}: {} ({}, {} entities, {} scripts)",
                        report["start_scene"].as_str().unwrap_or_default(),
                        report["view_mode"].as_str().unwrap_or_default(),
                        report["entities"],
                        report["scripts"]
                    );
                    if let Some(warnings) = report["plugin_diagnostics"].as_array() {
                        for warning in warnings {
                            println!("  plugin: {}", warning.as_str().unwrap_or_default());
                        }
                    }
                }
                report
            }
            Err(error) => {
                success = false;
                if !as_json {
                    eprintln!("FAIL {path}: {error}");
                }
                json!({"ok": false, "error": error})
            }
        };
        row["path"] = json!(path.to_string());
        row["kind"] = json!(if target.packed { "pack" } else { "project" });
        results.push(row);
    }
    if as_json {
        println!("{}", json!({ "ok": success, "results": results }));
    }
    if success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn local_file(root: &Path, rel: &str) -> Result<(), String> {
    project_asset_key(rel).ok_or_else(|| format!("Invalid project path: {rel}"))?;
    let path = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("{rel}: {e}"))?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(format!("Not a file inside this project: {rel}"));
    }
    Ok(())
}

fn inspect(target: &Target) -> Result<Value, String> {
    let mut world = EngineWorld::new();
    let start_scene = if target.packed {
        let pack = AssetPack::from_file(&target.path).map_err(|e| e.to_string())?;
        // Never let loose files next to an export cover up missing packed content.
        world.open_pack_manifest_only(Arc::new(pack), None)
    } else {
        let root = target.path.canonicalize().map_err(|e| e.to_string())?;
        local_file(&root, "project.ron")?;
        world.open_project_manifest_only(root)
    }
    .map_err(|e| format!("project.ron: {e}"))?;

    let config = world
        .project_config
        .as_ref()
        .ok_or("Missing project config")?;
    if !config.fixed_dt.is_finite() || config.fixed_dt <= 0.0 {
        return Err("project.ron: fixed_dt must be finite and positive".into());
    }
    let require_file = |rel: &str| match (&world.asset_pack, &world.project_root) {
        (Some(pack), _) if pack.contains(rel) => Ok(()),
        (Some(_), _) => Err(format!("Missing from pack: {rel}")),
        (_, Some(root)) => local_file(root, rel),
        _ => Err("Missing project source".into()),
    };
    require_file(&start_scene)?;
    let raw = world
        .read_project_string(&start_scene)
        .map_err(|e| format!("{start_scene}: {e}"))?;
    let scene: SceneData = ron::from_str(&raw).map_err(|e| format!("{start_scene}: {e}"))?;
    validate_hierarchy(&scene).map_err(|e| format!("{start_scene}: {e}"))?;
    let mut scripts = BTreeSet::new();
    for entity in &scene.entities {
        for script in entity.script.iter().chain(&entity.extra_scripts) {
            if scripts.insert(&script.path) {
                require_file(&script.path)
                    .map_err(|e| format!("{start_scene}: entity {} script: {e}", entity.id))?;
            }
        }
    }
    let plugins = match (&world.asset_pack, &world.project_root) {
        (Some(pack), _) => discover_packed_plugins(pack),
        (_, Some(root)) => discover_plugins(root),
        _ => unreachable!(),
    };
    world.load_scene_data(&scene);
    Ok(json!({
        "ok": true,
        "start_scene": start_scene,
        "scene": world.scene_name,
        "view_mode": world.view_mode,
        "entities": world.ecs.len(),
        "scripts": scripts.len(),
        "plugins": plugins.load_order,
        "plugin_diagnostics": plugins.diagnostics,
    }))
}

// Validate before ECS insertion: a second copy of an ID would mask the first,
// and reserving the next ID after u64::MAX would overflow.
fn validate_hierarchy(scene: &SceneData) -> Result<(), String> {
    let mut parents = BTreeMap::new();
    for entity in &scene.entities {
        if entity.id == u64::MAX {
            return Err("No free ID after the highest entity ID".into());
        }
        if parents.insert(entity.id, entity.parent).is_some() {
            return Err(format!("Duplicate entity ID {}", entity.id));
        }
    }
    let mut complete = BTreeSet::new();
    let mut chain = BTreeSet::new();
    for &id in parents.keys() {
        let mut next = Some(id);
        let mut child = id;
        while let Some(node) = next {
            if complete.contains(&node) {
                break;
            }
            if !chain.insert(node) {
                return Err(format!("Parent cycle at entity {node}"));
            }
            next = *parents
                .get(&node)
                .ok_or_else(|| format!("Missing parent {node} for entity {child}"))?;
            child = node;
        }
        complete.extend(chain.iter().copied());
        chain.clear();
    }
    Ok(())
}
