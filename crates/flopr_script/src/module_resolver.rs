use flopr_core::{AssetPack, normalize_rel_path};
use rhai::{Engine, EvalAltResult, Module, ModuleResolver, Position, Scope, Shared};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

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
}

impl ModuleSourceContext {
    pub fn clear_cache(&mut self) {
        self.cache.clear();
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
        let norm = normalize_rel_path(rel);
        if norm.is_empty()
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
