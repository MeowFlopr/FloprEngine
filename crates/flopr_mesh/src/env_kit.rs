use crate::compile_spec;
use crate::spec::{
    AoMode, MaterialAlphaMode3D, MeshMaterialSpec, Model3DSpec, ModelPartSpec, PartGeometrySpec,
    RepeatSpec, SurfacePattern3D,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct EnvKitSnapPoint {
    pub name: &'static str,
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tag: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvKitSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub dimensions_m: [f32; 3],
    pub pivot: [f32; 3],
    pub recommended_preset: &'static str,
    pub default_asset_rel: &'static str,
    pub snap_points: Vec<EnvKitSnapPoint>,
}

pub fn env_kit_catalog() -> Vec<EnvKitSpec> {
    vec![
        EnvKitSpec {
            id: "wall_corner",
            name: "Modular Wall Corner",
            category: "structure",
            description: "L-shaped tiled/concrete corner wall segment with recessed baseboard plinth (pivot at outer corner base).",
            dimensions_m: [1.2, 3.0, 1.2],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "ceramic_tile_wet",
            default_asset_rel: "assets/models/kit/wall_corner.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "left_end", position: [1.2, 0.0, 0.0], normal: [1.0, 0.0, 0.0], tag: "wall_edge" },
                EnvKitSnapPoint { name: "right_end", position: [0.0, 0.0, 1.2], normal: [0.0, 0.0, 1.0], tag: "wall_edge" },
                EnvKitSnapPoint { name: "top_cap", position: [0.125, 3.0, 0.125], normal: [0.0, 1.0, 0.0], tag: "ceiling" },
            ],
        },
        EnvKitSpec {
            id: "window_frame",
            name: "Industrial Window Frame",
            category: "openings",
            description: "Recessed steel-mullioned tall window bay with stone sill and translucent frosted glass pane (pivot bottom center).",
            dimensions_m: [2.0, 3.0, 0.30],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "painted_steel",
            default_asset_rel: "assets/models/kit/window_frame.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "left_connect", position: [-1.0, 0.0, 0.0], normal: [-1.0, 0.0, 0.0], tag: "wall_edge" },
                EnvKitSnapPoint { name: "right_connect", position: [1.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0], tag: "wall_edge" },
                EnvKitSnapPoint { name: "light_portal", position: [0.0, 1.65, 0.2], normal: [0.0, 0.0, 1.0], tag: "skylight" },
            ],
        },
        EnvKitSpec {
            id: "pipe_bracket",
            name: "Wall Pipe & Brackets",
            category: "mep",
            description: "1.6m wall-mounted industrial steam/water pipe with bolted flanges and saddle clamp brackets (pivot backplate center).",
            dimensions_m: [1.6, 0.36, 0.24],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "rusted_metal",
            default_asset_rel: "assets/models/kit/pipe_bracket.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "pipe_left", position: [-0.8, 0.0, 0.14], normal: [-1.0, 0.0, 0.0], tag: "pipe_run" },
                EnvKitSnapPoint { name: "pipe_right", position: [0.8, 0.0, 0.14], normal: [1.0, 0.0, 0.0], tag: "pipe_run" },
                EnvKitSnapPoint { name: "wall_mount", position: [0.0, 0.0, 0.0], normal: [0.0, 0.0, -1.0], tag: "wall" },
            ],
        },
        EnvKitSpec {
            id: "floor_drain",
            name: "Slotted Floor Drain",
            category: "floor",
            description: "Flush cast-iron drain perimeter frame and slotted grate over recessed basin (pivot top flush floor center).",
            dimensions_m: [0.52, 0.08, 0.52],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "rusted_metal",
            default_asset_rel: "assets/models/kit/floor_drain.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "floor_flush", position: [0.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], tag: "floor" },
            ],
        },
        EnvKitSpec {
            id: "wall_lamp",
            name: "Caged Bulkhead Wall Lamp",
            category: "lighting",
            description: "Die-cast industrial bulkhead fixture with protective wire guard and emissive glass diffuser (pivot wall mount center).",
            dimensions_m: [0.28, 0.40, 0.26],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "painted_steel",
            default_asset_rel: "assets/models/kit/wall_lamp.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "wall_mount", position: [0.0, 0.0, 0.0], normal: [0.0, 0.0, -1.0], tag: "wall" },
                EnvKitSnapPoint { name: "light_origin", position: [0.0, 0.0, 0.18], normal: [0.0, -0.3, 1.0], tag: "light_source" },
            ],
        },
        EnvKitSpec {
            id: "sign_plate",
            name: "Enamel Sign Plate",
            category: "props",
            description: "Beveled painted steel sign placard with mounting bolts for notices/directions (pivot backplate center).",
            dimensions_m: [0.72, 0.34, 0.05],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "painted_steel",
            default_asset_rel: "assets/models/kit/sign_plate.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "wall_mount", position: [0.0, 0.0, 0.0], normal: [0.0, 0.0, -1.0], tag: "wall" },
            ],
        },
        EnvKitSpec {
            id: "metal_grate",
            name: "Industrial Floor Grate",
            category: "floor",
            description: "1.5m x 1.0m heavy steel walkway/drainage grating module with angle frame and crossbars (pivot bottom center).",
            dimensions_m: [1.50, 0.08, 1.00],
            pivot: [0.0, 0.0, 0.0],
            recommended_preset: "rusted_metal",
            default_asset_rel: "assets/models/kit/metal_grate.glb",
            snap_points: vec![
                EnvKitSnapPoint { name: "left_edge", position: [-0.75, 0.0, 0.0], normal: [-1.0, 0.0, 0.0], tag: "floor_tile" },
                EnvKitSnapPoint { name: "right_edge", position: [0.75, 0.0, 0.0], normal: [1.0, 0.0, 0.0], tag: "floor_tile" },
                EnvKitSnapPoint { name: "front_edge", position: [0.0, 0.0, 0.50], normal: [0.0, 0.0, 1.0], tag: "floor_tile" },
                EnvKitSnapPoint { name: "back_edge", position: [0.0, 0.0, -0.50], normal: [0.0, 0.0, -1.0], tag: "floor_tile" },
            ],
        },
    ]
}

pub fn find_env_kit_spec(id: &str) -> Option<EnvKitSpec> {
    let key = id.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    env_kit_catalog().into_iter().find(|s| s.id == key)
}

fn mat_spec(color: &str, metallic: f32, roughness: f32, pattern: SurfacePattern3D) -> MeshMaterialSpec {
    MeshMaterialSpec {
        color: String::from(color),
        metallic,
        roughness,
        pattern,
        pattern_scale: 3.0,
        pattern_amount: 0.22,
        ..Default::default()
    }
}

fn part_bevel_box(name: &str, mat: &str, pos: [f32; 3], size: [f32; 3], bevel: f32) -> ModelPartSpec {
    ModelPartSpec {
        name: String::from(name),
        material: String::from(mat),
        position: pos,
        geometry: PartGeometrySpec::BevelBox {
            size,
            bevel,
            segments: 1,
            taper_top: [1.0, 1.0],
            crease_angle_deg: 40.0,
        },
        ..Default::default()
    }
}

fn build_spec(piece_id: &str) -> Result<(Model3DSpec, EnvKitSpec), String> {
    let spec_meta = find_env_kit_spec(piece_id)
        .ok_or_else(|| format!("Unknown modular env_kit piece '{piece_id}'"))?;
    let mut materials = BTreeMap::new();
    let mut parts = Vec::new();

    match spec_meta.id {
        "wall_corner" => {
            materials.insert(String::from("WallTile"), mat_spec("#b8c2bb", 0.0, 0.72, SurfacePattern3D::Stone));
            materials.insert(String::from("Plinth"), mat_spec("#5d625e", 0.0, 0.88, SurfacePattern3D::Stone));
            parts.push(part_bevel_box("ArmX", "WallTile", [0.60, 1.50, 0.125], [1.20, 3.00, 0.25], 0.012));
            parts.push(part_bevel_box("ArmZ", "WallTile", [0.125, 1.50, 0.725], [0.25, 3.00, 0.95], 0.012));
            parts.push(part_bevel_box("PlinthX", "Plinth", [0.60, 0.10, 0.135], [1.22, 0.20, 0.27], 0.015));
            parts.push(part_bevel_box("PlinthZ", "Plinth", [0.135, 0.10, 0.725], [0.27, 0.20, 0.96], 0.015));
        }
        "window_frame" => {
            materials.insert(String::from("Masonry"), mat_spec("#9d988c", 0.0, 0.90, SurfacePattern3D::Stone));
            materials.insert(String::from("Frame"), mat_spec("#3d4a50", 0.35, 0.62, SurfacePattern3D::BrushedMetal));
            materials.insert(
                String::from("Glass"),
                MeshMaterialSpec {
                    color: String::from("#8ca8b4"),
                    metallic: 0.05,
                    roughness: 0.18,
                    alpha_mode: MaterialAlphaMode3D::Blend,
                    emissive: Some(String::from("#a8c4d2")),
                    emissive_strength: 0.18,
                    ..Default::default()
                },
            );
            parts.push(part_bevel_box("Sill", "Masonry", [0.0, 0.14, 0.0], [2.00, 0.28, 0.30], 0.016));
            parts.push(part_bevel_box("Lintel", "Masonry", [0.0, 2.86, 0.0], [2.00, 0.28, 0.28], 0.016));
            parts.push(part_bevel_box("JambLeft", "Masonry", [-0.88, 1.50, 0.0], [0.24, 2.44, 0.28], 0.012));
            parts.push(part_bevel_box("JambRight", "Masonry", [0.88, 1.50, 0.0], [0.24, 2.44, 0.28], 0.012));
            parts.push(part_bevel_box("MullionV", "Frame", [0.0, 1.50, 0.0], [0.06, 2.44, 0.08], 0.008));
            parts.push(part_bevel_box("MullionH1", "Frame", [0.0, 1.15, 0.0], [1.52, 0.05, 0.08], 0.008));
            parts.push(part_bevel_box("MullionH2", "Frame", [0.0, 2.00, 0.0], [1.52, 0.05, 0.08], 0.008));
            let mut glass = part_bevel_box("Pane", "Glass", [0.0, 1.50, 0.0], [1.50, 2.40, 0.02], 0.002);
            glass.uv_projection = crate::UvProjection3D::FrontPlanar;
            parts.push(glass);
        }
        "pipe_bracket" => {
            materials.insert(String::from("Pipe"), mat_spec("#7a5442", 0.52, 0.72, SurfacePattern3D::BrushedMetal));
            materials.insert(String::from("Bracket"), mat_spec("#373c40", 0.65, 0.58, SurfacePattern3D::BrushedMetal));
            parts.push(ModelPartSpec {
                name: String::from("PipeRun"),
                material: String::from("Pipe"),
                position: [0.0, 0.0, 0.14],
                rotation_deg: [0.0, 0.0, 90.0],
                geometry: PartGeometrySpec::BevelCylinder {
                    radius_bottom: 0.06,
                    radius_top: Some(0.06),
                    height: 1.60,
                    inner_radius: 0.0,
                    bevel: 0.005,
                    bevel_segments: 1,
                    sides: 16,
                    arc_deg: 360.0,
                    crease_angle_deg: 45.0,
                },
                ..Default::default()
            });
            for (i, x) in [-0.74, 0.74].iter().enumerate() {
                parts.push(ModelPartSpec {
                    name: format!("Flange_{i}"),
                    material: String::from("Bracket"),
                    position: [*x, 0.0, 0.14],
                    rotation_deg: [0.0, 0.0, 90.0],
                    geometry: PartGeometrySpec::BevelCylinder {
                        radius_bottom: 0.095,
                        radius_top: Some(0.095),
                        height: 0.04,
                        inner_radius: 0.0,
                        bevel: 0.006,
                        bevel_segments: 1,
                        sides: 16,
                        arc_deg: 360.0,
                        crease_angle_deg: 40.0,
                    },
                    ..Default::default()
                });
            }
            for (i, x) in [-0.46, 0.46].iter().enumerate() {
                parts.push(part_bevel_box(&format!("WallPlate_{i}"), "Bracket", [*x, 0.0, 0.02], [0.08, 0.22, 0.03], 0.005));
                parts.push(part_bevel_box(&format!("Strut_{i}"), "Bracket", [*x, 0.0, 0.08], [0.05, 0.06, 0.12], 0.005));
            }
        }
        "floor_drain" => {
            materials.insert(String::from("Frame"), mat_spec("#454b50", 0.72, 0.64, SurfacePattern3D::BrushedMetal));
            materials.insert(String::from("Basin"), mat_spec("#1b1f22", 0.1, 0.92, SurfacePattern3D::Stone));
            parts.push(part_bevel_box("PitBottom", "Basin", [0.0, -0.06, 0.0], [0.48, 0.02, 0.48], 0.004));
            parts.push(part_bevel_box("RimN", "Frame", [0.0, -0.02, -0.23], [0.52, 0.05, 0.06], 0.008));
            parts.push(part_bevel_box("RimS", "Frame", [0.0, -0.02, 0.23], [0.52, 0.05, 0.06], 0.008));
            parts.push(part_bevel_box("RimW", "Frame", [-0.23, -0.02, 0.0], [0.06, 0.05, 0.40], 0.008));
            parts.push(part_bevel_box("RimE", "Frame", [0.23, -0.02, 0.0], [0.06, 0.05, 0.40], 0.008));
            parts.push(ModelPartSpec {
                name: String::from("Slats"),
                material: String::from("Frame"),
                position: [0.0, -0.01, -0.15],
                geometry: PartGeometrySpec::BevelBox {
                    size: [0.40, 0.025, 0.028],
                    bevel: 0.004,
                    segments: 1,
                    taper_top: [1.0, 1.0],
                    crease_angle_deg: 40.0,
                },
                repeat: Some(RepeatSpec::Linear {
                    count: 6,
                    offset: [0.0, 0.0, 0.06],
                    rotation_step_deg: [0.0; 3],
                    scale_step: [1.0; 3],
                    merge: true,
                }),
                ..Default::default()
            });
        }
        "wall_lamp" => {
            materials.insert(String::from("Housing"), mat_spec("#3d464a", 0.55, 0.56, SurfacePattern3D::BrushedMetal));
            materials.insert(
                String::from("BulbEmissive"),
                MeshMaterialSpec {
                    color: String::from("#ffe3b8"),
                    roughness: 0.25,
                    emissive: Some(String::from("#ffcc82")),
                    emissive_strength: 2.2,
                    ..Default::default()
                },
            );
            parts.push(part_bevel_box("Backplate", "Housing", [0.0, 0.0, 0.025], [0.24, 0.36, 0.05], 0.01));
            parts.push(part_bevel_box("Diffuser", "BulbEmissive", [0.0, 0.0, 0.11], [0.16, 0.26, 0.11], 0.032));
            parts.push(part_bevel_box("GuardTop", "Housing", [0.0, 0.14, 0.12], [0.22, 0.025, 0.16], 0.005));
            parts.push(part_bevel_box("GuardBot", "Housing", [0.0, -0.14, 0.12], [0.22, 0.025, 0.16], 0.005));
            parts.push(part_bevel_box("GuardRib", "Housing", [0.0, 0.0, 0.19], [0.022, 0.28, 0.022], 0.004));
        }
        "sign_plate" => {
            materials.insert(String::from("Enamel"), mat_spec("#2d5268", 0.18, 0.42, SurfacePattern3D::Solid));
            materials.insert(String::from("Border"), mat_spec("#b8bec4", 0.72, 0.45, SurfacePattern3D::BrushedMetal));
            parts.push(part_bevel_box("Backing", "Border", [0.0, 0.0, 0.015], [0.72, 0.34, 0.025], 0.006));
            parts.push(part_bevel_box("Face", "Enamel", [0.0, 0.0, 0.032], [0.66, 0.28, 0.018], 0.004));
        }
        "metal_grate" => {
            materials.insert(String::from("Steel"), mat_spec("#5a5f64", 0.74, 0.60, SurfacePattern3D::BrushedMetal));
            parts.push(part_bevel_box("FrameFront", "Steel", [0.0, 0.04, 0.47], [1.50, 0.08, 0.06], 0.008));
            parts.push(part_bevel_box("FrameBack", "Steel", [0.0, 0.04, -0.47], [1.50, 0.08, 0.06], 0.008));
            parts.push(part_bevel_box("FrameLeft", "Steel", [-0.72, 0.04, 0.0], [0.06, 0.08, 0.88], 0.008));
            parts.push(part_bevel_box("FrameRight", "Steel", [0.72, 0.04, 0.0], [0.06, 0.08, 0.88], 0.008));
            parts.push(ModelPartSpec {
                name: String::from("CrossBars"),
                material: String::from("Steel"),
                position: [-0.57, 0.045, 0.0],
                geometry: PartGeometrySpec::BevelBox {
                    size: [0.03, 0.055, 0.88],
                    bevel: 0.004,
                    segments: 1,
                    taper_top: [1.0, 1.0],
                    crease_angle_deg: 40.0,
                },
                repeat: Some(RepeatSpec::Linear {
                    count: 7,
                    offset: [0.19, 0.0, 0.0],
                    rotation_step_deg: [0.0; 3],
                    scale_step: [1.0; 3],
                    merge: true,
                }),
                ..Default::default()
            });
            parts.push(ModelPartSpec {
                name: String::from("TieBars"),
                material: String::from("Steel"),
                position: [0.0, 0.045, -0.27],
                geometry: PartGeometrySpec::BevelBox {
                    size: [1.38, 0.045, 0.024],
                    bevel: 0.003,
                    segments: 1,
                    taper_top: [1.0, 1.0],
                    crease_angle_deg: 40.0,
                },
                repeat: Some(RepeatSpec::Linear {
                    count: 4,
                    offset: [0.0, 0.0, 0.18],
                    rotation_step_deg: [0.0; 3],
                    scale_step: [1.0; 3],
                    merge: true,
                }),
                ..Default::default()
            });
        }
        other => return Err(format!("Unsupported env_kit piece '{other}'")),
    }

    let model = Model3DSpec {
        name: spec_meta.id.to_string(),
        resolution: 24,
        smooth_iterations: 0,
        bake_ao: true,
        ao_mode: AoMode::Fast,
        materials,
        parts,
        ..Default::default()
    };
    Ok((model, spec_meta))
}

pub fn build_env_kit_glb(piece_id: &str) -> Result<(Vec<u8>, EnvKitSpec), String> {
    let (model, meta) = build_spec(piece_id)?;
    let compiled = compile_spec(&model).map_err(|e| e.to_string())?;
    Ok((compiled.glb_bytes, meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_kit_all_seven_pieces_compile_to_valid_glb() {
        let cat = env_kit_catalog();
        assert_eq!(cat.len(), 7);
        for spec in cat {
            let (bytes, meta) = build_env_kit_glb(spec.id).unwrap();
            assert!(!bytes.is_empty());
            let parsed = flopr_core::parse_gltf_bytes(&bytes, None).unwrap();
            assert!(!parsed.meshes.is_empty(), "{} empty gltf meshes", spec.id);
            let tris: usize = parsed
                .meshes
                .iter()
                .flat_map(|m| m.primitives.iter())
                .map(|p| p.mesh.indices.len() / 3)
                .sum();
            assert!(tris >= 12, "{} low triangle count {tris}", spec.id);
            assert!(!meta.snap_points.is_empty(), "{} lacks snap points", spec.id);
        }
    }
}
