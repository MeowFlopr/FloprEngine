//! Web (WASM) export bundler: writes `game.fpk`, `index.html`, `wasm_loader.js`,
//! optional favicon, and copies or builds `flopr_player.js` + `flopr_player_bg.wasm`.

use flopr_core::{AssetPack, ProjectConfig};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub fn export_wasm_bundle(
    root: &Path,
    out_dir: &Path,
    project_config: Option<&ProjectConfig>,
) -> Result<Value, String> {
    let pack_path = out_dir.join("game.fpk");
    let (files_packed, pack_bytes) =
        AssetPack::pack_project_dir(root, &pack_path).map_err(|e| e.to_string())?;

    let game_title = project_config
        .map(|c| c.name.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("FloprGame");
    let (win_w, win_h) = project_config
        .map(|c| (c.window_size[0].max(320), c.window_size[1].max(240)))
        .unwrap_or((1280, 720));

    let custom_icon = project_config
        .and_then(|c| c.icon_path.as_deref().or(c.android.icon_path.as_deref()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|rel| {
            let p = PathBuf::from(rel);
            if p.is_absolute() { p } else { root.join(p) }
        })
        .filter(|p| p.is_file());

    let mut favicon_tag = String::new();
    let mut favicon_applied = false;
    if let Some(src_icon) = custom_icon {
        let dst_icon = out_dir.join("favicon.png");
        let saved = if let Ok(img) = image::open(&src_icon) {
            img.save_with_format(&dst_icon, image::ImageFormat::Png).is_ok()
        } else {
            fs::copy(&src_icon, &dst_icon).is_ok()
        };
        if saved {
            favicon_tag = String::from("<link rel=\"icon\" type=\"image/png\" href=\"favicon.png\">\n");
            favicon_applied = true;
        }
    }

    let escaped_title = escape_html(game_title);
    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{escaped_title}</title>\n{favicon_tag}<style>html,body{{margin:0;height:100%;background:#0e1118;color:#e6edf7;font-family:sans-serif;display:flex;align-items:center;justify-content:center}}canvas{{width:100%;height:100%;max-width:{win_w}px;max-height:{win_h}px;display:block;background:#000}}</style>\n</head>\n<body>\n<canvas id=\"flopr-canvas\" width=\"{win_w}\" height=\"{win_h}\"></canvas>\n<script type=\"module\" src=\"wasm_loader.js\"></script>\n</body>\n</html>\n"
    );
    let loader_js = "async function bootFloprWasm() {\n  const resp = await fetch('game.fpk');\n  if (!resp.ok) throw new Error('Failed to load game.fpk');\n  const packBytes = new Uint8Array(await resp.arrayBuffer());\n  window.FLOPR_PACK_BYTES = packBytes;\n  const wasmMod = await import('./flopr_player.js');\n  await wasmMod.default();\n}\nbootFloprWasm().catch((err) => console.error(err));\n";
    let readme = "Flopr WASM Web Bundle\nServe this folder over HTTP (e.g. `python -m http.server`) — browsers block ES module + fetch('game.fpk') over file://.\n\nIf `flopr_player.js` / `flopr_player_bg.wasm` are missing:\n1. rustup target add wasm32-unknown-unknown\n2. cargo install wasm-bindgen-cli --version 0.2.130\n3. cargo build -p flopr_player --lib --target wasm32-unknown-unknown --release\n4. wasm-bindgen target/wasm32-unknown-unknown/release/flopr_player.wasm --out-dir <export_dir> --target web\n";

    let html_path = out_dir.join("index.html");
    let js_path = out_dir.join("wasm_loader.js");
    let readme_path = out_dir.join("README_WASM.txt");
    fs::write(&html_path, html).map_err(|e| e.to_string())?;
    fs::write(&js_path, loader_js).map_err(|e| e.to_string())?;
    fs::write(&readme_path, readme).map_err(|e| e.to_string())?;

    let (player_bundled, bundle_note) = bundle_wasm_player(out_dir);

    Ok(json!({
        "target": "wasm",
        "status": if player_bundled { "standalone" } else { "data_only" },
        "exported_dir": out_dir.display().to_string(),
        "files_copied": files_packed,
        "packed": true,
        "pack_file": pack_path.display().to_string(),
        "pack_bytes": pack_bytes,
        "html_file": html_path.display().to_string(),
        "loader_file": js_path.display().to_string(),
        "readme_file": readme_path.display().to_string(),
        "favicon_applied": favicon_applied,
        "player_bundled": player_bundled,
        "player_message": bundle_note,
    }))
}

fn bundle_wasm_player(out_dir: &Path) -> (bool, String) {
    if let Some((js_src, wasm_src)) = find_prebuilt_wasm_pair() {
        let js_dst = out_dir.join("flopr_player.js");
        let wasm_dst = out_dir.join("flopr_player_bg.wasm");
        if fs::copy(&js_src, &js_dst).is_ok() && fs::copy(&wasm_src, &wasm_dst).is_ok() {
            return (
                true,
                String::from("Bundled prebuilt flopr_player.js + flopr_player_bg.wasm"),
            );
        }
    }

    // A unit test must not start a nested Cargo build or use the network.
    if cfg!(test) {
        return (
            false,
            String::from("No prebuilt WASM Player; automatic build disabled for unit tests"),
        );
    }

    let Some(ws) = find_workspace_root() else {
        return (
            false,
            String::from(
                "flopr_player.js / flopr_player_bg.wasm unavailable next to Flopr executable",
            ),
        );
    };

    let has_wasm_bindgen = crate::hidden_command("wasm-bindgen")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_wasm_bindgen {
        return (
            false,
            String::from("wasm-bindgen CLI not found on PATH (see README_WASM.txt)"),
        );
    }

    let wasm_bin = ws.join("target/wasm32-unknown-unknown/release/flopr_player.wasm");
    if !wasm_bin.is_file() {
        let build = crate::hidden_command("cargo")
            .current_dir(&ws)
            .args([
                "build",
                "-p",
                "flopr_player",
                "--lib",
                "--target",
                "wasm32-unknown-unknown",
                "--release",
            ])
            .output();
        match build {
            Ok(out) if out.status.success() => {}
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                return (
                    false,
                    format!(
                        "WASM cargo build failed: {}",
                        err.lines().last().unwrap_or("unknown error")
                    ),
                );
            }
            Err(e) => return (false, format!("Cannot run cargo build for WASM: {e}")),
        }
    }

    if !wasm_bin.is_file() {
        return (false, String::from("flopr_player.wasm not produced"));
    }

    let bind = crate::hidden_command("wasm-bindgen")
        .arg(&wasm_bin)
        .arg("--out-dir")
        .arg(out_dir)
        .arg("--target")
        .arg("web")
        .output();
    match bind {
        Ok(out) if out.status.success()
            && out_dir.join("flopr_player.js").is_file()
            && out_dir.join("flopr_player_bg.wasm").is_file() =>
        {
            (
                true,
                String::from("Built flopr_player.js + flopr_player_bg.wasm via wasm-bindgen"),
            )
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            (
                false,
                format!(
                    "wasm-bindgen failed: {}",
                    err.lines().last().unwrap_or("unknown error")
                ),
            )
        }
        Err(e) => (false, format!("Cannot spawn wasm-bindgen: {e}")),
    }
}

fn find_prebuilt_wasm_pair() -> Option<(PathBuf, PathBuf)> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.to_path_buf());
        dirs.push(dir.join("wasm"));
    }
    if let Some(ws) = find_workspace_root() {
        dirs.push(ws.join("target/wasm-pkg"));
    }
    for dir in dirs {
        let js = dir.join("flopr_player.js");
        let wasm = dir.join("flopr_player_bg.wasm");
        if js.is_file() && wasm.is_file() {
            return Some((js, wasm));
        }
    }
    None
}

fn find_workspace_root() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("crates/flopr_player/Cargo.toml").is_file()
    {
        return Some(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(Path::to_path_buf);
        while let Some(dir) = cur {
            if dir.join("crates/flopr_player/Cargo.toml").is_file() {
                return Some(dir);
            }
            cur = dir.parent().map(Path::to_path_buf);
        }
    }
    if let Some(ws) = std::env::var_os("FLOPR_WORKSPACE") {
        let p = PathBuf::from(ws);
        if p.join("crates/flopr_player/Cargo.toml").is_file() {
            return Some(p);
        }
    }
    #[cfg(debug_assertions)]
    {
        let manifest_ws = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        if manifest_ws.join("crates/flopr_player/Cargo.toml").is_file() {
            return Some(manifest_ws);
        }
    }
    None
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
