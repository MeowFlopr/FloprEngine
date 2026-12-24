use crate::character_quality::{inspect, load_asset};
use flopr_core::{
    Animator3D, CameraMode, CharacterController3D, Collider3D, EngineWorld, EntityMeta,
    Interactable, Mesh3D, MeshKind, ThirdPersonController3D, ViewMode,
};
use flopr_mesh::spec::Model3DSpec;
use flopr_render::{RenderOptions, SceneRenderer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ModelPlan {
    pub entity: String,
    pub role: String,
    #[serde(default)]
    pub silhouette: String,
    #[serde(default)]
    pub stylization: String,
    #[serde(default)]
    pub grounded: bool,
    #[serde(default)]
    pub clips: Vec<String>,
    #[serde(default)]
    pub scene: String,
}

pub(crate) fn validate(plan: &[ModelPlan]) -> Result<(), String> {
    let mut keys = HashSet::new();
    for p in plan {
        if p.entity.trim().is_empty()
            || !keys.insert((&p.scene, &p.entity))
            || !matches!(
                p.role.as_str(),
                "character" | "key_prop" | "environment" | "technical"
            )
        {
            return Err(format!(
                "Invalid or duplicate model plan entry '{}'",
                p.entity
            ));
        }
        if !p.stylization.is_empty()
            && (p.silhouette.trim().chars().count() < 4 || p.stylization.trim().chars().count() < 8)
        {
            return Err(format!(
                "{}: describe the recognizable silhouette and why this geometry is intentional",
                p.entity
            ));
        }
    }
    Ok(())
}

pub(crate) fn generation(spec: &Model3DSpec, role: &str) -> Value {
    let mut tasks = Vec::new();
    let materials: HashSet<_> = spec.parts.iter().map(|p| &p.material).collect();
    if role != "environment" {
        if spec.single_primitive() {
            tasks.push("Shape the main mass and add a functional feature that changes the silhouette at gameplay distance.");
        }
        if materials.len() < 2
            && spec
                .materials
                .values()
                .all(|m| m.texture_path.is_none() && m.decals.is_empty())
        {
            tasks.push("Separate functional surfaces with material contrast, painted details or a deliberate monochrome design.");
        }
        if role == "character" && spec.animations.is_empty() {
            tasks.push("Author action and idle poses or demonstrate procedural motion in play.");
        }
    }
    json!({"role":role,"resolution":spec.resolution,"part_materials":materials.len(),"review":tasks,"next":"Place the model, then run inspect_models from the gameplay camera."})
}

fn rect(w: &EngineWorld, lo: [f32; 3], hi: [f32; 3], size: [u32; 2]) -> [u32; 4] {
    let mut bounds = [size[0], size[1], 0, 0];
    for x in [lo[0], hi[0]] {
        for y in [lo[1], hi[1]] {
            for z in [lo[2], hi[2]] {
                let (p, _) = w.world_to_screen_3d([x, y, z], size);
                if p == [-10000., -10000.] || !p.iter().all(|v| v.is_finite()) {
                    continue;
                }
                for i in 0..2 {
                    bounds[i] = bounds[i].min(p[i].floor() as u32);
                    bounds[i + 2] = bounds[i + 2].max((p[i].ceil() as u32).min(size[i]));
                }
            }
        }
    }
    if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
        [0; 4]
    } else {
        bounds
    }
}

fn owner(w: &EngineWorld, id: u64) -> (u64, &'static str) {
    let mut cursor = Some(id);
    let mut result = (id, "environment");
    for _ in 0..=w.id_to_entity.len() {
        let Some(ent) = cursor.and_then(|i| w.id_to_entity.get(&i)) else {
            break;
        };
        let Ok(m) = w.ecs.get::<&EntityMeta>(*ent) else {
            break;
        };
        let actor = |s: &str| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "character" | "hero" | "npc" | "player" | "герой" | "игрок"
            )
        };
        if actor(&m.tag)
            || actor(&m.name)
            || w.ecs.get::<&CharacterController3D>(*ent).is_ok()
            || w.ecs.get::<&ThirdPersonController3D>(*ent).is_ok()
        {
            return (m.id, "character");
        }
        if w.ecs.get::<&Interactable>(*ent).is_ok_and(|i| i.enabled)
            || matches!(m.tag.as_str(), "key_prop" | "pickup" | "interactable")
        {
            result = (m.id, "key_prop")
        }
        cursor = m.parent;
    }
    result
}

#[derive(Default, Serialize)]
pub(crate) struct Review {
    objects: Vec<Value>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    technical: usize,
    gameplay_camera: bool,
}

pub(crate) fn review(w: &mut EngineWorld, plans: &[ModelPlan], size: [u32; 2]) -> Review {
    let mut r = Review::default();
    if w.view_mode != ViewMode::Mode3D {
        return r;
    }
    r.gameplay_camera = w
        .active_camera()
        .is_some_and(|(_, c)| matches!(c.mode, CameraMode::Perspective3D { .. } | CameraMode::Ortho3D { .. }));
    let scene = w
        .active_scene_path
        .as_ref()
        .and_then(|p| p.strip_prefix(w.project_root.as_ref()?).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let mut plan: BTreeMap<_, _> = plans
        .iter()
        .filter(|p| p.scene.is_empty() || p.scene == scene)
        .map(|p| (p.entity.as_str(), p))
        .collect();
    let mut entities = Vec::new();
    let mut counts = HashMap::new();
    for (m, mesh, col) in w
        .ecs
        .query::<(&EntityMeta, Option<&Mesh3D>, Option<&Collider3D>)>()
        .iter()
    {
        if !w.is_entity_active_in_hierarchy(m.id) {
            continue;
        }
        let Some(mesh) = mesh else {
            if col.is_some() {
                r.technical += 1;
                if plan
                    .get(m.name.as_str())
                    .is_some_and(|p| p.role == "technical")
                {
                    plan.remove(m.name.as_str());
                }
            }
            continue;
        };
        let (root, inferred) = owner(w, m.id);
        *counts.entry(root).or_insert(0usize) += 1;
        entities.push((m.id, m.name.clone(), mesh.clone(), root, inferred));
    }
    entities.sort_by_key(|e| e.0);
    let mut cache = HashMap::new();
    for (id, name, mesh, root, inferred) in entities {
        let p = plan.remove(name.as_str());
        let Some((lo, hi)) = w.entity_world_aabb_3d(id) else {
            continue;
        };
        let bounds = rect(w, lo, hi, size);
        let height = bounds[3] - bounds[1];
        let width = bounds[2] - bounds[0];
        let mut role = p.map_or(inferred, |p| p.role.as_str());
        if inferred == "character" || inferred == "key_prop" && role != "character" {
            role = inferred
        }
        let mut errors = Vec::<String>::new();
        let mut notes = Vec::<String>::new();
        let mut clips = BTreeMap::new();
        let mut parts = 1;
        let mut simple = mesh.kind != MeshKind::Asset;
        if !simple {
            let path = mesh.asset_path.as_deref().unwrap_or("");
            let asset = cache.entry(path.to_owned()).or_insert_with(|| {
                load_asset(w, path).map(|a| {
                    let count = a.nodes.iter().filter(|n| n.mesh_index.is_some()).count();
                    let tris = a
                        .meshes
                        .iter()
                        .flat_map(|m| &m.primitives)
                        .map(|p| p.mesh.indices.len() / 3)
                        .sum::<usize>();
                    let actor = a.character
                        || crate::character_quality::has_humanoid_parts(
                            a.nodes.iter().map(|n| n.name.as_str()),
                        );
                    (actor, count, tris, a.single_primitive, inspect(&a).clips)
                })
            });
            match asset {
                Err(e) => errors.push(format!("Cannot load {path}: {e}")),
                Ok((actor, n, tris, primitive, tracks)) => {
                    if *actor {
                        role = "character"
                    }
                    parts = *n;
                    simple = parts <= 1 && (*primitive || *tris <= 24);
                    clips = tracks.clone();
                    if *tris == 0 {
                        errors.push("No triangles in the deployed asset".into())
                    }
                }
            }
        }
        let featured = matches!(role, "character" | "key_prop");
        let stylized = p.is_some_and(|x| !x.stylization.trim().is_empty());
        if role == "technical" {
            notes.push(
                "Technical entity has a rendered mesh. Remove it for an invisible collider.".into(),
            )
        }
        if simple && !stylized && counts[&root] == 1 {
            if featured {
                errors.push("Single primitive placeholder. Build a recognizable GLB with a shaped outline, functional details and deliberate surfaces, or document intentional geometry.".into());
            } else if mesh.kind != MeshKind::Plane
                && height > size[1] / 3
                && width > size[0] / 5
                && p.is_none()
                && !matches!(
                    w.ecs
                        .get::<&EntityMeta>(w.id_to_entity[&id])
                        .unwrap()
                        .tag
                        .as_str(),
                    "floor" | "ground" | "terrain" | "wall" | "ceiling" | "architecture"
                )
            {
                notes.push("Large primitive in frame. Review whether this is a key prop.".into());
            }
        }
        if featured {
            if width == 0 || height == 0 {
                notes.push(
                    "Outside gameplay frame. Inspect again from the interaction point.".into(),
                )
            } else if height < 24 || width < 8 {
                notes.push(
                    "Small projected silhouette. Check readability at interaction distance.".into(),
                )
            }
        }
        let ent = w.id_to_entity[&id];
        let mut required = p.map(|p| p.clips.clone()).unwrap_or_default();
        if let Ok(c) = w.ecs.get::<&ThirdPersonController3D>(ent)
            && c.auto_animate
        {
            required.extend([
                c.idle_clip.clone(),
                c.walk_clip.clone(),
                c.run_clip.clone(),
                c.jump_clip.clone(),
            ]);
        }
        if let Ok(a) = w.ecs.get::<&Animator3D>(ent) {
            required.push(a.current_clip.clone());
            if !a.playing && featured {
                notes.push("Animator is paused. Verify playback in a playtest.".into())
            }
        } else if !required.is_empty() || featured && !clips.is_empty() {
            errors.push("Attach Animator3D to the mesh entity.".into())
        }
        required.sort();
        required.dedup();
        for clip in required.iter().filter(|c| !c.is_empty()) {
            if clips.get(clip).copied().unwrap_or_default() == 0 {
                errors.push(format!(
                    "Missing or stationary clip '{clip}' on the deployed mesh."
                ))
            }
        }
        let grounded = p.is_some_and(|p| p.grounded);
        let mut gap = None;
        if grounded || featured && counts[&root] == 1 {
            let ignore = w.collect_subtree_ids(root);
            gap = w
                .raycast_static_surface_3d(
                    (lo[0] + hi[0]) * 0.5,
                    hi[1] + 0.05,
                    (lo[2] + hi[2]) * 0.5,
                    &ignore,
                )
                .map(|h| lo[1] - h);
            if let Some(distance) = gap
                && distance.abs() > 0.05
            {
                let target = if grounded { &mut errors } else { &mut notes };
                target.push(format!("Bottom is {distance:+.3} m relative to support. Check pivot and snap_to_surface."));
            } else if grounded && gap.is_none() {
                errors.push("No static supporting collider found.".into())
            }
        }
        r.blockers
            .extend(errors.iter().map(|e| format!("{name}: {e}")));
        r.warnings
            .extend(notes.iter().map(|e| format!("{name}: {e}")));
        r.objects.push(json!({"id":id,"entity":name,"role":role,"featured":featured,"plan":p,"bounds_px":bounds,"height_px":height,"width_px":width,"surface_gap_m":gap,"mesh_nodes":parts,"clips":clips,"blockers":errors,"warnings":notes}));
    }
    for (name, p) in plan {
        if p.role != "technical" {
            r.blockers.push(format!(
                "{name}: planned mesh missing or inactive in {scene}"
            ))
        }
    }
    if !r.gameplay_camera && r.objects.iter().any(|o| o["featured"] == true) {
        r.warnings
            .push("Using fallback camera. Place an active perspective camera.".into())
    }
    r
}

pub(crate) fn tool() -> Value {
    json!({"name":"inspect_models","description":"Inspect 3D scene meshes (or standalone .glb via path): bounds, contact, clips, render.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"},"entity":{"type":"string"},"screenshot_path":{"type":"string"}}}})
}

fn inspect_standalone_glb(
    w: &EngineWorld,
    raw_path: &str,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let p = std::path::PathBuf::from(raw_path.trim());
    let resolved = if p.is_absolute() {
        p
    } else if let Some(root) = &w.project_root {
        root.join(&p)
    } else {
        p
    };
    let bytes = std::fs::read(&resolved)
        .map_err(|e| format!("Cannot read GLB '{}': {e}", resolved.display()))?;
    let asset_key = resolved.to_string_lossy().into_owned();
    let asset = flopr_core::parse_gltf_bytes(&bytes, None)
        .map_err(|e| format!("Invalid GLB '{}': {e}", resolved.display()))?;
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let mut vertex_count = 0usize;
    let mut triangle_count = 0usize;
    let mut part_names = Vec::new();
    for m in &asset.meshes {
        part_names.push(m.name.clone());
        for prim in &m.primitives {
            vertex_count += prim.mesh.vertices.len();
            triangle_count += prim.mesh.indices.len() / 3;
            for v in &prim.mesh.vertices {
                for k in 0..3 {
                    lo[k] = lo[k].min(v.position[k]);
                    hi[k] = hi[k].max(v.position[k]);
                }
            }
        }
    }
    if !lo[0].is_finite() {
        lo = [-0.5, 0.0, -0.5];
        hi = [0.5, 1.0, 0.5];
    }
    let clips: Vec<String> = asset.animations.iter().map(|c| c.name.clone()).collect();
    let is_humanoid = crate::character_quality::has_humanoid_parts(
        part_names
            .iter()
            .map(String::as_str)
            .chain(asset.nodes.iter().map(|n| n.name.as_str())),
    );
    let char_report = is_humanoid.then(|| crate::character_quality::inspect(&asset));
    let proportions = crate::character_quality::compute_proportions(&asset, lo, hi);
    let preview_mode = args
        .get("preview_mode")
        .and_then(Value::as_str)
        .unwrap_or("turnaround");
    let png = if let Some((d, q, ren)) = gpu {
        let model_name = resolved
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("StandaloneModel");
        let (png_bytes, _) = crate::preview3d::render_model3d_preview(
            w,
            &asset_key,
            model_name,
            lo,
            hi,
            preview_mode,
            None,
            None,
            crate::preview3d::PreviewOptions3D::default(),
            Some((d, q, ren)),
        )?;
        Some(crate::encode_base64(&png_bytes))
    } else {
        None
    };
    let blockers = char_report
        .as_ref()
        .map(|r| r.findings())
        .unwrap_or_default();
    Ok((
        json!({
            "passed": blockers.is_empty(),
            "standalone": true,
            "path": resolved.display().to_string(),
            "vertex_count": vertex_count,
            "triangle_count": triangle_count,
            "part_count": asset.meshes.len(),
            "parts": part_names,
            "animation_clips": clips,
            "aabb_min": lo,
            "aabb_max": hi,
            "proportions": proportions,
            "character_quality": char_report,
            "blockers": blockers,
            "rendered": png.is_some(),
        }),
        png,
    ))
}

pub(crate) fn execute(
    w: &mut EngineWorld,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    if let Some(raw_path) = args
        .get("path")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        return inspect_standalone_glb(w, raw_path, args, gpu);
    }
    if w.view_mode != ViewMode::Mode3D {
        return Err("inspect_models needs a 3D scene".into());
    }
    let size = [
        args["width"].as_u64().unwrap_or(960).clamp(64, 2048) as u32,
        args["height"].as_u64().unwrap_or(540).clamp(64, 2048) as u32,
    ];
    let art = super::playtest::load_art(w);
    let mut r = review(w, art.as_ref().map_or(&[], |s| s.models.as_slice()), size);
    let focus = args["entity"].as_str();
    if let Some(name) = focus
        && !r.objects.iter().any(|o| o["entity"] == name)
    {
        return Err(format!("No active mesh '{name}'"));
    }
    let mut png = None;
    let mut path = None;
    if let Some((d, q, ren)) = gpu {
        let mut params = args.clone();
        params["width"] = json!(size[0]);
        params["height"] = json!(size[1]);
        let old = w.viewport_size;
        let shot = crate::sim_seq::capture_viewport_png(w, &params, Some((d, q, ren)));
        w.viewport_size = old;
        let (saved, encoded) = shot?;
        path = saved;
        png = Some(encoded);
        let target = ren.create_video_capture_target(d, size[0], size[1]);
        let mut render = |exclude_mesh_id| {
            let mut out = Vec::new();
            ren.render_to_rgba_into(
                d,
                q,
                w,
                &target,
                RenderOptions {
                    exclude_mesh_id,
                    show_ui: true,
                    ..Default::default()
                },
                &mut out,
            )
            .map_err(|e| e.to_string())?;
            Ok::<_, String>(out)
        };
        let base = render(None)?;
        for o in r
            .objects
            .iter_mut()
            .filter(|o| focus.map_or(o["featured"] == true, |n| o["entity"] == n))
            .take(8)
        {
            let hidden = render(o["id"].as_u64())?;
            let [x0, y0, x1, y1]: [usize; 4] =
                serde_json::from_value(o["bounds_px"].clone()).unwrap();
            let mut changed = 0usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * size[0] as usize + x) * 4;
                    if (i..i + 3).any(|k| base[k].abs_diff(hidden[k]) >= 12) {
                        changed += 1
                    }
                }
            }
            o["changed_pixels"] = json!(changed);
            if changed < 16 {
                let msg = "Almost no visible pixels. Check occlusion, contrast and camera framing.";
                o["warnings"].as_array_mut().unwrap().push(json!(msg));
                r.warnings.push(format!("{}: {msg}", o["entity"]));
            }
        }
    }
    Ok((
        json!({"passed":r.blockers.is_empty(),"review":r,"size":size,"frame":path,"rendered":png.is_some(),"silhouette":"RGB difference within projected bounds, including shadows. Inspect the frame for recognizability."}),
        png,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EngineRuntime, anti_slop::ArtDirectionSpec};

    fn scene() -> EngineRuntime {
        let mut rt = EngineRuntime::new_headless();
        let res=rt.execute_tool("build_scene_blueprint",&json!({"view_mode":"3d","clear_scene":true,"entities":[
            {"name":"Lens","position":[0,1.5,5],"camera":{"mode":"perspective3d","target":[0,0.5,0],"active":true}},
            {"name":"Hero","position":[0,0.5,0],"mesh":{"kind":"cube","unlit":true,"color":[1,0,0,1]}},
            {"name":"Ground","position":[0,-0.5,0],"collider3d":{"shape":"box","half_extents":[5,0.5,5],"is_static":true}},
            {"name":"Hidden","tag":"npc","active":false,"mesh":{"kind":"capsule"}}
        ]}),None);
        assert!(res.ok, "{:?}", res.error);
        rt
    }

    #[test]
    fn architecture_tag_keeps_interactive_placeholder_warning() {
        let mut rt = scene();
        let added = rt.execute_tool("spawn_entity", &json!({
            "name":"Panel", "tag":"architecture", "mesh":{"kind":"cube"},
            "interactable":{"enabled":true}
        }), None);
        assert!(added.ok, "{:?}", added.error);
        let report = review(&mut rt.world, &[], [640, 360]);
        assert!(report.blockers.iter().any(|e| e.contains("Panel: Single primitive")),
            "{:?}", report.blockers);
    }

    #[test]
    fn legacy_contract_and_intentional_geometry() {
        let old: ArtDirectionSpec =
            ron::from_str("(motion_budget:(require_character_animations:false))").unwrap();
        assert!(old.models.is_empty() && !old.motion_budget.require_camera_motion);
        let mut rt = scene();
        let raw = review(&mut rt.world, &[], [640, 360]);
        assert_eq!(raw.technical, 1);
        assert_eq!(raw.objects.len(), 1);
        assert!(
            raw.blockers
                .iter()
                .any(|e| e.contains("Hero: Single primitive"))
        );
        assert!(raw.objects[0]["height_px"].as_u64().unwrap() > 30);
        let mut plan: ModelPlan =
            serde_json::from_value(json!({"entity":"Hero","role":"character","grounded":true,
            "silhouette":"Red cube","stylization":"One cube equals one grid cell in this puzzle"}))
            .unwrap();
        validate(std::slice::from_ref(&plan)).unwrap();
        let pass = review(&mut rt.world, std::slice::from_ref(&plan), [640, 360]);
        assert!(pass.blockers.is_empty(), "{:?}", pass.blockers);
        assert!(pass.objects[0]["surface_gap_m"].as_f64().unwrap().abs() < 0.01);
        plan.clips.push("spin".into());
        let id = rt.world.find_id_by_name("Hero").unwrap();
        rt.world
            .ecs
            .get::<&mut flopr_core::Transform>(rt.world.id_to_entity[&id])
            .unwrap()
            .position[1] += 1.;
        let bad = review(&mut rt.world, &[plan], [640, 360]);
        assert!(bad.blockers.iter().any(|e| e.contains("spin")));
        assert!(bad.blockers.iter().any(|e| e.contains("support")));
    }

    #[test]
    fn mesh_schema_and_inspection_are_consistent() {
        let mut rt = scene();
        let api = rt.execute_tool("get_engine_api", &json!({ "section": "all" }), None).result;
        assert_eq!(
            api["spawn_entity_fields"]["mesh"],
            api["spawn_entity_3d_fields"]["mesh"]
        );
        assert!(
            api["spawn_entity_fields"]["mesh"]["kind"]
                .as_str()
                .unwrap()
                .contains("asset")
        );
        assert!(
            !rt.execute_tool(
                "spawn_entity",
                &json!({"name":"Bad","mesh":{"kind":"misprint"}}),
                None
            )
            .ok
        );
        let shot = rt.execute_tool("inspect_models", &json!({}), None);
        assert!(shot.ok && shot.result["rendered"] == false && shot.result["passed"] == false);
        let Ok((d, q, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let before = rt.world.to_scene_data();
        let shot = rt.execute_tool(
            "inspect_models",
            &json!({"width":320,"height":180,"entity":"Hero"}),
            Some((&d, &q, &mut renderer)),
        );
        assert!(shot.screenshot_png_base64.is_some(), "{:?}", shot.error);
        assert!(
            shot.result["review"]["objects"][0]["changed_pixels"]
                .as_u64()
                .unwrap()
                > 50
        );
        assert_eq!(before, rt.world.to_scene_data());
    }

    #[test]
    fn inspect_models_supports_standalone_glb_without_open_project() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_inspect_standalone_glb_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let spec: flopr_mesh::spec::Model3DSpec = serde_json::from_value(json!({
            "name": "Crate",
            "parts": [{ "name": "box", "geometry": { "SubdivBox": { "size": [1.0, 1.0, 1.0], "subdivisions": 1 } } }]
        }))
        .unwrap();
        let compiled = flopr_mesh::compile_spec(&spec).unwrap();
        let glb = dir.join("crate.glb");
        std::fs::write(&glb, &compiled.glb_bytes).unwrap();

        let mut rt = EngineRuntime::new_headless();
        assert!(rt.world.project_root.is_none());
        let res = rt.execute_tool(
            "inspect_models",
            &json!({ "path": glb.display().to_string() }),
            None,
        );
        assert!(res.ok, "{:?}", res.error);
        assert_eq!(res.result["standalone"], true);
        assert_eq!(res.result["part_count"], 1);
        assert!(res.result["triangle_count"].as_u64().unwrap() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
