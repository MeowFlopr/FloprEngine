use super::{CoreResult, discover_referenced_asset_paths, invalid, normalize_rel_path};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

/// Normalize local asset references, resolving relative glTF links within the project.
pub fn project_asset_key(rel: &str) -> Option<String> {
    let path = normalize_rel_path(rel);
    if path.starts_with('/') || path.contains([':', '\0']) {
        return None;
    }
    if !path.contains('/') {
        return (!matches!(path.as_str(), "" | "." | "..")).then_some(path);
    }
    let mut parts = Vec::new();
    for piece in path.split('/') {
        match piece {
            "" | "." => (),
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

pub(crate) fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn collect(root: &Path, dir: &Path, files: &mut BTreeSet<String>) -> CoreResult<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let meta = fs::symlink_metadata(&path)?;
        if linked(&meta) {
            return Err(invalid(format!(
                "Export cannot follow a linked file or directory: {}",
                path.display()
            )));
        }
        if meta.is_dir() {
            collect(root, &path, files)?;
        } else if meta.is_file() {
            let raw = path
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| {
                    invalid(format!(
                        "Asset path must be project-relative UTF-8: {}",
                        path.display()
                    ))
                })?;
            let key = project_asset_key(raw)
                .ok_or_else(|| invalid(format!("Invalid export path: {raw}")))?;
            if !files.insert(key) {
                return Err(invalid(format!("Duplicate export path: {raw}")));
            }
        }
    }
    Ok(())
}

#[derive(Deserialize, Default)]
struct Dependencies {
    #[serde(default)]
    buffers: Vec<Uri>,
    #[serde(default)]
    images: Vec<Uri>,
}

#[derive(Deserialize)]
struct Uri {
    uri: Option<String>,
}

fn read_model_json(path: &Path) -> CoreResult<Dependencies> {
    let mut file = BufReader::new(File::open(path)?);
    let doc = if file.fill_buf()?.starts_with(b"glTF") {
        let mut header = [0; 20];
        file.read_exact(&mut header)?;
        let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let total = u32::from_le_bytes(header[8..12].try_into().unwrap()) as u64;
        let size = u32::from_le_bytes(header[12..16].try_into().unwrap()) as u64;
        if version != 2
            || &header[16..] != b"JSON"
            || total > file.get_ref().metadata()?.len()
            || 20 + size > total
        {
            return Err(invalid("Invalid or truncated GLB header"));
        }
        serde_json::from_reader(file.take(size))
    } else {
        serde_json::from_reader(file)
    };
    doc.map_err(|e| invalid(format!("Invalid glTF JSON: {e}")))
}

/// Inspect the JSON descriptor only; never load the binary geometry or external files.
pub fn gltf_project_dependencies(root: &Path, rel: &str) -> CoreResult<Vec<String>> {
    let rel = project_asset_key(rel).ok_or_else(|| invalid(format!("Non-local model: {rel}")))?;
    let path = root.join(&rel);
    let doc = read_model_json(&path).map_err(|e| invalid(format!("{rel}: {e}")))?;
    let parent = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut paths = BTreeSet::new();
    for uri in doc
        .buffers
        .into_iter()
        .chain(doc.images)
        .filter_map(|u| u.uri)
    {
        if uri.starts_with("data:") {
            continue;
        }
        let reference = if parent.is_empty() {
            uri.clone()
        } else {
            format!("{parent}/{uri}")
        };
        if uri.starts_with(['/', '\\']) || uri.is_empty() {
            return Err(invalid(format!("{rel}: non-local glTF resource '{uri}'")));
        }
        let name = project_asset_key(&reference)
            .ok_or_else(|| invalid(format!("{rel}: non-local glTF resource '{uri}'")))?;
        paths.insert(name);
    }
    Ok(paths.into_iter().collect())
}

fn check_file(root: &Path, rel: &str) -> CoreResult<bool> {
    let file = root.join(rel);
    if !file.is_file() {
        return Ok(false);
    }
    if !file.canonicalize()?.starts_with(root) {
        return Err(invalid(format!("Asset outside project root: {rel}")));
    }
    Ok(true)
}

/// Follow contributions and explicit references to stored instances, never the
/// whole plugins directory. The latter can contain tools unrelated to the game.
pub(super) fn extend_plugin_dependencies(root: &Path, found: &mut BTreeSet<String>, exts: &[&str]) {
    if !root.join("plugins").is_dir() {
        return;
    }
    let Ok(root) = root.canonicalize() else {
        return;
    };
    let registry = crate::plugins::discover_plugins(&root);
    let mut manifests = Vec::new();
    for plugin in registry.plugins.iter().filter(|p| p.active) {
        manifests.push(format!("plugins/{}/plugin.ron", plugin.id));
        found.extend(
            plugin
                .prefabs
                .values()
                .chain(plugin.modules.values())
                .cloned(),
        );
    }

    // Some serialized instances still use resources from a disabled plugin.
    // Avoid following links outside the project or re-scanning cyclic imports.
    let mut pending: Vec<_> = found.iter().cloned().collect();
    let mut visited = BTreeSet::new();
    while let Some(rel) = pending.pop() {
        let Some(key) = project_asset_key(&rel) else {
            continue;
        };
        if !key.starts_with("plugins/")
            || !Path::new(&key).extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("ron") || ext.eq_ignore_ascii_case("rhai")
            })
            || !visited.insert(key.clone())
            || !check_file(&root, &key).unwrap_or(false)
        {
            continue;
        }
        let Ok(raw) = fs::read_to_string(root.join(key)) else {
            continue;
        };
        let mut refs = BTreeSet::new();
        super::extract_quoted_asset_paths(&raw, exts, &mut refs);
        for dep in refs {
            if found.insert(dep.clone()) {
                pending.push(dep);
            }
        }
    }

    // Manifest paths are plugin-relative, unlike references in RON and Rhai.
    if !manifests.is_empty() {
        found.insert(String::from("plugins/enabled.ron"));
        found.extend(manifests);
    }
}

/// Collect source paths once for packed and loose exports, in stable order.
pub fn project_export_files(root: &Path) -> CoreResult<BTreeSet<String>> {
    let root = root.canonicalize()?;
    let mut files = BTreeSet::new();
    if check_file(&root, "project.ron")? {
        files.insert(String::from("project.ron"));
    }
    for sub in ["scenes", "scripts", "prefabs", "assets", "data"] {
        let dir = root.join(sub);
        if dir.is_dir() {
            if linked(&fs::symlink_metadata(&dir)?) {
                return Err(invalid(format!(
                    "Export cannot follow linked directory: {sub}"
                )));
            }
            collect(&root, &dir, &mut files)?;
        }
    }
    for rel in discover_referenced_asset_paths(&root) {
        if rel.starts_with("rt:") || rel.starts_with("builtin:") {
            continue;
        }
        let Some(key) = project_asset_key(&rel) else {
            continue;
        };
        if !files.contains(&key) && check_file(&root, &key)? {
            files.insert(key);
        }
    }
    let mut extra = BTreeSet::new();
    for model in &files {
        if !Path::new(model)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"))
        {
            continue;
        }
        for rel in gltf_project_dependencies(&root, model)? {
            if files.contains(&rel) {
                continue;
            }
            if !check_file(&root, &rel)? {
                return Err(invalid(format!("{model}: missing glTF dependency '{rel}'")));
            }
            extra.insert(rel);
        }
    }
    files.extend(extra);
    Ok(files)
}
