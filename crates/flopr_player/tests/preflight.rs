#![cfg(not(any(target_os = "android", target_arch = "wasm32")))]

use flopr_core::{AssetPack, EntityData, ProjectConfig, SceneData, Script};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "flopr_player_check_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("scenes")).unwrap();
        fs::create_dir(path.join("scripts")).unwrap();
        fs::write(
            path.join("project.ron"),
            ron::to_string(&ProjectConfig::default()).unwrap(),
        )
        .unwrap();
        Self(path)
    }

    fn scene(&self, entities: Vec<EntityData>) {
        let scene = SceneData {
            entities,
            ..Default::default()
        };
        fs::write(
            self.0.join("scenes/main.ron"),
            ron::to_string(&scene).unwrap(),
        )
        .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn checker() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_flopr_player"));
    command.args(["--check", "--json"]);
    command
}

#[test]
fn desktop_check_handles_mixed_inputs_without_compiling_or_running_scripts() {
    let dir = Fixture::new("mixed");
    let mut actor = EntityData::new_empty(3, "main");
    actor.extra_scripts.push(Script {
        path: "scripts/test.rhai".into(),
        params: Default::default(),
    });
    dir.scene(vec![actor]);
    let script = dir.0.join("scripts/test.rhai");
    fs::write(&script, "invalid syntax deliberately !!!").unwrap();
    let pack_path = dir.0.join("game.fpk");
    AssetPack::pack_project_dir(&dir.0, &pack_path).unwrap();
    let mut command = checker();
    command
        .arg("--project")
        .arg(&dir.0)
        .arg("--pack")
        .arg(&pack_path);
    let valid = command.output().unwrap();
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stdout)
    );
    let report: Value = serde_json::from_slice(&valid.stdout).unwrap();
    assert_eq!(report["ok"], true);
    for row in report["results"].as_array().unwrap() {
        assert_eq!(row["entities"], 1);
        assert_eq!(row["scripts"], 1);
        assert_eq!(row["start_scene"], "scenes/main.ron");
    }
    fs::remove_file(&script).unwrap();
    let mixed = command.output().unwrap();
    assert_eq!(mixed.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&mixed.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["results"][0]["ok"], false);
    assert!(
        report["results"][0]["error"]
            .as_str()
            .unwrap()
            .contains("scripts/test.rhai")
    );
    assert_eq!(report["results"][1]["ok"], true);

    // Repack without the script, then restore it on disk. A pack check must
    // catch this even though the sibling loose project works again.
    AssetPack::pack_project_dir(&dir.0, &pack_path).unwrap();
    fs::write(&script, "").unwrap();
    let mixed = command.output().unwrap();
    assert_eq!(mixed.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&mixed.stdout).unwrap();
    assert_eq!(report["results"][0]["ok"], true);
    assert_eq!(report["results"][1]["ok"], false);
}

#[test]
fn checker_reports_structural_errors_and_never_opens_window_on_bad_arguments() {
    assert_eq!(
        checker().arg("--project").output().unwrap().status.code(),
        Some(2)
    );
    let dir = Fixture::new("invalid");
    let mut command = checker();
    command.arg("--project").arg(&dir.0);
    let mut report = || {
        let result = command.output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        let parsed: Value = serde_json::from_slice(&result.stdout).unwrap();
        parsed["results"][0]["error"].as_str().unwrap().to_string()
    };
    let mut child = EntityData::new_empty(1, "child");
    let mut parent = EntityData::new_empty(2, "parent");
    child.parent = Some(2);
    parent.parent = Some(1);
    dir.scene(vec![child.clone(), parent]);
    assert!(report().contains("cycle"));
    let mut grandchild = EntityData::new_empty(0, "earlier");
    grandchild.parent = Some(1);
    dir.scene(vec![grandchild, child.clone()]);
    assert!(report().contains("Missing parent 2 for entity 1"));
    dir.scene(vec![child.clone(), child]);
    assert!(report().contains("Duplicate entity"));
    dir.scene(vec![EntityData::new_empty(u64::MAX, "overflow")]);
    assert!(report().contains("No free ID"));
    fs::write(dir.0.join("scenes/main.ron"), "(bad scene)").unwrap();
    assert!(report().contains("scenes/main.ron"));
    let config = ProjectConfig {
        fixed_dt: 0.0,
        ..Default::default()
    };
    fs::write(dir.0.join("project.ron"), ron::to_string(&config).unwrap()).unwrap();
    assert!(report().contains("fixed_dt"));
}
