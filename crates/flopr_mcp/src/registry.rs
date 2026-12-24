//! Live editor instance registry for project-scoped MCP auto-attach across parallel windows.

use crate::activity::{is_pid_alive, now_epoch_ms};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorInstance {
    pub pid: u32,
    pub ipc_addr: String,
    #[serde(default)]
    pub project_root: Option<String>,
    #[serde(default)]
    pub project_key: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
    #[serde(default)]
    pub updated_at_ms: u64,
}

pub fn user_data_root() -> PathBuf {
    if let Ok(custom) = std::env::var("FLOPR_USER_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Flopr");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config").join("flopr");
    }
    PathBuf::from(".flopr")
}

pub fn default_instances_dir() -> PathBuf {
    user_data_root().join("instances")
}

pub fn normalize_project_key(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut normalized = stripped.replace('\\', "/");
    while normalized.len() > 1 && normalized.ends_with('/') {
        if cfg!(windows) && normalized.len() == 3 && normalized.as_bytes()[1] == b':' {
            break;
        }
        normalized.pop();
    }
    if cfg!(windows) {
        normalized.to_ascii_lowercase()
    } else {
        normalized
    }
}

fn instance_file(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("editor_{pid}.json"))
}

fn write_instance_atomic(dir: &Path, instance: &EditorInstance) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = instance_file(dir, instance.pid);
    let tmp = dir.join(format!(
        "editor_{}_{}.tmp",
        instance.pid,
        crate::next_temp_seq()
    ));
    let json = serde_json::to_string_pretty(instance).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    Ok(path)
}

pub fn register_editor_instance(pid: u32, ipc_addr: &str) -> Result<PathBuf, String> {
    register_editor_instance_in_dir(&default_instances_dir(), pid, ipc_addr)
}

pub fn register_editor_instance_in_dir(
    dir: &Path,
    pid: u32,
    ipc_addr: &str,
) -> Result<PathBuf, String> {
    let instance = EditorInstance {
        pid,
        ipc_addr: ipc_addr.to_string(),
        project_root: None,
        project_key: None,
        project_name: None,
        updated_at_ms: now_epoch_ms(),
    };
    write_instance_atomic(dir, &instance)
}

pub fn update_editor_project(
    pid: u32,
    ipc_addr: &str,
    project_root: Option<&Path>,
    project_name: Option<&str>,
) -> Result<PathBuf, String> {
    update_editor_project_in_dir(
        &default_instances_dir(),
        pid,
        ipc_addr,
        project_root,
        project_name,
    )
}

pub fn update_editor_project_in_dir(
    dir: &Path,
    pid: u32,
    ipc_addr: &str,
    project_root: Option<&Path>,
    project_name: Option<&str>,
) -> Result<PathBuf, String> {
    let (root_str, key_str) = match project_root {
        Some(root) => {
            let norm = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            let s = norm.to_string_lossy();
            let clean = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
            let key = normalize_project_key(root);
            (Some(clean), Some(key))
        }
        None => (None, None),
    };
    let instance = EditorInstance {
        pid,
        ipc_addr: ipc_addr.to_string(),
        project_root: root_str,
        project_key: key_str,
        project_name: project_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        updated_at_ms: now_epoch_ms(),
    };
    write_instance_atomic(dir, &instance)
}

pub fn unregister_editor_instance(pid: u32) {
    unregister_editor_instance_in_dir(&default_instances_dir(), pid);
}

pub fn unregister_editor_instance_in_dir(dir: &Path, pid: u32) {
    let _ = fs::remove_file(instance_file(dir, pid));
}

pub fn list_live_editors() -> Vec<EditorInstance> {
    list_live_editors_in_dir(&default_instances_dir())
}

pub fn list_live_editors_in_dir(dir: &Path) -> Vec<EditorInstance> {
    list_live_editors_with_liveness(dir, is_pid_alive)
}

fn list_live_editors_with_liveness(
    dir: &Path,
    is_alive: impl Fn(u32) -> bool,
) -> Vec<EditorInstance> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut live = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut inst) = serde_json::from_str::<EditorInstance>(&raw) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if !is_alive(inst.pid) {
            let _ = fs::remove_file(&path);
            continue;
        }
        if inst.project_key.is_none()
            && let Some(root) = inst.project_root.as_deref()
        {
            inst.project_key = Some(normalize_project_key(Path::new(root)));
        }
        live.push(inst);
    }
    live.sort_by(|a, b| {
        b.updated_at_ms
            .cmp(&a.updated_at_ms)
            .then_with(|| a.pid.cmp(&b.pid))
    });
    live
}

pub fn find_editor_for_project(project_root: &Path) -> Option<EditorInstance> {
    find_editor_for_project_in_dir(&default_instances_dir(), project_root)
}

pub fn find_editor_for_project_in_dir(dir: &Path, project_root: &Path) -> Option<EditorInstance> {
    let key = normalize_project_key(project_root);
    list_live_editors_in_dir(dir)
        .into_iter()
        .find(|inst| inst.project_key.as_deref() == Some(key.as_str()))
}

pub fn find_editor_by_pid(pid: u32) -> Option<EditorInstance> {
    find_editor_by_pid_in_dir(&default_instances_dir(), pid)
}

pub fn find_editor_by_pid_in_dir(dir: &Path, pid: u32) -> Option<EditorInstance> {
    list_live_editors_in_dir(dir)
        .into_iter()
        .find(|inst| inst.pid == pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "flopr_registry_test_{tag}_{}_{}",
            std::process::id(),
            crate::next_temp_seq()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn register_update_find_and_unregister_in_isolated_dir() {
        let dir = temp_dir("lifecycle");
        let pid = std::process::id();
        let proj = dir.join("MyGame");
        fs::create_dir_all(&proj).unwrap();

        let path = register_editor_instance_in_dir(&dir, pid, "127.0.0.1:41234").unwrap();
        assert!(path.is_file());
        let found = find_editor_by_pid_in_dir(&dir, pid).unwrap();
        assert_eq!(found.ipc_addr, "127.0.0.1:41234");
        assert!(found.project_root.is_none());

        update_editor_project_in_dir(&dir, pid, "127.0.0.1:41234", Some(&proj), Some("MyGame"))
            .unwrap();
        let by_proj = find_editor_for_project_in_dir(&dir, &proj).unwrap();
        assert_eq!(by_proj.pid, pid);
        assert_eq!(by_proj.project_name.as_deref(), Some("MyGame"));

        unregister_editor_instance_in_dir(&dir, pid);
        assert!(find_editor_by_pid_in_dir(&dir, pid).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dead_pids_are_pruned_and_legacy_json_loads() {
        let dir = temp_dir("prune");
        let legacy = r#"{"pid": 424242, "ipc_addr": "127.0.0.1:5000"}"#;
        let legacy_parsed: EditorInstance = serde_json::from_str(legacy).unwrap();
        assert_eq!(legacy_parsed.pid, 424242);
        assert!(legacy_parsed.project_root.is_none());
        assert_eq!(legacy_parsed.updated_at_ms, 0);

        fs::write(dir.join("editor_999999.json"), legacy).unwrap();
        let alive_pid = std::process::id();
        register_editor_instance_in_dir(&dir, alive_pid, "127.0.0.1:5001").unwrap();

        let live = list_live_editors_with_liveness(&dir, |p| p == alive_pid);
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].pid, alive_pid);
        assert!(!dir.join("editor_999999.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn normalize_project_key_is_case_insensitive_on_windows() {
        let a = normalize_project_key(Path::new(r"C:\Games\SpaceSim\"));
        let b = normalize_project_key(Path::new("c:/games/spacesim"));
        assert_eq!(a, b);
    }
}
