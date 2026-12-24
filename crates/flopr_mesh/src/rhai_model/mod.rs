//! Native Rhai procedural 3D modeling DSL (`.model3d.rhai`) compiling directly to glTF 2.0 (`.glb`).

mod bindings;
mod extra_bindings;
pub mod extra_ops;
pub mod mesh_ops;

use crate::decal::DecalLayout;
use crate::glb_export::export_to_glb_report;
use crate::model_audit::audit_compiled_model;
use crate::rig_skin::{BoneSpec, SkinBindSpec, VertexSkinWeights, prepare_skeleton};
use crate::spec::{
    AoMode, MaterialAlphaMode3D, MeshMaterialSpec, Model3DSpec, ModelAnimClipSpec, UvProjection3D,
};
use crate::uv_ao::{
    MeshVertexFull, ProcessedPartMesh, apply_surface_curvature_to_part, bake_assembled_contact_ao,
    finalize_part_mesh_full,
};
use crate::{
    CompiledModel3D, MeshGenError, compute_assembled_aabb_with_mats, compute_part_world_transforms,
};
use glam::{Vec2, Vec3};
use rhai::{Engine, EvalAltResult, Module, ModuleResolver, Position, Scope, Shared};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mesh_ops::ScriptMesh;

#[derive(Debug, Clone)]
pub(super) struct ScriptPart {
    pub name: String,
    pub mesh: ScriptMesh,
    pub material_name: String,
    pub skin_bind: Option<SkinBindSpec>,
    pub vertex_weights: Option<Vec<Vec<(String, f32)>>>,
}

#[derive(Debug, Clone)]
pub(super) struct ModelScriptState {
    pub name: String,
    pub character: bool,
    pub anchor_to_ground: bool,
    pub bake_ao: bool,
    pub ao_mode: AoMode,
    pub target_triangles: Option<u32>,
    pub materials: BTreeMap<String, MeshMaterialSpec>,
    pub parts: Vec<ScriptPart>,
    pub part_indices: HashMap<String, usize>,
    pub skeleton: Vec<BoneSpec>,
    pub animations: BTreeMap<String, ModelAnimClipSpec>,
    pub anim_interp: BTreeMap<String, String>,
}

impl Default for ModelScriptState {
    fn default() -> Self {
        Self {
            name: String::from("Model3D"),
            character: false,
            anchor_to_ground: true,
            bake_ao: true,
            ao_mode: AoMode::Auto,
            target_triangles: None,
            materials: BTreeMap::new(),
            parts: Vec::new(),
            part_indices: HashMap::new(),
            skeleton: Vec::new(),
            animations: BTreeMap::new(),
            anim_interp: BTreeMap::new(),
        }
    }
}

fn resolve_exact_weights(
    raw_weights: &[Vec<(String, f32)>],
    bone_name_to_idx: &HashMap<String, usize>,
) -> Vec<VertexSkinWeights> {
    raw_weights
        .iter()
        .map(|list| {
            let mut entries: Vec<(u16, f32)> = list
                .iter()
                .filter_map(|(bname, w)| {
                    bone_name_to_idx
                        .get(bname)
                        .map(|&bi| (bi as u16, (*w).max(0.0)))
                })
                .filter(|&(_, w)| w > 1e-5)
                .collect();
            entries.sort_by(|a, b| b.1.total_cmp(&a.1));
            entries.truncate(4);
            let sum: f32 = entries.iter().map(|e| e.1).sum();
            let mut joints = [0u16; 4];
            let mut weights = [0.0f32; 4];
            if sum > 1e-6 {
                for (i, &(j, w)) in entries.iter().enumerate() {
                    joints[i] = j;
                    weights[i] = w / sum;
                }
            } else {
                weights[0] = 1.0;
            }
            VertexSkinWeights { joints, weights }
        })
        .collect()
}

fn processed_with_explicit_uvs(
    part: &ScriptPart,
    uvs: &[[f32; 2]],
    exact_sw: Option<Vec<VertexSkinWeights>>,
) -> ProcessedPartMesh {
    let n = part.mesh.positions.len();
    let mut tan_acc = vec![Vec3::ZERO; n];
    let mut bit_acc = vec![Vec3::ZERO; n];
    for tri in part.mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n {
            continue;
        }
        let p0 = Vec3::from_array(part.mesh.positions[a]);
        let p1 = Vec3::from_array(part.mesh.positions[b]);
        let p2 = Vec3::from_array(part.mesh.positions[c]);
        let uv0 = Vec2::from_array(uvs.get(a).copied().unwrap_or([0.0, 0.0]));
        let uv1 = Vec2::from_array(uvs.get(b).copied().unwrap_or([0.0, 0.0]));
        let uv2 = Vec2::from_array(uvs.get(c).copied().unwrap_or([0.0, 0.0]));
        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let d1 = uv1 - uv0;
        let d2 = uv2 - uv0;
        let det = d1.x * d2.y - d2.x * d1.y;
        if det.abs() > 1e-6 {
            let inv = 1.0 / det;
            let t = (e1 * d2.y - e2 * d1.y) * inv;
            let bt = (e2 * d1.x - e1 * d2.x) * inv;
            for &vi in &[a, b, c] {
                tan_acc[vi] += t;
                bit_acc[vi] += bt;
            }
        }
    }
    let vertices: Vec<MeshVertexFull> = (0..n)
        .map(|i| {
            let nrm = Vec3::from_array(part.mesh.normals[i]).normalize_or_zero();
            let t_raw = tan_acc[i];
            let mut t_ortho = t_raw - nrm * nrm.dot(t_raw);
            if t_ortho.length_squared() < 1e-6 {
                let up = if nrm.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                t_ortho = up.cross(nrm);
            }
            t_ortho = t_ortho.normalize_or_zero();
            let w = if nrm.cross(t_ortho).dot(bit_acc[i]) < 0.0 {
                -1.0
            } else {
                1.0
            };
            MeshVertexFull {
                pos: part.mesh.positions[i],
                normal: part.mesh.normals[i],
                uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                tangent: [t_ortho.x, t_ortho.y, t_ortho.z, w],
                color: [1.0, 1.0, 1.0, 1.0],
            }
        })
        .collect();
    ProcessedPartMesh {
        name: part.name.clone(),
        parent: None,
        pivot: [0.0, 0.0, 0.0],
        position: [0.0, 0.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        material_name: part.material_name.clone(),
        skin_bind: part.skin_bind.clone(),
        vertices,
        indices: part.mesh.indices.clone(),
        extra_primitives: Vec::new(),
        exact_skin_weights: exact_sw,
    }
}

struct ModelModuleResolver {
    project_root: PathBuf,
}

impl ModelModuleResolver {
    fn resolve_path(&self, rel: &str) -> Option<PathBuf> {
        let norm = rel.trim().replace('\\', "/");
        if norm.is_empty()
            || Path::new(&norm).is_absolute()
            || norm
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return None;
        }
        let mut candidates = Vec::with_capacity(6);
        candidates.push(norm.clone());
        if !norm.ends_with(".rhai") {
            candidates.push(format!("{norm}.rhai"));
        }
        if !norm.starts_with("art/") {
            candidates.push(format!("art/{norm}"));
            if !norm.ends_with(".rhai") {
                candidates.push(format!("art/{norm}.rhai"));
            }
        }
        if !norm.starts_with("assets/models/") {
            candidates.push(format!("assets/models/{norm}"));
            if !norm.ends_with(".rhai") {
                candidates.push(format!("assets/models/{norm}.rhai"));
            }
        }
        for cand in candidates {
            let full = self.project_root.join(&cand);
            if full.is_file() {
                return Some(full);
            }
        }
        None
    }
}

impl ModuleResolver for ModelModuleResolver {
    fn resolve(
        &self,
        engine: &Engine,
        _source: Option<&str>,
        path: &str,
        pos: Position,
    ) -> Result<Shared<Module>, Box<EvalAltResult>> {
        let Some(full) = self.resolve_path(path) else {
            return Err(Box::new(EvalAltResult::ErrorModuleNotFound(
                path.to_string(),
                pos,
            )));
        };
        let src = std::fs::read_to_string(&full).map_err(|e| {
            Box::new(EvalAltResult::ErrorRuntime(
                format!("Failed to read module {}: {e}", full.display()).into(),
                pos,
            ))
        })?;
        let ast = engine.compile_with_scope(&Scope::new(), &src)?;
        let module = Module::eval_ast_as_new(Scope::new(), &ast, engine)?;
        Ok(Shared::new(module))
    }
}

pub fn compile_rhai_to_glb(
    script: &str,
    project_root: Option<&Path>,
) -> Result<(CompiledModel3D, Model3DSpec), MeshGenError> {
    compile_rhai_to_glb_with_options(script, project_root, None, None)
}

pub fn compile_rhai_to_glb_with_options(
    script: &str,
    project_root: Option<&Path>,
    target_triangles_override: Option<u32>,
    character_override: Option<bool>,
) -> Result<(CompiledModel3D, Model3DSpec), MeshGenError> {
    let state = Rc::new(RefCell::new(ModelScriptState::default()));
    let mut engine = Engine::new();
    engine.set_max_operations(8_000_000);
    engine.set_max_call_levels(64);
    engine.set_max_expr_depths(64, 64);
    engine.set_max_array_size(65_536);
    engine.set_max_map_size(4_096);
    if let Some(root) = project_root {
        engine.set_module_resolver(ModelModuleResolver {
            project_root: root.to_path_buf(),
        });
    }

    bindings::register_all(&mut engine, state.clone());

    engine
        .run(script)
        .map_err(|e| MeshGenError::Script(e.to_string()))?;

    let st = state.borrow().clone();
    if st.parts.is_empty() {
        return Err(MeshGenError::EmptyModel);
    }

    let spec = Model3DSpec {
        name: st.name.clone(),
        character: character_override.unwrap_or(st.character),
        target_triangles: target_triangles_override.or(st.target_triangles),
        anchor_to_ground: st.anchor_to_ground,
        bake_ao: st.bake_ao,
        ao_mode: st.ao_mode,
        world_coords: true,
        materials: st.materials.clone(),
        skeleton: st.skeleton.clone(),
        animations: st.animations.clone(),
        ..Default::default()
    };

    let bone_name_to_idx = if spec.skeleton.is_empty() {
        HashMap::new()
    } else {
        prepare_skeleton(&spec.skeleton, 0.0).0.name_to_idx
    };

    let mut processed = Vec::with_capacity(st.parts.len());
    let mut total_verts = 0usize;
    let mut total_tris = 0usize;

    for part in &st.parts {
        let exact_sw = part.vertex_weights.as_ref().and_then(|vw| {
            (!bone_name_to_idx.is_empty() && vw.len() == part.mesh.positions.len())
                .then(|| resolve_exact_weights(vw, &bone_name_to_idx))
        });
        let pm = if let Some(ref uvs) = part.mesh.uvs {
            processed_with_explicit_uvs(part, uvs, exact_sw)
        } else {
            let raw = part.mesh.to_raw();
            let decal_layout = spec
                .materials
                .get(&part.material_name)
                .map_or_else(DecalLayout::default, |m| {
                    DecalLayout::new(m.decals.iter().map(|d| d.projection))
                });
            finalize_part_mesh_full(
                &raw,
                part.name.clone(),
                None,
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 1.0],
                part.material_name.clone(),
                UvProjection3D::Triplanar,
                decal_layout,
                part.skin_bind.clone(),
                false,
                None,
                exact_sw.as_deref(),
                &[],
            )
        };
        total_verts += pm.vertices.len();
        total_tris += pm.indices.len() / 3;
        processed.push(pm);
    }

    let assembled_world_mats = compute_part_world_transforms(&processed, &spec.skeleton);
    if spec.bake_ao && spec.ao_mode != AoMode::Off {
        let is_unlit: Vec<bool> = processed
            .iter()
            .map(|p| spec.materials.get(&p.material_name).is_some_and(|m| m.unlit))
            .collect();
        let is_transparent: Vec<bool> = processed
            .iter()
            .map(|p| {
                spec.materials
                    .get(&p.material_name)
                    .is_some_and(|m| m.alpha_mode == MaterialAlphaMode3D::Blend)
            })
            .collect();
        bake_assembled_contact_ao(
            &mut processed,
            &assembled_world_mats,
            &is_unlit,
            &is_transparent,
            spec.ao_mode,
            spec.character,
        );
    }

    for part in &mut processed {
        if let Some(mat) = spec.materials.get(&part.material_name)
            && !mat.unlit
            && (mat.edge_wear > 1e-4 || mat.cavity_strength > 1e-4)
        {
            apply_surface_curvature_to_part(part, mat.edge_wear, mat.cavity_strength);
        }
    }

    let (mut aabb_min, mut aabb_max, mut part_aabbs) =
        compute_assembled_aabb_with_mats(&processed, &assembled_world_mats);
    let mut anchor_dy = 0.0_f32;
    if spec.anchor_to_ground && aabb_min[1].is_finite() && aabb_min[1].abs() > 1e-6 {
        anchor_dy = -aabb_min[1];
        for p in &mut processed {
            if p.parent.is_none() {
                p.position[1] += anchor_dy;
            }
        }
        for (bmin, bmax) in &mut part_aabbs {
            bmin.y += anchor_dy;
            bmax.y += anchor_dy;
        }
        aabb_min[1] += anchor_dy;
        aabb_max[1] += anchor_dy;
    }

    let mut warnings =
        audit_compiled_model(&spec, &processed, &part_aabbs, &assembled_world_mats);
    let mut part_triangles: Vec<(String, usize)> = processed
        .iter()
        .map(|p| (p.name.clone(), p.indices.len() / 3))
        .collect();
    if let Some(budget) = spec.target_triangles
        && total_tris > budget as usize
    {
        let mut sorted = part_triangles.clone();
        sorted.sort_by(|a, b| b.1.cmp(&a.1));
        let top: Vec<String> = sorted
            .iter()
            .take(3)
            .map(|(n, c)| format!("{n} ({c})"))
            .collect();
        warnings.push(format!(
            "Script model exported {total_tris} triangles (budget {budget}). Heaviest parts: {}.",
            top.join(", ")
        ));
    }

    let (glb_bytes, export_warnings, animation_clips) =
        export_to_glb_report(&spec, &processed, project_root, anchor_dy);
    warnings.extend(export_warnings);

    Ok((
        CompiledModel3D {
            glb_bytes,
            vertex_count: total_verts,
            triangle_count: total_tris,
            part_count: processed.len(),
            material_count: spec.materials.len().max(1),
            aabb_min,
            aabb_max,
            part_triangles: std::mem::take(&mut part_triangles),
            animation_clips,
            warnings,
        },
        spec,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhai_model_builds_loft_ribbon_subdiv_extrude_proj_skin_and_anim() {
        let script = r##"
            model_name("RhaiTestHero");
            model_character(true);
            model_ao_mode("Fast");
            cel_mat("skin", "#ffe9d5", "#d6a19b", 0.002);
            cel_mat("hair", "#f3cfa5", "#ce9c73");
            cel_mat("cloth", "#495b82", "#313e5e", 0.002, "#111111");
            clay_mat("vinyl", "#f4d3b6", "#c7a38c", 0.5);
            ink_mat("ink", "#221512");

            let math_check = pow(2.0, 3) + min(4.0, 2) + max(1, 3.0) + atan2(0.0, 1.0);
            if math_check < 12.5 { throw "math check failed"; }

            let head = subdiv_cube(4).deform(|p| {
                let n = v3_norm(p);
                v3(n.x * 0.16, n.y * 0.12 + 0.63, n.z * 0.13)
            });
            add_part("head", head, "skin");

            let eye_pts = superellipse(0.06, 0.62, 0.045, 0.038, 2.3, 18, 0.0);
            let sclera = project_poly(head, eye_pts, v3(0, 0, -1), 0.003, 3);
            add_part("eye_sclera", sclera, "vinyl");

            let mouth_pts = [[-0.03, 0.56], [0.0, 0.55], [0.03, 0.56]];
            let mouth = project_stroke(head, mouth_pts, [0.003, 0.004, 0.003], false, v3(0, 0, -1), 0.004);
            add_part("mouth", mouth, "ink");

            let spine = catmull_rom([v3(0.0, 0.74, 0.05), v3(0.0, 0.72, 0.13), v3(0.0, 0.66, 0.14)], 3);
            let bang = ribbon(spine, [0.06, 0.05, 0.02], [0.016, 0.014, 0.008], v3(0, 0.2, 1), [-0.01, 0.004, -0.01]);
            add_part("hair_bang", bang, "hair");

            let tuft = extrude_2d([[-0.04, 0.0], [0.04, 0.0], [0.02, 0.06], [0.0, 0.03], [-0.02, 0.07]], 0.012)
                .translate(0.10, 0.74, 0.02);
            add_part("ear_tuft", tuft, "hair");

            let badge = bevel_cylinder(0.035, 0.03, 0.015, 0.02, 0.003, 2, 12).translate(0.0, 0.44, 0.07);
            add_part("badge", badge, "cloth");

            let torso_rings = [
                [v3(0.08, 0.35, 0.0), v3(0.0, 0.35, 0.06), v3(-0.08, 0.35, 0.0), v3(0.0, 0.35, -0.06)],
                [v3(0.06, 0.50, 0.0), v3(0.0, 0.50, 0.05), v3(-0.06, 0.50, 0.0), v3(0.0, 0.50, -0.05)]
            ];
            let torso = loft(torso_rings, true, true);
            add_part_outlined("torso", torso, "skin", 0.002, "ink");

            add_bone("Hips", "", [0.0, 0.35, 0.0], [0.0, 0.43, 0.0]);
            add_bone("Head", "Hips", [0.0, 0.50, 0.0], [0.0, 0.72, 0.0]);

            bind_rigid("head", "Head");
            bind_rigid("eye_sclera", "Head");
            bind_rigid("mouth", "Head");
            bind_rigid("hair_bang", "Head");
            bind_rigid("ear_tuft", "Head");
            bind_rigid("badge", "Hips");
            bind_weights("torso", |p| {
                let w = smoothstep(0.38, 0.48, p.y);
                #{ Hips: 1.0 - w, Head: w }
            });

            add_anim("idle", 1.0, true);
            set_anim_interp("idle", "cubic_spline");
            key_rot("idle", "Head", 0.0, 0.0, 0.0, 0.0);
            key_rot("idle", "Head", 0.5, 4.0, 0.0, 0.0);
            key_rot("idle", "Head", 1.0, 0.0, 0.0, 0.0);
            key_scale("idle", "Head", 0.0, 1.0, 1.0, 1.0);
            key_scale("idle", "Head", 0.5, 1.02, 1.02, 1.02);
            key_scale("idle", "Head", 1.0, 1.0, 1.0, 1.0);
        "##;

        let (compiled, spec) = compile_rhai_to_glb(script, None).expect("compile_rhai_to_glb failed");
        assert_eq!(spec.name, "RhaiTestHero");
        assert_eq!(spec.ao_mode, AoMode::Fast);
        assert!(compiled.triangle_count > 300);
        assert_eq!(compiled.part_count, 8);
        assert_eq!(compiled.animation_clips, vec!["idle"]);
        assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);

        let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("valid glb");
        assert!(!asset.meshes.is_empty());
        assert!(!asset.animations.is_empty());
        assert_eq!(
            asset.animations[0].channels[0].interpolation,
            flopr_core::AnimInterpolation3D::CubicSpline
        );
    }

    #[test]
    fn rhai_model_ergonomic_overloads_and_int_literals() {
        let script = r##"
            model_name("OverloadTest");
            model_character(true);
            model_ao_mode("Fast");
            cel_mat("skin", "#ffe6d0", "#d6a098", 0);
            clay_mat("clay", "#aabbcc", "#556677", 1);
            ink_mat("ink", "#111111");

            let head = subdiv_cube(3).deform(|p| v3(p.x * 0.14, p.y * 0.12 + 0.40, p.z * 0.13));
            add_part("head", head, "skin");

            // 4-arg project_poly (default rings=4) + int literals in superellipse
            let eye_pts = superellipse(0, 0, 1, 1, 2, 12, 0);
            let eye_scaled = [];
            for pt in eye_pts {
                eye_scaled.push([pt[0] * 0.03 + 0.04, pt[1] * 0.025 + 0.41]);
            }
            let eye = project_poly(head, eye_scaled, v3(0, 0, -1), 0.003);
            add_part("eye", eye, "ink");

            // 5-arg project_stroke with scalar half_width (default closed=false) and 6-arg with scalar + closed=true
            let smile = project_stroke(head, [[-0.03, 0.35], [0, 0.34], [0.03, 0.35]], 0.003, v3(0, 0, -1), 0.004);
            let brow = project_stroke(head, [[-0.05, 0.45], [-0.03, 0.46], [-0.01, 0.45]], 0.002, true, v3(0, 0, -1), 0.004);
            add_part("face_lines", smile.join(brow), "ink");

            // 1-arg loft (default cap_bottom=true, cap_top=true)
            let torso = loft([
                [v3(0.08, 0, 0), v3(0, 0, 0.07), v3(-0.08, 0, 0), v3(0, 0, -0.07)],
                [v3(0.06, 0.25, 0), v3(0, 0.25, 0.05), v3(-0.06, 0.25, 0), v3(0, 0.25, -0.05)]
            ]);
            add_part("torso", torso, "clay");

            // 4-arg ribbon with scalar widths & thicknesses + catmull_rom/bezier3 with int steps/t
            let sp = catmull_rom([v3(0, 0.52, 0), v3(0, 0.56, 0.05), v3(0, 0.54, 0.10)], 2);
            let bpt = bezier3(v3(0, 0, 0), v3(0, 1, 0), v3(1, 1, 0), v3(1, 0, 0), 1);
            if bpt.x < 0.99 { throw "bezier3 int t failed"; }
            let hair = ribbon(sp, 0.05, 0.015, v3(0, 0.2, 1));
            add_part("hair", hair, "skin");

            // extrude_2d with int depth
            let badge = extrude_2d([[-1, 0], [1, 0], [0, 1]], 1).scale(0.02).translate(0, 0.15, 0.08);
            add_part("badge", badge, "clay");

            // 5-arg add_bone with explicit radius and 4-arg add_bone
            add_bone("Root", "", v3(0, 0, 0), v3(0, 0.25, 0), 0.12);
            add_bone("Head", "Root", v3(0, 0.25, 0), v3(0, 0.52, 0));

            bind_rigid("head", "Head");
            bind_rigid("eye", "Head");
            bind_rigid("face_lines", "Head");
            bind_rigid("hair", "Head");
            bind_rigid("badge", "Root");
            bind_weights("torso", |p| {
                let w = smoothstep(0.15, 0.25, p.y);
                #{ Root: 1.0 - w, Head: w }
            });

            // 2-arg add_anim (default looping=true) + 4-arg V3 key_rot/key_pos/key_scale
            add_anim("walk", 1);
            key_rot("walk", "Head", 0, v3(0, 0, 0));
            key_rot("walk", "Head", 0.5, v3(8, -4, 0));
            key_rot("walk", "Head", 1, v3(0, 0, 0));
            key_pos("walk", "Root", 0, v3(0, 0, 0));
            key_pos("walk", "Root", 0.5, v3(0, 0.02, 0));
            key_pos("walk", "Root", 1, v3(0, 0, 0));
            key_scale("walk", "Head", 0, v3(1, 1, 1));
            key_scale("walk", "Head", 0.5, v3(1.05, 1.05, 1.05));
            key_scale("walk", "Head", 1, v3(1, 1, 1));
        "##;

        let (compiled, spec) = compile_rhai_to_glb(script, None).expect("compile_rhai_to_glb failed");
        assert_eq!(spec.skeleton.len(), 2);
        assert!((spec.skeleton[0].radius - 0.12).abs() < 1e-5);
        assert!((spec.skeleton[1].radius - 0.08).abs() < 1e-5);

        let clip = spec.animations.get("walk").expect("missing walk clip");
        assert!(clip.looping);
        assert_eq!(clip.tracks.len(), 3);
        assert!(clip.tracks.iter().any(|t| t.part == "Head" && t.path == "rotation_deg"));
        assert!(clip.tracks.iter().any(|t| t.part == "Root" && t.path == "translation"));
        assert!(clip.tracks.iter().any(|t| t.part == "Head" && t.path == "scale"));

        assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);
        let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("valid glb");
        assert!(!asset.meshes.is_empty());
        assert!(!asset.animations.is_empty());
    }

    #[test]
    fn rhai_extra_ops_uv_pixel_art_and_budget() {
        let dir = std::env::temp_dir().join(format!("flopr_rhai_extra_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets/textures")).unwrap();
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([220, 120, 80, 255]));
        img.save(dir.join("assets/textures/atlas.png")).unwrap();

        let script = r##"
            model_name("ExtraOpsTest");
            model_character(true);
            model_target_triangles(5000);
            mat("atlas", #{
                color: "#ffffff",
                texture_path: "assets/textures/atlas.png",
                pixel_art: true,
                roughness: 0.9
            });
            mat("hair", #{ color: "#f2ce85", roughness: 0.6 });

            let body = branch_loft([
                #{ name: "hips", pos: [0, 0.4, 0], rx: 0.12, rz: 0.09 },
                #{ name: "chest", parent: "hips", pos: [0, 0.8, 0], rx: 0.15, rz: 0.10 },
                #{ name: "arm_l", parent: "chest", pos: [0.35, 0.72, 0], radius: 0.05 },
                #{ name: "arm_r", parent: "chest", pos: [-0.35, 0.72, 0], radius: 0.05 }
            ], 4, 1).uv_cylindrical().uv_rect([0, 0, 8, 8], 16, 16);
            add_part("body", body, "atlas");

            let head = bevel_box([0.22, 0.26, 0.22], 0.04, 1)
                .subdivide(1)
                .taper(0.1, "y")
                .bend(2.0, "z")
                .translate(0, 1.0, 0)
                .uv_box();
            add_part("head", head, "atlas");

            let eyes = bevel_box([0.08, 0.04, 0.02], 0.005, 1)
                .translate(0, 1.02, 0.12)
                .uv_planar("front");
            add_part("eyes", eyes, "atlas");

            let spike = sweep(
                [v3(0, 1.12, 0.04), v3(0.06, 1.18, 0.06), v3(0.12, 1.20, 0.06)],
                [0.03, 0.02, 0.002],
                [0.015, 0.01, 0.002],
                "blade",
                8
            );
            let hood = uv_sphere(0.10, 10, 6).solidify(0.01).crease_normals(45).weld().translate(0, 1.05, -0.05);
            add_part("hair_spike", spike.join(hood), "hair");
        "##;

        let (compiled, spec) =
            compile_rhai_to_glb_with_options(script, Some(&dir), None, None).expect("compile extra ops");
        assert_eq!(spec.target_triangles, Some(5000));
        assert!(compiled.part_triangles.iter().any(|(n, c)| n == "body" && *c > 0));
        assert!(compiled.part_triangles.iter().any(|(n, c)| n == "hair_spike" && *c > 0));
        assert!(compiled.triangle_count <= 5000);
        assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);

        let chunk_len = u32::from_le_bytes(compiled.glb_bytes[12..16].try_into().unwrap()) as usize;
        let doc: serde_json::Value =
            serde_json::from_slice(&compiled.glb_bytes[20..20 + chunk_len]).unwrap();
        assert_eq!(doc["samplers"][0]["magFilter"], 9728);
        assert_eq!(doc["samplers"][0]["minFilter"], 9728);

        let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
        assert!(asset.materials[0].material.pixel_art || asset.materials[1].material.pixel_art);

        // Also verify target_triangles_override triggers a budget warning when set low.
        let (over, _) =
            compile_rhai_to_glb_with_options(script, Some(&dir), Some(50), None).unwrap();
        assert!(over.warnings.iter().any(|w| w.contains("budget 50")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rhai_uv_front_tile_splits_front_and_back_atlas_tiles() {
        let script = r##"
            model_name("Ps1FrontTile");
            mat("atlas", #{ color: "#ffffff", pixel_art: true });
            let head = subdiv_cube(2)
                .scale(0.11, 0.14, 0.125)
                .translate(0, 0.5, 0)
                .uv_front_tile([0, 0, 8, 8], [8, 0, 8, 8], 16, 16);
            add_part("head", head, "atlas");
        "##;
        let (compiled, _) = compile_rhai_to_glb(script, None).expect("compile uv_front_tile");
        let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
        let verts = &asset.meshes[0].primitives[0].mesh.vertices;
        assert!(verts.iter().any(|v| v.normal[2] > 0.5 && v.uv[0] <= 0.5));
        assert!(verts.iter().any(|v| v.normal[2] < -0.5 && v.uv[0] >= 0.5));
    }

    #[test]
    fn rhai_import_join_all_and_stroke_text_3d_work() {
        let dir = std::env::temp_dir().join(format!("flopr_mesh_import_text_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("art")).unwrap();
        std::fs::write(
            dir.join("art/helpers.rhai"),
            r#"
fn pillar(x) {
    bevel_box([0.1, 0.4, 0.1], 0.01, 1).translate(x, 0.2, 0.0)
}
"#,
        )
        .unwrap();

        let script = r##"
            import "art/helpers" as h;
            model_name("SignPlate");
            model_anchor_to_ground(false);
            mat("neon", #{ color: "#ffe1a0", emissive: "#ffe3a2", emissive_strength: 1.5 });
            let pillars = join_all([h::pillar(-0.5), h::pillar(0.0), h::pillar(0.5)]);
            let label = stroke_text_3d("STAGE 01", 0.25, 0.01);
            add_part("pillars", pillars, "neon");
            add_part("label", label, "neon");
        "##;

        let (compiled, _) =
            compile_rhai_to_glb_with_options(script, Some(&dir), None, None).expect("compile import+text");
        assert!(compiled.part_triangles.iter().any(|(n, c)| n == "pillars" && *c > 0));
        assert!(compiled.part_triangles.iter().any(|(n, c)| n == "label" && *c > 0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
