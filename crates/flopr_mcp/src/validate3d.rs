use crate::{EngineWorld, EntityData, SceneData, asset_exists_in_world};
use flopr_core::{Material3D, MeshKind, gltf_project_dependencies, project_asset_key};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(super) fn texture_exists(world: &EngineWorld, path: &str) -> bool {
    if let Some(key) = path.trim().strip_prefix("rt:") {
        return !key.trim().is_empty();
    }
    asset_exists_in_world(world, path)
}

#[derive(Default)]
pub(super) struct Audit3D {
    files: HashMap<String, Option<u64>>,
    models: HashSet<String>,
}

impl Audit3D {
    pub(super) fn stats(&self) -> Value {
        let (largest, size) = self
            .files
            .iter()
            .filter_map(|(name, size)| size.map(|n| (name.as_str(), n)))
            .max_by_key(|&(path, size)| (size, path))
            .unwrap_or(("", 0));
        json!({
            "unique_models": self.models.len(),
            "unique_files": self.files.values().flatten().count(),
            "missing_files": self.files.values().filter(|v|v.is_none()).count(),
            "source_bytes": self.files.values().flatten().sum::<u64>(),
            "largest_file": largest,
            "largest_file_bytes": size,
        })
    }

    fn file(
        &mut self,
        world: &EngineWorld,
        path: &str,
        owner: &str,
        role: &str,
        errors: &mut Vec<String>,
    ) -> bool {
        let Some(key) = project_asset_key(path) else {
            errors.push(format!(
                "{owner}: {role} must be a project-local path: '{path}'"
            ));
            return false;
        };
        let info = self.files.entry(key.clone()).or_insert_with(|| {
            if let Some(bytes) = world.asset_pack.as_ref().and_then(|p| p.read_bytes(&key)) {
                return Some(bytes.len() as u64);
            }
            let root = world.project_root.as_ref()?;
            let metadata = root.join(&key).metadata().ok()?;
            metadata.is_file().then(|| metadata.len())
        });
        if info.is_none() {
            errors.push(format!("{owner}: missing {role} '{path}'"));
            return false;
        }
        true
    }

    fn texture(
        &mut self,
        world: &EngineWorld,
        path: Option<&str>,
        owner: &str,
        role: &str,
        errors: &mut Vec<String>,
    ) {
        if let Some(p) = path.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(key) = p.strip_prefix("rt:") {
                if key.trim().is_empty() {
                    errors.push(format!("{owner}: empty render target in {role}"));
                }
            } else {
                self.file(world, p, owner, role, errors);
            }
        }
    }

    fn material(
        &mut self,
        world: &EngineWorld,
        m: &Material3D,
        owner: &str,
        errors: &mut Vec<String>,
    ) {
        for (role, path) in [
            ("albedo_texture", &m.albedo_texture),
            ("metallic_roughness_texture", &m.metallic_roughness_texture),
            ("normal_texture", &m.normal_texture),
            ("ao_texture", &m.ao_texture),
            ("emissive_texture", &m.emissive_texture),
        ] {
            self.texture(world, path.as_deref(), owner, role, errors);
        }
        if let Some(shader) = m
            .shader
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("builtin:"))
        {
            self.file(world, shader, owner, "material3d shader", errors);
        }
        for (i, slot) in m.slot_overrides.iter().enumerate() {
            self.material(
                world,
                &slot.material,
                &format!("{owner}.slot_overrides[{i}]"),
                errors,
            );
        }
    }

    pub(super) fn environment(
        &mut self,
        world: &EngineWorld,
        scene: &SceneData,
        owner: &str,
        errors: &mut Vec<String>,
    ) {
        if let Some(p) = scene
            .env3d
            .hdri_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.file(world, p, owner, "env3d hdri_path", errors);
        }
    }

    pub(super) fn entity(
        &mut self,
        world: &EngineWorld,
        ent: &EntityData,
        owner: &str,
        errors: &mut Vec<String>,
    ) {
        if let Some(mesh) = &ent.mesh
            && mesh.kind == MeshKind::Asset
        {
            if let Some(path) = mesh
                .asset_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let key = project_asset_key(path).unwrap_or_else(|| path.to_string());
                let first = self.models.insert(key.clone());
                if self.file(world, path, owner, "mesh asset", errors)
                    && first
                    && world.asset_pack.is_none()
                    && let Some(root) = &world.project_root
                    && Path::new(&key).extension().is_some_and(|e| {
                        e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf")
                    })
                {
                    match gltf_project_dependencies(root, &key) {
                        Ok(paths) => {
                            for p in paths {
                                self.file(
                                    world,
                                    &p,
                                    owner,
                                    &format!("glTF dependency of '{key}'"),
                                    errors,
                                );
                            }
                        }
                        Err(e) => errors.push(format!("{owner}: {e}")),
                    }
                }
            } else {
                errors.push(format!("{owner}: asset mesh needs mesh.asset_path"));
            }
        }
        if let Some(m) = &ent.material3d {
            self.material(world, m, owner, errors);
        }
        if let Some(b) = &ent.billboard3d {
            self.texture(
                world,
                b.texture.as_deref(),
                owner,
                "billboard3d texture",
                errors,
            );
        }
        if let Some(em) = &ent.particles3d {
            self.texture(
                world,
                em.texture.as_deref(),
                owner,
                "particles3d texture",
                errors,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineRuntime;
    use flopr_core::{Billboard3D, Camera, MaterialSlotOverride3D, Mesh3D, ParticleEmitter3D};
    #[test]
    fn missing_3d_files_and_offscreen_only_camera_are_reported() {
        let mut rt = EngineRuntime::new_headless();
        let mut ent = EntityData::new_empty(0, "Monitor");
        ent.camera = Some(Camera {
            render_target: Some("feed".into()),
            ..Default::default()
        });
        ent.mesh = Some(Mesh3D {
            kind: MeshKind::Asset,
            asset_path: Some("missing/monitor.glb".into()),
            ..Default::default()
        });
        ent.material3d = Some(Material3D {
            albedo_texture: Some("rt:feed".into()),
            metallic_roughness_texture: Some("mask.png".into()),
            normal_texture: Some("normal.png".into()),
            ao_texture: Some("ao.png".into()),
            shader: Some("neon.wgsl".into()),
            slot_overrides: vec![MaterialSlotOverride3D {
                material: Material3D {
                    emissive_texture: Some("light.png".into()),
                    shader: Some("builtin:crt".into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        });
        ent.billboard3d = Some(Billboard3D {
            texture: Some("billboard.png".into()),
            ..Default::default()
        });
        ent.particles3d = Some(ParticleEmitter3D {
            texture: Some("spark.png".into()),
            ..Default::default()
        });
        rt.world.spawn_from_data(ent);
        let result = rt.execute_tool("validate_project", &json!({}), None);
        assert!(result.ok, "{:?}", result.error);
        let report = result.result;
        assert_eq!(report["stats"]["assets_3d"]["missing_files"], 8, "{report}");
        let errors = report["errors"].to_string();
        for name in [
            "monitor.glb",
            "mask.png",
            "normal.png",
            "ao.png",
            "neon.wgsl",
            "light.png",
            "billboard.png",
            "spark.png",
        ] {
            assert!(errors.contains(name), "{errors}");
        }
        assert!(!errors.contains("rt:feed") && !errors.contains("builtin:"));
        assert!(
            report["warnings"].to_string().contains("no active Camera"),
            "{report}"
        );
        assert!(texture_exists(&rt.world, "rt:feed"));
        assert!(!texture_exists(&rt.world, "rt: "));
    }
}
