use flopr_core::EngineWorld;
use flopr_mesh::spec::{BoneSpec, MeshMaterialSpec, Model3DSpec, ModelAnimClipSpec, ModelPartSpec};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ModelFragment {
    materials: BTreeMap<String, MeshMaterialSpec>,
    skeleton: Vec<BoneSpec>,
    parts: Vec<ModelPartSpec>,
    animations: BTreeMap<String, ModelAnimClipSpec>,
}

fn check_unique<'a>(
    kind: &str,
    names: impl IntoIterator<Item = &'a str>,
    source: &str,
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!(
                "Duplicate {kind} '{name}' while loading '{source}'"
            ));
        }
    }
    Ok(())
}

fn merge(spec: &mut Model3DSpec, fragment: ModelFragment, source: &str) -> Result<(), String> {
    check_unique(
        "material",
        spec.materials
            .keys()
            .chain(fragment.materials.keys())
            .map(String::as_str),
        source,
    )?;
    check_unique(
        "bone",
        spec.skeleton
            .iter()
            .chain(&fragment.skeleton)
            .map(|bone| bone.name.as_str()),
        source,
    )?;
    check_unique(
        "part",
        spec.parts
            .iter()
            .chain(&fragment.parts)
            .map(|part| part.name.as_str()),
        source,
    )?;
    check_unique(
        "animation",
        spec.animations
            .keys()
            .chain(fragment.animations.keys())
            .map(String::as_str),
        source,
    )?;
    spec.materials.extend(fragment.materials);
    spec.skeleton.extend(fragment.skeleton);
    spec.parts.extend(fragment.parts);
    spec.animations.extend(fragment.animations);
    Ok(())
}

pub(super) fn load(
    world: &EngineWorld,
    args: &Value,
    files: &Value,
    fallback_dir: Option<&Path>,
) -> Result<(Model3DSpec, Vec<PathBuf>, Option<PathBuf>), String> {
    let inline_fields = [
        "spec_ron",
        "character",
        "name",
        "resolution",
        "target_triangles",
        "smooth_iterations",
        "bake_ao",
        "ao_mode",
        "anchor_to_ground",
        "world_coords",
        "palette",
        "materials",
        "skeleton",
        "parts",
        "animations",
    ];
    if let Some(field) = inline_fields
        .iter()
        .find(|field| args.get(**field).is_some())
    {
        return Err(format!(
            "Use either spec_files or '{field}'. Put model fields in the source files."
        ));
    }
    let files = files
        .as_array()
        .filter(|files| !files.is_empty())
        .ok_or("spec_files must be a non-empty array of RON source paths")?;
    let mut source_paths = Vec::with_capacity(files.len());
    let mut read = |file: &Value, standalone_base: Option<&Path>| {
        let file = file
            .as_str()
            .filter(|file| !file.trim().is_empty())
            .ok_or("Each spec_files entry must be a non-empty path")?;
        let path = Path::new(file);
        let (raw, disk_path) = if let Some(root) = &world.project_root {
            let raw = if path.is_absolute() {
                fs::read_to_string(path)
                    .map_err(|error| format!("Could not read model source '{file}': {error}"))?
            } else {
                world
                    .read_project_string(file)
                    .map_err(|error| format!("Could not read model source '{file}': {error}"))?
            };
            let dp = if path.is_absolute() {
                path.to_path_buf()
            } else {
                root.join(path)
            };
            (raw, Some(dp))
        } else {
            let resolved = if path.is_absolute() {
                path.to_path_buf()
            } else if let Some(base) = standalone_base
                && base.join(path).is_file()
            {
                base.join(path)
            } else if let Some(fb) = fallback_dir
                && fb.join(path).is_file()
            {
                fb.join(path)
            } else {
                path.to_path_buf()
            };
            let raw = fs::read_to_string(&resolved)
                .map_err(|error| format!("Could not read model source '{file}': {error}"))?;
            (raw, Some(resolved))
        };
        let mut parent_dir = None;
        if let Some(dp) = disk_path.and_then(|p| fs::canonicalize(p).ok()) {
            if source_paths.contains(&dp) {
                return Err(format!("Model source '{file}' is listed more than once"));
            }
            if world.project_root.is_none() {
                parent_dir = dp
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf);
            }
            source_paths.push(dp);
        }
        Ok((file.to_owned(), raw, parent_dir))
    };

    let (base, raw, base_parent) = read(&files[0], fallback_dir)?;
    let standalone_base_dir = if world.project_root.is_none() {
        base_parent
    } else {
        None
    };
    let mut spec = Model3DSpec::from_ron(raw.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("Invalid model base '{base}': {error}"))?;
    merge(&mut spec, ModelFragment::default(), &base)?;
    let fragment_base = standalone_base_dir
        .clone()
        .or_else(|| fallback_dir.map(Path::to_path_buf));
    for file in &files[1..] {
        let (name, raw, _) = read(file, fragment_base.as_deref())?;
        let fragment = ron::from_str(raw.trim_start_matches('\u{feff}'))
            .map_err(|error| format!("Invalid model fragment '{name}': {error}"))?;
        merge(&mut spec, fragment, &name)?;
    }
    Ok((spec, source_paths, standalone_base_dir))
}

pub(super) fn check_output(path: &Path, sources: &[PathBuf]) -> Result<(), String> {
    if !sources.is_empty()
        && let Ok(resolved) = fs::canonicalize(path)
        && sources.contains(&resolved)
    {
        return Err(format!(
            "Output '{}' would overwrite a model source",
            path.display()
        ));
    }
    Ok(())
}
