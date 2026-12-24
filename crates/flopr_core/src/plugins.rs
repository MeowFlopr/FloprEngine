//! Project-local, opt-in content extensions. Discovery never evaluates scripts or loads native code.
//!
//! Each `plugins/<id>/plugin.ron` contributes named prefabs and Rhai modules. Selection
//! lives outside packages, in `plugins/enabled.ron`, so copying a package cannot enable it.
//! Resolve an extension against a fresh registry before inserting it into a scene.
//! This is an authoring catalogue, not a sandbox for running untrusted game content.

use crate::AssetPack;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

pub const PLUGIN_API_VERSION: u32 = 1;
const ENABLED: &str = "plugins/enabled.ron";
const MAX_DESCRIPTOR_BYTES: u64 = 256 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    api_version: u32,
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dependencies: Vec<String>,
    #[serde(default, deserialize_with = "unique_exports")]
    prefabs: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "unique_exports")]
    modules: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Explicit project choice. A missing dependency can still prevent activation.
    pub enabled: bool,
    pub active: bool,
    pub dependencies: Vec<String>,
    /// Project-relative paths. Only active contributions are available through the resolver.
    pub prefabs: BTreeMap<String, String>,
    pub modules: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PluginRegistry {
    /// Valid manifests ordered by ID, including disabled packages.
    pub plugins: Vec<PluginInfo>,
    /// Active plugin IDs, dependencies first.
    pub load_order: Vec<String>,
    pub diagnostics: Vec<String>,
}

impl PluginRegistry {
    fn active_plugin(&self, id: &str) -> Result<&PluginInfo, String> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Unknown plugin '{id}'"))?;
        if !plugin.active {
            return Err(format!("Plugin '{id}' is not active"));
        }
        Ok(plugin)
    }

    /// Pass the result to `EngineWorld::spawn_prefab` on explicit user action.
    pub fn prefab_path(&self, id: &str, key: &str) -> Result<&str, String> {
        self.active_plugin(id)?
            .prefabs
            .get(key)
            .map(String::as_str)
            .ok_or_else(|| format!("Plugin '{id}' does not export prefab '{key}'"))
    }

    /// Path for an explicit Rhai import; discovery never evaluates the module.
    pub fn module_path(&self, id: &str, key: &str) -> Result<&str, String> {
        self.active_plugin(id)?
            .modules
            .get(key)
            .map(String::as_str)
            .ok_or_else(|| format!("Plugin '{id}' does not export module '{key}'"))
    }
}

fn unique_exports<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    use serde::de::{Error, MapAccess, Visitor};
    struct Exports;
    impl<'de> Visitor<'de> for Exports {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of unique export names to paths")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut exports = BTreeMap::new();
            while let Some((key, path)) = map.next_entry::<String, String>()? {
                if key.is_empty() || key.trim() != key || key.chars().any(char::is_control) {
                    return Err(A::Error::custom("invalid export name"));
                }
                if exports.insert(key, path).is_some() {
                    return Err(A::Error::custom("duplicate export name"));
                }
            }
            Ok(exports)
        }
    }
    d.deserialize_map(Exports)
}

fn valid_id(id: &str) -> bool {
    id.len() <= 64
        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

fn unlinked_metadata(path: &Path) -> io::Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if crate::pack::linked(&meta) {
        return Err(io::Error::other(
            "linked files and directories are not allowed in plugins",
        ));
    }
    Ok(meta)
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Disk(&'a Path),
    Packed(&'a AssetPack),
}

impl Source<'_> {
    fn descriptor(self, key: &str) -> io::Result<String> {
        let mut raw = String::new();
        match self {
            Self::Disk(root) => {
                let path = root.join(key);
                if !unlinked_metadata(&path)?.is_file() {
                    return Err(io::Error::other("expected a regular file"));
                }
                File::open(path)?
                    .take(MAX_DESCRIPTOR_BYTES + 1)
                    .read_to_string(&mut raw)?;
            }
            Self::Packed(pack) => {
                let bytes = pack.read_bytes(key).ok_or(io::ErrorKind::NotFound)?;
                bytes
                    .take(MAX_DESCRIPTOR_BYTES + 1)
                    .read_to_string(&mut raw)?;
            }
        }
        if raw.len() as u64 > MAX_DESCRIPTOR_BYTES {
            return Err(io::Error::other("descriptor exceeds 256 KiB"));
        }
        if raw.starts_with('\u{feff}') {
            raw.remove(0);
        }
        Ok(raw)
    }

    fn check_asset(self, key: &str) -> io::Result<()> {
        match self {
            Self::Packed(pack) if pack.contains(key) => Ok(()),
            Self::Packed(_) => Err(io::Error::other("file missing from pack")),
            Self::Disk(root) => {
                let mut path = root.to_owned();
                let mut parts = key.split('/').peekable();
                while let Some(part) = parts.next() {
                    path.push(part);
                    let meta = unlinked_metadata(&path)?;
                    if (parts.peek().is_some() && !meta.is_dir())
                        || (parts.peek().is_none() && !meta.is_file())
                    {
                        return Err(io::Error::other("invalid file path"));
                    }
                }
                Ok(())
            }
        }
    }
}

fn selection(source: Source<'_>) -> Result<BTreeSet<String>, String> {
    let raw = match source.descriptor(ENABLED) {
        Ok(value) => value,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(format!("{ENABLED}: {e}")),
    };
    let ids = ron::from_str::<BTreeSet<String>>(&raw).map_err(|e| format!("{ENABLED}: {e}"))?;
    if let Some(id) = ids.iter().find(|id| !valid_id(id)) {
        return Err(format!("{ENABLED}: invalid plugin ID '{id}'"));
    }
    Ok(ids)
}

fn resolve_exports(
    source: Source<'_>,
    id: &str,
    exports: &mut BTreeMap<String, String>,
    suffix: &str,
) -> Result<(), String> {
    for (name, value) in exports.iter_mut() {
        if !value.ends_with(suffix)
            || value.contains([':', '\\'])
            || value.chars().any(char::is_control)
            || value
                .split('/')
                .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
            || crate::project_asset_key(value).as_deref() != Some(value.as_str())
        {
            return Err(format!("invalid local {suffix} export '{name}': {value}"));
        }
        *value = format!("plugins/{id}/{value}");
        source
            .check_asset(value)
            .map_err(|e| format!("{name} ({value}): {e}"))?;
    }
    Ok(())
}

fn inspect(source: Source<'_>, id: &str, enabled: bool) -> Result<PluginInfo, String> {
    if !valid_id(id) {
        return Err("invalid folder ID; expected [a-z][a-z0-9_-]{0,63}".into());
    }
    let raw = source
        .descriptor(&format!("plugins/{id}/plugin.ron"))
        .map_err(|e| format!("plugin.ron: {e}"))?;
    let mut m: Manifest = ron::from_str(&raw).map_err(|e| format!("plugin.ron: {e}"))?;
    if m.api_version != PLUGIN_API_VERSION {
        return Err(format!(
            "unsupported API version {} (expected {PLUGIN_API_VERSION})",
            m.api_version
        ));
    }
    if m.id != id {
        return Err(format!(
            "manifest ID '{}' must match the directory name",
            m.id
        ));
    }
    m.dependencies.sort();
    m.dependencies.dedup();
    if let Some(dep) = m.dependencies.iter().find(|s| !valid_id(s)) {
        return Err(format!("invalid dependency ID '{dep}'"));
    }
    resolve_exports(source, id, &mut m.prefabs, ".ron")?;
    resolve_exports(source, id, &mut m.modules, ".rhai")?;
    Ok(PluginInfo {
        id: m.id,
        name: if m.name.trim().is_empty() {
            id.into()
        } else {
            m.name
        },
        version: m.version,
        description: m.description,
        enabled,
        active: false,
        dependencies: m.dependencies,
        prefabs: m.prefabs,
        modules: m.modules,
    })
}

fn populate(
    source: Source<'_>,
    mut ids: BTreeSet<String>,
    mut registry: PluginRegistry,
) -> PluginRegistry {
    let enabled = selection(source).unwrap_or_else(|e| {
        registry.diagnostics.push(e);
        BTreeSet::new()
    });
    if let Source::Packed(pack) = source {
        // Only active packages ship; avoid sorting all of a game's asset paths.
        ids.extend(
            enabled
                .iter()
                .filter(|id| pack.contains(&format!("plugins/{id}/plugin.ron")))
                .cloned(),
        );
    }
    for id in enabled.difference(&ids) {
        registry
            .diagnostics
            .push(format!("Enabled plugin '{id}' is not installed"));
    }
    for id in ids {
        match inspect(source, &id, enabled.contains(&id)) {
            Ok(plugin) => registry.plugins.push(plugin),
            Err(e) => registry.diagnostics.push(format!("{id}: {e}")),
        }
    }
    resolve(&mut registry);
    registry.diagnostics.sort();
    registry
}

/// Kahn's algorithm keeps independent plugins usable even if another chain is invalid.
fn resolve(registry: &mut PluginRegistry) {
    let plugins = &mut registry.plugins;
    let indices: BTreeMap<_, _> = plugins
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let mut dependents = vec![Vec::new(); plugins.len()];
    let mut needed = Vec::with_capacity(plugins.len());
    let mut ready = BTreeSet::new();
    let mut blocked = BTreeSet::new();
    for (i, p) in plugins.iter().enumerate() {
        needed.push(p.dependencies.len());
        if !p.enabled {
            continue;
        }
        if p.dependencies.is_empty() {
            ready.insert(i);
        }
        for dep in &p.dependencies {
            let reason = match indices.get(dep.as_str()) {
                Some(&j) if plugins[j].enabled => {
                    dependents[j].push(i);
                    continue;
                }
                Some(_) => "disabled",
                None => "missing or invalid",
            };
            blocked.insert(i);
            registry
                .diagnostics
                .push(format!("{}: {reason} dependency '{dep}'", p.id));
        }
    }
    while let Some(i) = ready.pop_first() {
        plugins[i].active = true;
        registry.load_order.push(plugins[i].id.clone());
        for &j in &dependents[i] {
            needed[j] -= 1;
            if needed[j] == 0 {
                ready.insert(j);
            }
        }
    }
    while let Some(i) = blocked.pop_first() {
        // Mark exhausted dependencies so a cycle with a missing input cannot loop here.
        if needed[i] == 0 {
            continue;
        }
        needed[i] = 0;
        for &j in &dependents[i] {
            if needed[j] != 0 && blocked.insert(j) {
                registry
                    .diagnostics
                    .push(format!("{}: blocked by '{}'", plugins[j].id, plugins[i].id));
            }
        }
    }
    for (p, n) in plugins.iter().zip(needed) {
        if p.enabled && !p.active && n != 0 {
            registry
                .diagnostics
                .push(format!("{}: dependency cycle or depends on a cycle", p.id));
        }
    }
}

/// Scan one level under the project's plugins directory, without modifying the project.
pub fn discover_plugins(root: &Path) -> PluginRegistry {
    let mut registry = PluginRegistry::default();
    let folder = root.join("plugins");
    let entries = match unlinked_metadata(&folder).and_then(|_| fs::read_dir(&folder)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return registry,
        Err(e) => {
            registry.diagnostics.push(format!("plugins: {e}"));
            return registry;
        }
    };
    let mut ids = BTreeSet::new();
    for entry in entries {
        let result = entry.and_then(|entry| {
            let name = entry.file_name();
            let id = name.to_string_lossy();
            let meta = unlinked_metadata(&entry.path())
                .map_err(|e| io::Error::other(format!("{id}: {e}")))?;
            if meta.is_dir() {
                ids.insert(id.into_owned());
            }
            Ok(())
        });
        if let Err(e) = result {
            registry.diagnostics.push(format!("plugins: {e}"));
        }
    }
    populate(Source::Disk(root), ids, registry)
}

/// Packed games use the exact same manifest and activation rules, without disk fallback.
pub fn discover_packed_plugins(pack: &AssetPack) -> PluginRegistry {
    populate(
        Source::Packed(pack),
        BTreeSet::new(),
        PluginRegistry::default(),
    )
}

/// Change only the project selection. Dependencies require their own explicit opt-in.
/// Broken selection files are never silently overwritten; obsolete IDs can be removed.
pub fn set_plugin_enabled(root: &Path, id: &str, enabled: bool) -> Result<PluginRegistry, String> {
    if !valid_id(id) {
        return Err(format!("Invalid plugin ID '{id}'"));
    }
    let folder = root.join("plugins");
    unlinked_metadata(&folder).map_err(|e| format!("plugins: {e}"))?;
    if enabled && !discover_plugins(root).plugins.iter().any(|p| p.id == id) {
        return Err(format!("Unknown or invalid plugin '{id}'"));
    }

    // One writer across the editor and MCP: acquire the temp name before reading
    // the selection so overlapping toggles cannot silently erase each other's IDs.
    let tmp = folder.join(".flopr-enabled.tmp");
    let mut file =
        File::create_new(&tmp).map_err(|e| format!("plugins/.flopr-enabled.tmp: {e}"))?;
    let result = (|| -> Result<bool, String> {
        let mut ids = selection(Source::Disk(root))?;
        let changed = if enabled {
            ids.insert(id.into())
        } else {
            ids.remove(id)
        };
        if !changed {
            return Ok(false);
        }
        let mut raw = ron::to_string(&ids).map_err(|e| e.to_string())?;
        raw.push('\n');
        if raw.len() as u64 > MAX_DESCRIPTOR_BYTES {
            return Err(format!("{ENABLED}: selection exceeds 256 KiB"));
        }
        file.write_all(raw.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("{ENABLED}: {e}"))?;
        drop(file);
        fs::rename(&tmp, root.join(ENABLED)).map_err(|e| format!("{ENABLED}: {e}"))?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = fs::remove_file(tmp);
    }
    result?;
    Ok(discover_plugins(root))
}

#[cfg(test)]
mod tests;
