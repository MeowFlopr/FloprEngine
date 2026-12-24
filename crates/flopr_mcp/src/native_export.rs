use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

#[cfg(windows)]
const KIT: [&str; 3] = ["Flopr.exe", "flopr_mcp.exe", "flopr_player.exe"];
#[cfg(not(windows))]
const KIT: [&str; 3] = ["flopr_editor", "flopr_mcp", "flopr_player"];
const PLAYER: &str = KIT[2];
const MANIFEST: &str = "flopr-build.json";
pub(crate) const PROJECT_DIRS: [&str; 6] = ["scenes", "scripts", "prefabs", "assets", "data", "plugins"];

fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub(crate) fn exe_filename_for_project(project_name: Option<&str>) -> String {
    let raw = project_name.unwrap_or("FloprGame").trim();
    let mut stem: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    stem = stem.trim_matches(|c: char| c.is_whitespace() || c == '.').to_string();
    if cfg!(windows) && stem.to_ascii_lowercase().ends_with(".exe") {
        let end = stem.len().saturating_sub(4);
        stem = stem[..end]
            .trim_matches(|c: char| c.is_whitespace() || c == '.')
            .to_string();
    }
    let reserved = matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6"
            | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6"
            | "LPT7" | "LPT8" | "LPT9"
    );
    if stem.is_empty() || reserved {
        stem = String::from("FloprGame");
    }
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem
    }
}

pub(crate) fn check_destination(out: &Path, exe_name: &str) -> Result<(), String> {
    for name in [exe_name, PLAYER, "game.fpk", "project.ron"]
        .into_iter()
        .chain(PROJECT_DIRS)
    {
        let path = out.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(format!(
                    "{} already exists. Choose a fresh export folder to avoid mixing builds.",
                    path.display()
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(format!("Cannot check {}: {e}", path.display())),
        }
    }
    Ok(())
}

fn copy_verified(
    host: &Path,
    out: &Path,
    exe_name: &str,
    icon_path: Option<&Path>,
) -> Result<(String, bool), String> {
    let dir = host.parent().ok_or("Cannot locate executable directory")?;
    let name = host
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let bytes = fs::read(dir.join(MANIFEST)).map_err(|e| format!("Cannot read {MANIFEST}: {e}"))?;
    let manifest: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid {MANIFEST}: {e}"))?;
    let editor = if cfg!(windows) && manifest.contains_key("flopr_editor.exe") {
        "flopr_editor.exe"
    } else {
        KIT[0]
    };
    if !editor.eq_ignore_ascii_case(name) && !KIT[1].eq_ignore_ascii_case(name) {
        return Err(format!(
            "Unrecognized export host {name}. Run Flopr or MCP from a verified kit."
        ));
    }
    for file in [editor, KIT[1], PLAYER] {
        let optional_missing_mcp = file == KIT[1] && name.eq_ignore_ascii_case(editor);
        let optional_missing_editor = file == editor && name.eq_ignore_ascii_case(KIT[1]);
        if (optional_missing_mcp || optional_missing_editor)
            && !dir.join(file).try_exists().map_err(|e| e.to_string())?
        {
            continue;
        }
        let expected = manifest
            .get(file)
            .ok_or_else(|| format!("{file} missing from {MANIFEST}"))?;
        let actual =
            sha256(&dir.join(file)).map_err(|e| format!("Cannot verify sibling {file}: {e}"))?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "{file} SHA-256 mismatch. Restore all files from the same kit."
            ));
        }
    }

    let dest = out.join(exe_name);
    let mut src = File::open(dir.join(PLAYER)).map_err(|e| format!("Cannot open {PLAYER}: {e}"))?;
    let mut dst =
        File::create_new(&dest).map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;
    let copied = (|| -> io::Result<String> {
        io::copy(&mut src, &mut dst)?;
        dst.set_permissions(src.metadata()?.permissions())?;
        drop(dst);
        let hash = sha256(&dest)?;
        if !hash.eq_ignore_ascii_case(&manifest[PLAYER]) {
            return Err(io::Error::other("copied Player SHA-256 mismatch"));
        }
        Ok(hash)
    })();
    let mut final_hash = copied.map_err(|e| {
        let cleanup = fs::remove_file(&dest)
            .err()
            .map(|err| format!(" Cleanup failed: {err}"))
            .unwrap_or_default();
        format!("Cannot copy {PLAYER}: {e}.{cleanup}")
    })?;

    let mut icon_applied = false;
    if cfg!(windows)
        && let Some(icon) = icon_path
        && icon.is_file()
    {
        crate::win_icon::replace_exe_icon(&dest, icon).map_err(|e| {
            let _ = fs::remove_file(&dest);
            format!("Cannot apply custom exe icon: {e}")
        })?;
        final_hash = sha256(&dest).map_err(|e| format!("Cannot hash {}: {e}", dest.display()))?;
        icon_applied = true;
    }

    Ok((final_hash, icon_applied))
}

pub(crate) fn finish(
    mut data: Value,
    out: &Path,
    bundle: bool,
    exe_name: &str,
    icon_path: Option<&Path>,
) -> Value {
    let result = if bundle {
        std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|host| copy_verified(&host, out, exe_name, icon_path))
    } else {
        Err("Player bundling disabled by request".to_owned())
    };
    data["target"] = json!("native");
    data["player_bundled"] = json!(result.is_ok());
    match result {
        Ok((hash, icon_applied)) => {
            data["status"] = json!("standalone");
            data["player_sha256"] = json!(hash);
            data["exe_name"] = json!(exe_name);
            data["exe_file"] = json!(out.join(exe_name).display().to_string());
            data["icon_applied"] = json!(icon_applied);
        }
        Err(reason) => {
            data["status"] = json!("data_only");
            data["player_message"] =
                json!(format!("Game data only. No standalone Player. {reason}"));
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_game_requires_matching_kit_and_fresh_destination() {
        let root = std::env::temp_dir().join(format!(
            "flopr_kit_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let kit = root.join("debug");
        let out = root.join("out");
        for dir in [&kit, &out, &root.join("release")] {
            fs::create_dir_all(dir).unwrap();
        }
        let mut manifest = json!({});
        for file in KIT {
            fs::write(kit.join(file), file).unwrap();
            manifest[file] = json!(sha256(&kit.join(file)).unwrap());
        }
        let host = kit.join(KIT[1]);
        let custom_exe = exe_filename_for_project(Some("My Cool Game"));
        assert_eq!(
            custom_exe,
            if cfg!(windows) { "My Cool Game.exe" } else { "My Cool Game" }
        );
        let dest = out.join(PLAYER);
        assert!(copy_verified(&host, &out, PLAYER, None).unwrap_err().contains(MANIFEST));
        fs::write(kit.join(MANIFEST), manifest.to_string()).unwrap();
        fs::write(root.join("release").join(PLAYER), b"old release").unwrap();
        fs::remove_file(kit.join(PLAYER)).unwrap();
        assert!(copy_verified(&host, &out, PLAYER, None).unwrap_err().contains("sibling"));
        assert!(!dest.exists());
        for file in KIT {
            fs::write(kit.join(file), b"another build").unwrap();
            assert!(
                copy_verified(&host, &out, PLAYER, None)
                    .unwrap_err()
                    .contains("SHA-256 mismatch")
            );
            fs::write(kit.join(file), file).unwrap();
        }
        fs::write(&dest, b"stale").unwrap();
        assert!(check_destination(&out, PLAYER).is_err());
        assert!(
            copy_verified(&host, &out, PLAYER, None)
                .unwrap_err()
                .contains("Cannot create")
        );
        assert_eq!(fs::read(&dest).unwrap(), b"stale");
        fs::remove_file(&dest).unwrap();
        check_destination(&out, PLAYER).unwrap();
        for host in &KIT[..2] {
            let (hash, icon_applied) = copy_verified(&kit.join(host), &out, PLAYER, None).unwrap();
            assert!(!icon_applied);
            assert_eq!(hash, sha256(&dest).unwrap());
            assert_eq!(hash, sha256(&kit.join(PLAYER)).unwrap());
            fs::remove_file(&dest).unwrap();
        }
        fs::remove_file(kit.join(KIT[1])).unwrap();
        copy_verified(&kit.join(KIT[0]), &out, PLAYER, None).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), PLAYER.as_bytes());
        fs::remove_file(&dest).unwrap();

        fs::write(kit.join(KIT[1]), KIT[1]).unwrap();
        fs::remove_file(kit.join(KIT[0])).unwrap();
        let (hash, icon_applied) = copy_verified(&kit.join(KIT[1]), &out, PLAYER, None).unwrap();
        assert!(!icon_applied);
        assert_eq!(hash, sha256(&dest).unwrap());
        assert_eq!(fs::read(&dest).unwrap(), PLAYER.as_bytes());
        fs::remove_file(&dest).unwrap();

        for file in [KIT[1], PLAYER] {
            fs::write(kit.join(file), b"tampered").unwrap();
            assert!(
                copy_verified(&kit.join(KIT[1]), &out, PLAYER, None)
                    .unwrap_err()
                    .contains("SHA-256 mismatch")
            );
            fs::write(kit.join(file), file).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }
}

pub(crate) fn copy_project(root: &Path, out: &Path) -> Result<usize, String> {
    let entries = flopr_core::project_export_files(root).map_err(|e| e.to_string())?;
    let tops: std::collections::BTreeSet<_> =
        entries.iter().filter_map(|s| s.split('/').next()).collect();
    for top in tops {
        let path = out.join(top);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(format!(
                    "{} already exists. Choose a fresh export folder to avoid mixing builds.",
                    path.display()
                ));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => (),
            Err(err) => return Err(format!("Cannot check {}: {err}", path.display())),
        }
    }
    for rel in &entries {
        let target = out.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Cannot create {}: {err}", parent.display()))?;
        }
        let mut src =
            File::open(root.join(rel)).map_err(|err| format!("Cannot open {rel}: {err}"))?;
        let mut dst =
            File::create_new(&target).map_err(|err| format!("Cannot create {rel}: {err}"))?;
        io::copy(&mut src, &mut dst).map_err(|err| format!("Cannot copy {rel}: {err}"))?;
    }
    Ok(entries.len())
}

#[cfg(test)]
mod loose_tests {
    use super::*;
    use crate::EngineRuntime;
    use flopr_core::AssetPack;
    #[test]
    fn loose_and_fpk_export_match_with_sidecars_and_custom_shaders() {
        let root = std::env::temp_dir().join(format!("flopr_export_parity_{}", std::process::id()));
        fs::create_dir_all(root.join("scenes")).unwrap();
        fs::create_dir_all(root.join("studio/models")).unwrap();
        fs::write(root.join("project.ron"), "()").unwrap();
        fs::write(
            root.join("scenes/a.ron"),
            r#""studio/models/set.gltf" "studio/fog.wgsl""#,
        )
        .unwrap();
        fs::write(
            root.join("studio/models/set.gltf"),
            r#"{"buffers":[{"uri":"set.bin"}],"images":[{"uri":"../lamp.png"}]}"#,
        )
        .unwrap();
        fs::write(root.join("studio/models/set.bin"), [1, 2, 3]).unwrap();
        fs::write(root.join("studio/fog.wgsl"), "fog").unwrap();
        fs::write(root.join("studio/lamp.png"), b"texture").unwrap();
        let mut rt = EngineRuntime::new_headless();
        rt.world.project_root = Some(root.clone());
        for (dir, pack) in [("loose", false), ("packed", true)] {
            let r = rt.execute_tool(
                "export_game",
                &json!({"output_dir":dir,"pack_assets":pack,"bundle_player":false}),
                None,
            );
            assert!(r.ok, "{:?}", r.error);
            assert_eq!(r.result["files_copied"], 6);
        }
        let archive = AssetPack::from_file(&root.join("packed/game.fpk")).unwrap();
        for path in archive.list_paths() {
            assert_eq!(
                archive.read_bytes(path).unwrap(),
                fs::read(root.join("loose").join(path)).unwrap()
            );
        }
        let duplicate = root.join("conflict/studio");
        fs::create_dir_all(&duplicate).unwrap();
        fs::write(duplicate.join("fog.wgsl"), "previous").unwrap();
        assert!(copy_project(&root, &root.join("conflict")).is_err());
        assert!(!root.join("conflict/project.ron").exists());
        assert_eq!(fs::read(duplicate.join("fog.wgsl")).unwrap(), b"previous");
        let _ = fs::remove_dir_all(&root);
    }
}
