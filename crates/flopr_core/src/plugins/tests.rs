use super::*;
use crate::{EngineWorld, EntityData, PrefabData};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "flopr_plugin_test_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, key: &str, data: &str) {
        let path = self.0.join(key);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    fn install(&self, id: &str, fields: &str) {
        self.write(
            &format!("plugins/{id}/plugin.ron"),
            &format!(r#"(api_version: 1, id: "{id}", {fields})"#),
        );
    }

    fn discover(&self) -> PluginRegistry {
        discover_plugins(&self.0)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn legacy_project_is_unchanged() {
    let dir = Project::new();
    dir.write("project.ron", "(name: \"Old project\")");
    let registry = dir.discover();
    assert!(registry.plugins.is_empty());
    assert!(registry.diagnostics.is_empty());
    assert!(set_plugin_enabled(&dir.0, "missing", true).is_err());
    assert!(!dir.0.join("plugins").exists());
}

#[test]
fn activation_is_opt_in_persistent_and_dependency_ordered() {
    let dir = Project::new();
    dir.install(
        "demo",
        r#"dependencies: ["shared", "shared"], modules: {"math":"src/calc.rhai"}"#,
    );
    dir.install("shared", "");
    dir.write(
        "plugins/demo/src/calc.rhai",
        "throw \"must not run at discovery\";",
    );
    let before = dir.discover();
    assert_eq!(before.plugins.len(), 2);
    assert!(!before.plugins[0].enabled);
    assert!(before.module_path("demo", "math").is_err());
    let pending = set_plugin_enabled(&dir.0, "demo", true).unwrap();
    assert!(pending.plugins[0].enabled);
    assert!(!pending.plugins[0].active);
    assert!(!pending.plugins[1].enabled);
    assert!(
        pending
            .diagnostics
            .iter()
            .any(|d| d.contains("disabled") && d.contains("shared"))
    );
    let active = set_plugin_enabled(&dir.0, "shared", true).unwrap();
    assert_eq!(active.load_order, ["shared", "demo"]);
    assert!(active.diagnostics.is_empty());
    assert_eq!(
        dir.discover().module_path("demo", "math").unwrap(),
        "plugins/demo/src/calc.rhai"
    );
    assert!(active.module_path("demo", "unknown").is_err());
    assert!(active.prefab_path("demo", "math").is_err());
    assert!(set_plugin_enabled(&dir.0, "ghost", true).is_err());
    let disabled = set_plugin_enabled(&dir.0, "shared", false).unwrap();
    assert!(disabled.load_order.is_empty());
    assert!(dir.discover().module_path("demo", "math").is_err());
}

#[test]
fn selected_prefab_spawns_a_real_hierarchy_and_preserves_source() {
    let dir = Project::new();
    dir.install(
        "kit",
        r#"prefabs: {"Beacon":"templates/beacon.prefab.ron"}"#,
    );
    let mut child = EntityData::new_empty(2, "Light");
    child.parent = Some(1);
    let data = PrefabData {
        root: EntityData::new_empty(1, "Beacon"),
        children: vec![child],
    };
    let rel = "plugins/kit/templates/beacon.prefab.ron";
    dir.write(rel, &ron::to_string(&data).unwrap());
    assert!(dir.discover().prefab_path("kit", "Beacon").is_err());
    let registry = set_plugin_enabled(&dir.0, "kit", true).unwrap();
    let path = registry.prefab_path("kit", "Beacon").unwrap();
    assert_eq!(path, rel);
    let mut world = EngineWorld::new();
    world.project_root = Some(dir.0.clone());
    let id = world.spawn_prefab(path, Some([4., 5., 0.]), None).unwrap();
    let root = world.get_entity_data(id).unwrap();
    assert_eq!(root.name, "Beacon");
    assert_eq!(root.prefab_source.as_deref(), Some(rel));
    assert_eq!(root.transform.position, [4., 5., 0.]);
    let scene = world.to_scene_data();
    assert!(
        scene
            .entities
            .iter()
            .any(|e| e.name == "Light" && e.parent == Some(id))
    );
    let disabled = set_plugin_enabled(&dir.0, "kit", false).unwrap();
    assert!(disabled.prefab_path("kit", "Beacon").is_err());
    assert_eq!(world.to_scene_data(), scene);
}

#[test]
fn cycles_and_missing_inputs_do_not_disable_unrelated_plugins() {
    let dir = Project::new();
    for (id, dep) in [
        ("loop_a", "loop_b"),
        ("loop_b", "loop_a"),
        ("self_ref", "self_ref"),
        ("blocked", "loop_a"),
        ("missing", "gone"),
        ("indirect", "missing"),
    ] {
        dir.install(id, &format!(r#"dependencies:["{dep}"]"#));
    }
    dir.install("zeta", "");
    dir.install("alpha", "");
    dir.write(
        ENABLED,
        r#"["zeta","blocked","loop_b","self_ref","loop_a","indirect","missing","alpha","orphan"]"#,
    );
    let registry = dir.discover();
    assert_eq!(registry.load_order, ["alpha", "zeta"]);
    for id in ["loop_a", "loop_b", "self_ref", "blocked"] {
        assert!(
            registry
                .diagnostics
                .iter()
                .any(|s| s.starts_with(id) && s.contains("cycle"))
        );
    }
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|s| s.contains("orphan") && s.contains("not installed"))
    );
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|s| s.starts_with("indirect") && s.contains("missing"))
    );
    assert_eq!(registry.diagnostics, dir.discover().diagnostics);
    assert!(
        !set_plugin_enabled(&dir.0, "orphan", false)
            .unwrap()
            .diagnostics
            .iter()
            .any(|s| s.contains("orphan"))
    );
}

#[test]
fn invalid_manifests_are_isolated_and_never_activated() {
    let dir = Project::new();
    dir.write(
        "plugins/future/plugin.ron",
        r#"(api_version:2,id:"future")"#,
    );
    dir.write(
        "plugins/impostor/plugin.ron",
        r#"(api_version:1,id:"good")"#,
    );
    dir.install("auto", "enabled:true");
    dir.install("dup", r#"modules:{"same":"a.rhai","same":"b.rhai"}"#);
    dir.install("unavailable", r#"modules:{"file":"missing.rhai"}"#);
    dir.install("good", "");
    dir.write(
        ENABLED,
        r#"["future","impostor","auto","dup","unavailable","good"]"#,
    );
    let registry = dir.discover();
    assert_eq!(registry.load_order, ["good"]);
    assert_eq!(registry.diagnostics.len(), 5);
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|d| d.contains("unsupported API"))
    );
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|d| d.contains("duplicate export"))
    );
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|d| d.contains("missing.rhai"))
    );
    assert!(set_plugin_enabled(&dir.0, "impostor", true).is_err());
}

#[test]
fn malformed_selection_fails_closed_without_rewriting_it() {
    let dir = Project::new();
    dir.install("good", "");
    for raw in [
        "[",
        r#"["good","../escape"]"#,
        &" ".repeat(MAX_DESCRIPTOR_BYTES as usize + 1),
    ] {
        dir.write(ENABLED, raw);
        let registry = dir.discover();
        assert!(registry.load_order.is_empty());
        assert_eq!(registry.diagnostics.len(), 1);
        assert!(set_plugin_enabled(&dir.0, "good", true).is_err());
        assert_eq!(fs::read_to_string(dir.0.join(ENABLED)).unwrap(), raw);
    }
}

#[test]
fn reject_paths_that_cannot_round_trip_under_the_plugin_directory() {
    let dir = Project::new();
    dir.write("plugins/outside.ron", "()");
    dir.write("plugins/kit/local.ron", "()");
    for rel in [
        "../outside.ron",
        "a/../local.ron",
        "./local.ron",
        "/local.ron",
        "C:/local.ron",
        r"..\outside.ron",
        "a//bad.ron",
        "local.ron:copy.ron",
        "x.dll",
    ] {
        let encoded = ron::to_string(rel).unwrap();
        dir.install("kit", &format!(r#"prefabs:{{"Test":{encoded}}}"#));
        let registry = dir.discover();
        assert!(registry.plugins.is_empty(), "{rel}");
        assert!(
            registry.diagnostics[0].contains("invalid local"),
            "{rel}: {:?}",
            registry.diagnostics
        );
    }
}

#[cfg(any(windows, unix))]
#[test]
fn linked_files_cannot_redirect_exports_or_project_selection() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as link;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_file as link;
    let dir = Project::new();
    dir.install("kit", r#"modules:{"alias":"linked.rhai"}"#);
    dir.install("good", "");
    let outside = dir.0.join("outside.rhai");
    dir.write("outside.rhai", r#"["good"]"#);
    if let Err(e) = link(&outside, dir.0.join("plugins/kit/linked.rhai")) {
        if cfg!(windows) && e.raw_os_error() == Some(1314) {
            return;
        }
        panic!("{e}");
    }
    link(&outside, dir.0.join(ENABLED)).unwrap();
    let registry = dir.discover();
    assert_eq!(registry.plugins.len(), 1);
    assert!(registry.load_order.is_empty());
    assert!(set_plugin_enabled(&dir.0, "good", true).is_err());
    assert_eq!(fs::read_to_string(outside).unwrap(), r#"["good"]"#);
}

#[test]
fn windows_text_files_and_simultaneous_toggles_preserve_selection() {
    let dir = Project::new();
    dir.write(
        "plugins/base/plugin.ron",
        "\u{feff}(api_version: 1, id: \"base\")\r\n",
    );
    dir.install("demo", "");
    dir.write(ENABLED, "\u{feff}[\"base\"]\r\n");
    assert_eq!(dir.discover().load_order, ["base"]);
    let temp = "plugins/.flopr-enabled.tmp";
    dir.write(temp, "pending");
    assert!(set_plugin_enabled(&dir.0, "demo", true).is_err());
    assert_eq!(fs::read_to_string(dir.0.join(temp)).unwrap(), "pending");
    assert_eq!(dir.discover().load_order, ["base"]);
    fs::remove_file(dir.0.join(temp)).unwrap();
    assert_eq!(
        set_plugin_enabled(&dir.0, "demo", true).unwrap().load_order,
        ["base", "demo"]
    );
    assert!(!dir.0.join(temp).exists());
}

#[test]
fn packed_registry_reports_missing_selections_without_losing_valid_exports() {
    let dir = Project::new();
    dir.install("base", r#"modules:{"math":"math.rhai"}"#);
    dir.write("plugins/base/math.rhai", "fn twice(x) { x + x }");
    dir.write(ENABLED, r#"["base","missing"]"#);
    let path = dir.0.join("game.fpk");
    AssetPack::pack_project_dir(&dir.0, &path).unwrap();
    let pack = AssetPack::from_file(&path).unwrap();
    dir.install("missing", "");
    let registry = discover_packed_plugins(&pack);
    assert_eq!(registry.load_order, ["base"]);
    assert_eq!(
        registry.module_path("base", "math").unwrap(),
        "plugins/base/math.rhai"
    );
    assert!(
        registry
            .diagnostics
            .iter()
            .any(|d| d.contains("missing") && d.contains("not installed"))
    );
}
