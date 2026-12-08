use glam::{Mat4, Vec3};

use crate::ProcessedPartMesh;
use crate::sdf3d;
use crate::spec::{Model3DSpec, PartGeometrySpec};

pub(crate) fn audit_compiled_model(
    spec: &Model3DSpec,
    processed: &[ProcessedPartMesh],
    part_aabbs: &[(Vec3, Vec3)],
    world_mats: &[Mat4],
) -> Vec<String> {
    let mut warnings = Vec::new();
    check_character_face(spec, processed, &mut warnings);
    check_eye_hair_occlusion(spec, processed, part_aabbs, world_mats, &mut warnings);
    check_low_res_sharp_sdf(spec, &mut warnings);
    check_uniform_roughness(spec, &mut warnings);
    warnings
}

fn check_character_face(
    spec: &Model3DSpec,
    processed: &[ProcessedPartMesh],
    warnings: &mut Vec<String>,
) {
    let is_char_like = spec.character
        || spec.parts.iter().any(|p| {
            matches!(
                p.geometry,
                PartGeometrySpec::HumanoidBody { .. } | PartGeometrySpec::StylizedHead { .. }
            )
        });
    if !is_char_like {
        return;
    }

    let has_face_part = spec.parts.iter().any(|p| {
        if matches!(
            p.geometry,
            PartGeometrySpec::EyePair { .. } | PartGeometrySpec::StylizedMuzzle { .. }
        ) {
            return true;
        }
        let lower = p.name.to_ascii_lowercase();
        lower.contains("eye") || lower.contains("face") || lower.contains("visor")
    }) || processed.iter().any(|p| {
        let lower = p.name.to_ascii_lowercase();
        lower.contains("eye")
            || lower.contains("face")
            || lower.contains("mouth")
            || lower.contains("pupil")
            || lower.contains("visor")
    });
    let has_face_tex = spec
        .materials
        .values()
        .any(|m| !m.decals.is_empty() || m.texture_path.is_some());

    if !has_face_part && !has_face_tex {
        warnings.push(String::from(
            "Character model has no eyes/face parts (EyePair/StylizedMuzzle) or face decals; add facial features to avoid a blank head",
        ));
    }
}

fn is_eye_part_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("eye") || lower.contains("sclera") || lower.contains("iris")
}

fn is_hair_part_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("hair") || lower.contains("bang") || lower.contains("fringe")
}

fn is_eye_part_name_or_geom(name: &str, geom: &PartGeometrySpec) -> bool {
    matches!(geom, PartGeometrySpec::EyePair { .. }) || is_eye_part_name(name)
}

fn is_hair_part_name_or_geom(name: &str, geom: &PartGeometrySpec) -> bool {
    matches!(
        geom,
        PartGeometrySpec::HairLayer { .. } | PartGeometrySpec::HairLock { .. }
    ) || is_hair_part_name(name)
}

fn check_eye_hair_occlusion(
    spec: &Model3DSpec,
    processed: &[ProcessedPartMesh],
    part_aabbs: &[(Vec3, Vec3)],
    world_mats: &[Mat4],
    warnings: &mut Vec<String>,
) {
    let mut eye_indices = Vec::new();
    let mut hair_indices = Vec::new();
    for (i, part) in processed.iter().enumerate() {
        if let Some(spec_part) = spec
            .parts
            .iter()
            .find(|sp| part.name == sp.name || part.name.starts_with(&format!("{}_", sp.name)))
        {
            if is_eye_part_name_or_geom(&part.name, &spec_part.geometry) {
                eye_indices.push(i);
            } else if is_hair_part_name_or_geom(&part.name, &spec_part.geometry) {
                hair_indices.push(i);
            }
        } else if is_eye_part_name(&part.name) {
            eye_indices.push(i);
        } else if is_hair_part_name(&part.name) {
            hair_indices.push(i);
        }
    }
    if eye_indices.is_empty() || hair_indices.is_empty() {
        return;
    }

    for &ei in &eye_indices {
        let (emin, emax) = part_aabbs[ei];
        if !emin.x.is_finite() || !emax.x.is_finite() {
            continue;
        }
        let mut covering_verts = 0usize;
        for &hi in &hair_indices {
            let (hmin, hmax) = part_aabbs[hi];
            if hmax.x < emin.x || hmin.x > emax.x || hmax.y < emin.y || hmin.y > emax.y {
                continue;
            }
            let world = world_mats.get(hi).copied().unwrap_or(Mat4::IDENTITY);
            let hpart = &processed[hi];
            for v in hpart
                .vertices
                .iter()
                .chain(hpart.extra_primitives.iter().flat_map(|e| e.vertices.iter()))
            {
                let wp = world.transform_point3(Vec3::from_array(v.pos));
                if wp.x >= emin.x
                    && wp.x <= emax.x
                    && wp.y >= emin.y
                    && wp.y <= emax.y
                    && wp.z >= emin.z - 0.005
                {
                    covering_verts += 1;
                    if covering_verts >= 6 {
                        break;
                    }
                }
            }
            if covering_verts >= 6 {
                break;
            }
        }
        if covering_verts >= 6 {
            warnings.push(format!(
                "Hair mesh overlaps the front of eye part '{}'; increase bangs_gap_deg or shorten bangs to keep eyes visible",
                processed[ei].name
            ));
        }
    }
}

fn check_low_res_sharp_sdf(spec: &Model3DSpec, warnings: &mut Vec<String>) {
    for part in &spec.parts {
        let PartGeometrySpec::Sdf(ref node) = part.geometry else {
            continue;
        };
        if !sdf3d::has_sharp_features(node) {
            continue;
        }
        let low_res = part
            .resolution
            .map(|r| r < 32)
            .unwrap_or_else(|| spec.resolution < 24);
        if low_res {
            warnings.push(format!(
                "Sharp-edge SDF part '{}' uses low resolution; prefer BevelBox/BevelCylinder/PanelFrame or resolution >= 40 for crisp hard-surface edges",
                part.name
            ));
        }
    }
}

fn check_uniform_roughness(spec: &Model3DSpec, warnings: &mut Vec<String>) {
    if spec.materials.len() < 3 {
        return;
    }
    if spec.materials.values().any(|m| m.unlit) {
        return;
    }
    let mut r_min = f32::INFINITY;
    let mut r_max = f32::NEG_INFINITY;
    for m in spec.materials.values() {
        r_min = r_min.min(m.roughness);
        r_max = r_max.max(m.roughness);
    }
    if r_min.is_finite() && (r_max - r_min) < 0.04 {
        warnings.push(format!(
            "All {} materials share nearly identical roughness ({r_min:.2}..{r_max:.2}); vary roughness across skin, cloth, metal, and eyes for material separation",
            spec.materials.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use crate::compile_ron_to_glb;

    #[test]
    fn model_audit_catches_faceless_occlusion_lowres_sdf_and_uniform_roughness() {
        let ron = r##"(
            character: true,
            resolution: 20,
            materials: {
                "skin": (color: "#f0c8a8", roughness: 0.50),
                "cloth": (color: "#335588", roughness: 0.50),
                "metal": (color: "#99a0ad", roughness: 0.50),
            },
            parts: [
                (
                    name: "body",
                    material: "skin",
                    geometry: StylizedHead(),
                ),
                (
                    name: "pack",
                    parent: Some("body"),
                    material: "metal",
                    geometry: Sdf(Box(center: (0.0, 0.0, -0.22), half_extents: (0.12, 0.14, 0.06))),
                ),
            ],
        )"##;
        let compiled = compile_ron_to_glb(ron).unwrap();
        assert!(
            compiled.warnings.iter().any(|w| w.contains("no eyes/face")),
            "warnings: {:?}",
            compiled.warnings
        );
        assert!(
            compiled.warnings.iter().any(|w| w.contains("Sharp-edge SDF")),
            "warnings: {:?}",
            compiled.warnings
        );
        assert!(
            compiled.warnings.iter().any(|w| w.contains("identical roughness")),
            "warnings: {:?}",
            compiled.warnings
        );

        let occluded_ron = r##"(
            character: true,
            world_coords: true,
            materials: {
                "skin": (color: "#f0c8a8", roughness: 0.68),
                "sclera": (color: "#ffffff", roughness: 0.25),
                "hair": (color: "#332211", roughness: 0.72),
            },
            parts: [
                (name: "head", material: "skin", geometry: StylizedHead()),
                (
                    name: "eyes_sclera",
                    parent: Some("head"),
                    position: (0.0, 0.0, 0.15),
                    material: "sclera",
                    geometry: EyePair(sides: 10, rings: 5, subdivisions: 0, part_mode: Sclera),
                ),
                (
                    name: "bangs",
                    parent: Some("head"),
                    position: (0.0, 0.02, 0.18),
                    material: "hair",
                    geometry: HairLayer(
                        skull_radii: (0.20, 0.18, 0.20),
                        azimuth_start_deg: -45.0,
                        azimuth_end_deg: 45.0,
                        strands: 10,
                        length: 0.30,
                        root_y_frac: 0.10,
                    ),
                ),
            ],
        )"##;
        let occ = compile_ron_to_glb(occluded_ron).unwrap();
        assert!(
            occ.warnings.iter().any(|w| w.contains("overlaps the front of eye")),
            "expected eye occlusion warning, got: {:?}",
            occ.warnings
        );
    }
}
