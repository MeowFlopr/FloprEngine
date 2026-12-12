use flopr_core::{
    AnimChannel3D, AnimInterpolation3D, AnimPath3D, Animator3D, CharacterController3D, EngineWorld,
    EntityMeta, GltfSceneAsset, Mesh3D, MeshKind, ViewMode, parse_gltf_bytes,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

fn named(name: &str, choices: &[&str]) -> bool {
    name.split(|c: char| !c.is_alphabetic())
        .any(|word| choices.iter().any(|s| word.eq_ignore_ascii_case(s)))
}

pub(crate) fn has_humanoid_parts<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let (mut head, mut arm, mut body) = (false, false, false);
    for name in names {
        head |= named(name, &["head", "face"]);
        arm |= named(name, &["arm", "upperarm", "forearm", "hand"]);
        body |= named(
            name,
            &["torso", "hips", "pelvis", "spine", "leg", "thigh", "vest"],
        );
    }
    head && arm && body
}

fn moves(channel: &AnimChannel3D) -> bool {
    let n = channel.times.len();
    if n < 2 || channel.times[n - 1] <= channel.times[0] {
        return false;
    }
    let rotation = channel.path == AnimPath3D::Rotation;
    let width = if rotation { 4 } else { 3 };
    let cubic = channel.interpolation == AnimInterpolation3D::CubicSpline;
    let stride = if cubic { width * 3 } else { width };
    if channel.values.len() != n * stride {
        return false;
    }
    let offset = if cubic { width } else { 0 };
    let first = &channel.values[offset..offset + width];
    channel
        .values
        .chunks_exact(stride)
        .enumerate()
        .any(|(i, key)| {
            let value = &key[offset..offset + width];
            let changed = value.iter().zip(first).any(|(a, b)| (a - b).abs() > 1e-4);
            let antipodal = rotation && value.iter().zip(first).all(|(a, b)| (a + b).abs() < 1e-4);
            let tangent = cubic
                && ((i > 0 && key[..width].iter().any(|v| v.abs() > 1e-4))
                    || (i + 1 < n && key[width * 2..].iter().any(|v| v.abs() > 1e-4)));
            (changed && !antipodal) || tangent
        })
}

#[derive(Debug, Serialize)]
pub(crate) struct CharacterReport {
    pub clips: BTreeMap<String, usize>,
    mesh_nodes: usize,
    independent_mesh_roots: usize,
    skinned_mesh_nodes: usize,
    skeleton_joints: usize,
    rigid_leg_clips: Vec<String>,
    root_only_gaits: Vec<String>,
    separate_eye_layers: usize,
}

impl CharacterReport {
    fn has_motion(&self) -> bool {
        self.clips.values().any(|count| *count > 0)
    }

    pub(crate) fn findings(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let static_unrigged = self.skeleton_joints == 0 && self.clips.is_empty();
        if !static_unrigged
            && self.mesh_nodes >= 3
            && self.independent_mesh_roots == self.mesh_nodes
            && self.skinned_mesh_nodes == 0
        {
            issues.push("Every mesh is a separate root. Parent features and clothing to the joints that carry them or skin the mesh.".into());
        }
        if self.separate_eye_layers >= 4 {
            issues.push(format!("{} separate mesh nodes form iris, pupil, sclera or highlights. Inspect the face in profile for protruding layers; project painted detail onto the head when it should sit flush.", self.separate_eye_layers));
        }
        if self.skeleton_joints > 0 && !self.has_motion() {
            issues.push("No changing animation channels in the exported character. Author a movement clip or verify procedural motion in play.".into());
        }
        for clip in &self.root_only_gaits {
            issues.push(format!("Locomotion '{clip}' changes only root transforms. Inspect limb motion during ground contact."));
        }
        for clip in &self.rigid_leg_clips {
            issues.push(format!("Locomotion '{clip}' has an upper-leg track without a detected rotating knee or shin in its chain. Place knee pivots, parent boots below the shins and bind the knee tracks."));
        }
        issues
    }
}

pub(crate) fn visible_targets(asset: &GltfSceneAsset) -> HashSet<usize> {
    let mut targets = HashSet::new();
    let mut mark_chain = |mut node: usize| {
        while targets.insert(node) {
            let Some(parent) = asset.nodes.get(node).and_then(|n| n.parent) else {
                break;
            };
            node = parent;
        }
    };
    for (i, node) in asset.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh_index.and_then(|m| asset.meshes.get(m)) else {
            continue;
        };
        if let Some(skin) = node.skin_index.and_then(|s| asset.skeletons.get(s)) {
            let mut used = HashSet::new();
            for vertex in mesh.primitives.iter().flat_map(|p| &p.mesh.vertices) {
                for (j, weight) in vertex.joints.iter().zip(vertex.weights) {
                    if weight > 0.0 {
                        used.insert(*j);
                    }
                }
            }
            for j in used {
                if let Some(n) = skin.joints.get(j as usize).and_then(|j| j.node_index) {
                    mark_chain(n);
                }
            }
        } else if mesh.primitives.iter().any(|p| !p.mesh.indices.is_empty()) {
            mark_chain(i);
        }
    }
    targets
}

pub(crate) fn load_asset(world: &EngineWorld, path: &str) -> Result<GltfSceneAsset, String> {
    let bytes = world.read_project_bytes(path).map_err(|e| e.to_string())?;
    let base = Path::new(path).parent().unwrap_or(Path::new(""));
    let resolver = |uri: &str| world.read_project_bytes(base.join(uri).to_str()?).ok();
    parse_gltf_bytes(&bytes, Some(&resolver)).map_err(|e| e.to_string())
}

pub(crate) fn inspect(asset: &GltfSceneAsset) -> CharacterReport {
    let visible = visible_targets(asset);
    let mut root_only_gaits = Vec::new();
    let mut clips = BTreeMap::new();
    let mut rigid_leg_clips = Vec::new();
    for clip in &asset.animations {
        let mut targets = HashSet::new();
        let mut thighs = HashSet::new();
        let mut knees = HashSet::new();
        for ch in clip
            .node_channels
            .iter()
            .filter(|ch| visible.contains(&ch.joint_index) && moves(ch))
        {
            let Some(node) = asset.nodes.get(ch.joint_index) else {
                continue;
            };
            targets.insert(ch.joint_index);
            if ch.path == AnimPath3D::Rotation {
                if named(&node.name, &["thigh", "leg", "upperleg"]) {
                    thighs.insert(ch.joint_index);
                }
                if named(&node.name, &["knee", "shin", "calf", "lowerleg"]) {
                    knees.insert(ch.joint_index);
                }
            }
        }
        let gait = named(&clip.name, &["walk", "run", "jog", "sprint"]);
        if gait && !targets.is_empty() && targets.iter().all(|&i| asset.nodes[i].parent.is_none()) {
            root_only_gaits.push(clip.name.clone());
        }
        if gait && thighs.len() == 2 {
            for knee in knees {
                let mut ancestor = asset.nodes[knee].parent;
                for _ in 0..asset.nodes.len() {
                    let Some(i) = ancestor else { break };
                    if thighs.remove(&i) {
                        break;
                    }
                    ancestor = asset.nodes.get(i).and_then(|n| n.parent);
                }
            }
            if !thighs.is_empty() {
                rigid_leg_clips.push(clip.name.clone());
            }
        }
        clips.insert(clip.name.clone(), targets.len());
    }
    let meshes = asset.nodes.iter().filter(|n| n.mesh_index.is_some());
    let skeleton_joints = asset.skeletons.iter().map(|s| s.joints.len()).sum();
    CharacterReport {
        clips,
        mesh_nodes: meshes.clone().count(),
        separate_eye_layers: meshes
            .clone()
            .filter(|n| named(&n.name, &["iris", "pupil", "sclera", "catchlight"]))
            .count(),
        independent_mesh_roots: meshes.clone().filter(|n| n.parent.is_none()).count(),
        skinned_mesh_nodes: meshes.filter(|n| n.skin_index.is_some()).count(),
        skeleton_joints,
        rigid_leg_clips,
        root_only_gaits,
    }
}

pub(crate) fn compute_proportions(
    asset: &GltfSceneAsset,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
) -> serde_json::Value {
    let total_w = (aabb_max[0] - aabb_min[0]).max(0.0);
    let total_h = (aabb_max[1] - aabb_min[1]).max(0.0);
    let total_d = (aabb_max[2] - aabb_min[2]).max(0.0);
    let globals = asset.evaluate_nodes(None);
    let mut hmin = [f32::INFINITY; 3];
    let mut hmax = [f32::NEG_INFINITY; 3];
    let mut found_head = false;
    let ident = [
        [1.0_f32, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for (ni, node) in asset.nodes.iter().enumerate() {
        let Some(mi) = node.mesh_index else {
            continue;
        };
        let Some(mesh) = asset.meshes.get(mi) else {
            continue;
        };
        let lower = node.name.to_ascii_lowercase();
        let is_head = lower.contains("head")
            && !["hair", "ear", "neck", "band", "hat", "cap", "helmet"]
                .iter()
                .any(|ex| lower.contains(ex));
        if !is_head {
            continue;
        }
        let cols = globals
            .get(ni)
            .map(|m| m.to_cols_array_2d())
            .unwrap_or(ident);
        for prim in &mesh.primitives {
            for v in &prim.mesh.vertices {
                let p = v.position;
                let wp = [
                    cols[0][0] * p[0] + cols[1][0] * p[1] + cols[2][0] * p[2] + cols[3][0],
                    cols[0][1] * p[0] + cols[1][1] * p[1] + cols[2][1] * p[2] + cols[3][1],
                    cols[0][2] * p[0] + cols[1][2] * p[1] + cols[2][2] * p[2] + cols[3][2],
                ];
                for k in 0..3 {
                    hmin[k] = hmin[k].min(wp[k]);
                    hmax[k] = hmax[k].max(wp[k]);
                }
                found_head = true;
            }
        }
    }
    let mut out = serde_json::json!({
        "total_size": [total_w, total_h, total_d],
    });
    if found_head && hmin[0].is_finite() {
        let hw = (hmax[0] - hmin[0]).max(1e-4);
        let hh = (hmax[1] - hmin[1]).max(1e-4);
        let hd = (hmax[2] - hmin[2]).max(1e-4);
        out["head_size"] = serde_json::json!([hw, hh, hd]);
        if total_h > 1e-4 {
            out["head_to_body_ratio"] = serde_json::json!(hh / total_h);
        }
        out["head_aspect_h_w"] = serde_json::json!(hh / hw);
        out["head_depth_to_width"] = serde_json::json!(hd / hw);
        out["total_width_to_head_ratio"] = serde_json::json!(total_w / hw);
    }
    out
}

#[derive(Default)]
pub(crate) struct SceneCharacters {
    pub models: BTreeMap<String, CharacterReport>,
    pub without_motion: usize,
}

pub(crate) fn audit_scene(
    world: &EngineWorld,
    require_motion: bool,
    blockers: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> SceneCharacters {
    let mut result = SceneCharacters::default();
    if world.view_mode != ViewMode::Mode3D {
        return result;
    }

    let mut assets = BTreeMap::<String, Vec<(String, bool, Option<String>)>>::new();
    let mut parents = HashMap::new();
    let mut actor_roots = HashSet::new();
    for (meta, controller) in world
        .ecs
        .query::<(&EntityMeta, Option<&CharacterController3D>)>()
        .iter()
    {
        parents.insert(meta.id, meta.parent);
        if controller.is_some()
            || ["character", "player", "npc", "hero"]
                .iter()
                .any(|tag| meta.tag.eq_ignore_ascii_case(tag))
        {
            actor_roots.insert(meta.id);
        }
    }
    let mut visual_counts = HashMap::<u64, usize>::new();
    let mut owners = HashMap::new();
    for (meta, _) in world.ecs.query::<(&EntityMeta, &Mesh3D)>().iter() {
        let mut parent = Some(meta.id);
        for _ in 0..=parents.len() {
            let Some(id) = parent else { break };
            if actor_roots.contains(&id) {
                owners.insert(meta.id, id);
                *visual_counts.entry(id).or_default() += 1;
                break;
            }
            parent = parents.get(&id).copied().flatten();
        }
    }
    for (meta, mesh, animator) in world
        .ecs
        .query::<(&EntityMeta, &Mesh3D, Option<&Animator3D>)>()
        .iter()
    {
        if !world.is_entity_active_in_hierarchy(meta.id) || mesh.kind != MeshKind::Asset {
            continue;
        }
        let Some(path) = mesh.asset_path.as_ref() else {
            continue;
        };
        let explicit = owners
            .get(&meta.id)
            .is_some_and(|id| *id == meta.id || visual_counts.get(id) == Some(&1));
        assets.entry(path.clone()).or_default().push((
            meta.name.clone(),
            explicit,
            animator.map(|a| a.current_clip.clone()),
        ));
    }
    for (path, instances) in assets {
        let asset = match load_asset(world, &path) {
            Ok(asset) => asset,
            Err(error) => {
                if instances
                    .iter()
                    .any(|(_, actor, anim)| *actor || anim.is_some())
                {
                    warnings.push(format!(
                        "Cannot inspect character or animated asset '{path}': {error}"
                    ));
                }
                continue;
            }
        };
        let inferred = has_humanoid_parts(asset.nodes.iter().map(|n| n.name.as_str()));
        if !asset.character && !inferred && !instances.iter().any(|(_, actor, _)| *actor) {
            continue;
        }
        let report = inspect(&asset);
        for issue in report.findings() {
            warnings.push(format!("{path}: {issue}"));
        }
        for (name, _, clip) in instances {
            if !report.has_motion() || clip.is_none() {
                result.without_motion += 1;
            }
            let Some(clip) = clip else {
                if report.has_motion() {
                    warnings.push(format!(
                        "Character '{name}' has exported clips but no Animator3D on its mesh."
                    ));
                }
                continue;
            };
            if !clip.is_empty() && report.clips.get(&clip).copied().unwrap_or(0) == 0 {
                let message = format!(
                    "Character '{name}' selects missing or stationary clip '{clip}' in {path}."
                );
                if require_motion {
                    blockers.push(message);
                } else {
                    warnings.push(message);
                }
            }
        }
        result.models.insert(path, report);
    }
    result
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn audit_reads_the_deployed_character_and_rejects_a_stationary_selected_clip() {
        let dir = std::env::temp_dir().join(format!("flopr_glb_actor_{}", std::process::id()));
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({"name":"Rig","path":dir,"view_mode":"3d"}),
                None
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "set_art_direction",
                &json!({"genre":"Rig study","visual_style":"Folded paper","ui_archetype":"minimal_edge_hud","motion_budget":{"require_character_animations":true}}),
                None
            )
            .ok
        );
        let path = "assets/models/paper.glb";
        let part = json!({"name":"paper","geometry":{"SubdivBox":{"size":[0.2,0.4,0.1]}}});
        let mut recipe = json!({"path":path,"character":true,"save_spec":false,"parts":[part],
        "animations":{
            "idle":{"tracks":[{"part":"paper","path":"translation","keyframes":[[0,[0,0,0]],[1,[0,0,0]]]}]},
            "typo":{"preset":{"kind":"sway","parts":["missing"]}},
            "wave":{"preset":{"kind":"sway","parts":["paper"]}}
        }});
        let generated = rt.execute_tool("generate_model3d", &recipe, None);
        assert!(generated.ok, "{:?}", generated.error);
        assert_eq!(generated.result["model_quality"]["role"], "character");
        assert!(!generated.result["model_quality"]["review"].as_array().unwrap().is_empty());
        assert_eq!(generated.result["character_quality"]["clips"]["idle"], 0);
        assert_eq!(generated.result["character_quality"]["clips"]["wave"], 1);
        assert_eq!(generated.result["animation_clips"], json!(["idle", "wave"]));
        assert!(!dir.join("assets/models/paper.model3d.ron").exists());
        let bytes = std::fs::read(dir.join(path)).unwrap();
        recipe["preview_anim"] = json!("typo");
        recipe["parts"][0]["geometry"]["SubdivBox"]["size"] = json!([1, 2, 3]);
        assert!(!rt.execute_tool("generate_model3d", &recipe, None).ok);
        assert_eq!(std::fs::read(dir.join(path)).unwrap(), bytes);
        assert!(
            rt.execute_tool(
                "spawn_entity",
                &json!({"name":"Fold","mesh":{"kind":"asset","asset_path":path},
            "animator3d":{"current_clip":"idle"}}),
                None
            )
            .ok
        );
        let deployed = rt.execute_tool("inspect_models", &json!({}), None);
        assert!(deployed.result["review"]["blockers"].as_array().unwrap().iter().any(|e|e.as_str().unwrap().contains("Fold: Single primitive")));
        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert_eq!(
            audit.result["metrics"]["character_models"][path]["clips"],
            generated.result["character_quality"]["clips"]
        );
        assert!(
            audit.result["blockers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s.as_str().unwrap().contains("stationary clip 'idle'"))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
