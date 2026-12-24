use flopr_core::plugins::{PluginRegistry, discover_packed_plugins, discover_plugins};
use flopr_core::{AssetPack, normalize_rel_path};
use rhai::{Engine, EvalAltResult, Module, ModuleResolver, Position, Scope, Shared};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use std::time::{Duration, SystemTime};

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
pub(crate) struct Instant;

#[cfg(target_arch = "wasm32")]
impl Instant {
    fn now() -> Self {
        Self
    }

    fn duration_since(&self, _earlier: Self) -> Duration {
        Duration::ZERO
    }
}

pub(crate) struct CachedModule {
    pub module: Shared<Module>,
    pub modified: Option<SystemTime>,
    pub last_checked: Instant,
    pub from_pack: bool,
}

#[derive(Default)]
pub(crate) struct ModuleSourceContext {
    pub project_root: Option<PathBuf>,
    pub asset_pack: Option<Arc<AssetPack>>,
    pub cache: HashMap<String, CachedModule>,
    plugin_registry: Option<(Instant, PluginRegistry)>,
}

impl ModuleSourceContext {
    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.plugin_registry = None;
    }

    pub fn set_sources(&mut self, root: &Option<PathBuf>, pack: &Option<Arc<AssetPack>>) {
        let same_pack = match (self.asset_pack.as_ref(), pack.as_ref()) {
            (Some(current), Some(next)) => Arc::ptr_eq(current, next),
            (None, None) => true,
            _ => false,
        };
        if &self.project_root != root || !same_pack {
            self.clear_cache();
            self.project_root.clone_from(root);
            self.asset_pack.clone_from(pack);
        }
    }

    fn plugin_source(&mut self, id: &str, key: &str) -> Option<(String, bool, Option<PathBuf>)> {
        let now = Instant::now();
        let packed = self.asset_pack.is_some();
        let outdated = self.plugin_registry.as_ref().is_none_or(|(checked, _)| {
            !packed && now.duration_since(*checked) >= Duration::from_millis(500)
        });
        if outdated {
            let registry = match (&self.asset_pack, &self.project_root) {
                (Some(pack), _) => discover_packed_plugins(pack),
                (None, Some(root)) => discover_plugins(root),
                (None, None) => return None,
            };
            self.plugin_registry = Some((now, registry));
        }
        let rel = self.plugin_registry.as_ref()?.1.module_path(id, key).ok()?;
        let disk_path = if packed {
            None
        } else {
            Some(self.project_root.as_ref()?.join(rel))
        };
        Some((rel.to_owned(), packed, disk_path))
    }
}

pub(crate) struct ProjectModuleResolver {
    pub ctx: Arc<Mutex<ModuleSourceContext>>,
}

impl ProjectModuleResolver {
    pub fn new(ctx: Arc<Mutex<ModuleSourceContext>>) -> Self {
        Self { ctx }
    }

    fn resolve_source_meta(&self, rel: &str) -> Option<(String, bool, Option<PathBuf>)> {
        if let Some(address) = rel.strip_prefix("plugin:") {
            let (id, key) = address.split_once('/')?;
            return self.ctx.lock().unwrap().plugin_source(id, key);
        }
        let norm = normalize_rel_path(rel);
        // Plugin modules are resolved only through their enabled, declared aliases.
        if norm.split('/').next().is_some_and(|first| {
            first
                .trim_end_matches([' ', '.'])
                .eq_ignore_ascii_case("plugins")
        }) {
            return None;
        }
        if norm.is_empty()
            || norm.contains([':', '\0'])
            || norm
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return None;
        }
        let mut candidates = Vec::with_capacity(4);
        candidates.push(norm.clone());
        if !norm.ends_with(".rhai") {
            candidates.push(format!("{norm}.rhai"));
        }
        if !norm.starts_with("scripts/") {
            candidates.push(format!("scripts/{norm}"));
            if !norm.ends_with(".rhai") {
                candidates.push(format!("scripts/{norm}.rhai"));
            }
        }

        let (project_root, asset_pack) = {
            let guard = self.ctx.lock().unwrap();
            (guard.project_root.clone(), guard.asset_pack.clone())
        };

        if let Some(pack) = asset_pack {
            for cand in &candidates {
                if pack.read_bytes(cand).is_some() {
                    return Some((cand.clone(), true, None));
                }
            }
        }
        if let Some(root) = project_root {
            for cand in &candidates {
                let full = root.join(cand);
                if full.is_file() {
                    return Some((cand.clone(), false, Some(full)));
                }
            }
        }
        None
    }

    fn read_resolved_source(
        &self,
        key: &str,
        from_pack: bool,
        disk_path: Option<&PathBuf>,
    ) -> Option<String> {
        if from_pack {
            let pack = self.ctx.lock().unwrap().asset_pack.clone()?;
            return pack.read_string(key);
        }
        let path = disk_path?;
        fs::read_to_string(path).ok()
    }
}

impl ModuleResolver for ProjectModuleResolver {
    fn resolve(
        &self,
        engine: &Engine,
        _source: Option<&str>,
        path: &str,
        pos: Position,
    ) -> Result<Shared<Module>, Box<EvalAltResult>> {
        let Some((cache_key, from_pack, disk_path)) = self.resolve_source_meta(path) else {
            return Err(Box::new(EvalAltResult::ErrorModuleNotFound(
                path.to_string(),
                pos,
            )));
        };

        let now = Instant::now();
        {
            let mut guard = self.ctx.lock().unwrap();
            if let Some(entry) = guard.cache.get_mut(&cache_key) {
                if from_pack && entry.from_pack {
                    return Ok(Shared::clone(&entry.module));
                }
                if !from_pack && !entry.from_pack {
                    if now.duration_since(entry.last_checked) < Duration::from_millis(500) {
                        return Ok(Shared::clone(&entry.module));
                    }
                    let modified = disk_path
                        .as_ref()
                        .and_then(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
                    entry.last_checked = now;
                    if entry.modified == modified {
                        return Ok(Shared::clone(&entry.module));
                    }
                }
            }
        }

        let Some(src) = self.read_resolved_source(&cache_key, from_pack, disk_path.as_ref()) else {
            return Err(Box::new(EvalAltResult::ErrorModuleNotFound(
                path.to_string(),
                pos,
            )));
        };
        let modified = if from_pack {
            None
        } else {
            disk_path
                .as_ref()
                .and_then(|p| fs::metadata(p).and_then(|m| m.modified()).ok())
        };
        let ast = engine.compile(&src).map_err(|err| {
            Box::new(EvalAltResult::ErrorInModule(
                path.to_string(),
                Box::new(EvalAltResult::ErrorParsing(*err.0, err.1)),
                pos,
            ))
        })?;
        let module = Shared::new(Module::eval_ast_as_new(Scope::new(), &ast, engine)?);
        let mut guard = self.ctx.lock().unwrap();
        guard.cache.insert(
            cache_key,
            CachedModule {
                module: Shared::clone(&module),
                modified,
                last_checked: now,
                from_pack,
            },
        );
        Ok(module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::EngineWorld;
    use flopr_core::plugins::set_plugin_enabled;

    const IMPORT: &str =
        r#"import "plugin:marker_tools/labels" as labels; labels::waypoint_label(3)"#;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap();
            let root = std::env::temp_dir().join(format!(
                "flopr_plugin_import_{}_{}",
                std::process::id(),
                stamp.as_nanos()
            ));
            let plugin = root.join("plugins/marker_tools");
            fs::create_dir_all(&plugin).unwrap();
            for (file, contents) in [
                (
                    "plugin.ron",
                    include_str!("../../../examples/project-plugins/marker_tools/plugin.ron"),
                ),
                (
                    "labels.rhai",
                    include_str!("../../../examples/project-plugins/marker_tools/labels.rhai"),
                ),
                (
                    "waypoint.ron",
                    include_str!("../../../examples/project-plugins/marker_tools/waypoint.ron"),
                ),
            ] {
                fs::write(plugin.join(file), contents).unwrap();
            }
            Self(root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn project_plugin_import_and_prefab_work_in_loose_and_packed_projects() {
        let project = Fixture::new();
        let other = Fixture::new();
        let ctx = Arc::new(Mutex::new(ModuleSourceContext::default()));
        let mut engine = Engine::new();
        engine.set_module_resolver(ProjectModuleResolver::new(Arc::clone(&ctx)));
        ctx.lock()
            .unwrap()
            .set_sources(&Some(project.0.clone()), &None);

        assert!(engine.eval::<String>(IMPORT).is_err());
        let registry = set_plugin_enabled(&project.0, "marker_tools", true).unwrap();
        let prefab = registry.prefab_path("marker_tools", "waypoint").unwrap();
        ctx.lock().unwrap().clear_cache();
        assert_eq!(engine.eval::<String>(IMPORT).unwrap(), "Waypoint 3");
        assert!(
            engine
                .eval::<()>(r#"import "plugins/marker_tools/labels.rhai" as labels;"#)
                .is_err()
        );

        let path = project.0.join("game.fpk");
        AssetPack::pack_project_dir(&project.0, &path).unwrap();
        let pack = Arc::new(AssetPack::from_file(&path).unwrap());
        ctx.lock()
            .unwrap()
            .set_sources(&Some(other.0.clone()), &Some(Arc::clone(&pack)));
        assert_eq!(engine.eval::<String>(IMPORT).unwrap(), "Waypoint 3");

        let mut world = EngineWorld::new();
        world.asset_pack = Some(pack);
        let id = world
            .spawn_prefab(prefab, Some([17.0, 0.0, 0.0]), None)
            .unwrap();
        let data = world.get_entity_data(id).unwrap();
        assert_eq!(data.transform.position, [17.0, 0.0, 0.0]);
        assert_eq!(data.name, "Waypoint");
        assert!(data.sprite.is_some());

        ctx.lock()
            .unwrap()
            .set_sources(&Some(other.0.clone()), &None);
        assert!(engine.eval::<String>(IMPORT).is_err());

        set_plugin_enabled(&project.0, "marker_tools", false).unwrap();
        ctx.lock()
            .unwrap()
            .set_sources(&Some(project.0.clone()), &None);
        assert!(engine.eval::<String>(IMPORT).is_err());
    }
}
