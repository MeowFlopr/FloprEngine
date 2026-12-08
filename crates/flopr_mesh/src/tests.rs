use crate::*;
use crate::builders::{build_lathe_ex, build_subdiv_box};
use crate::decal::DECAL_CORNER_UV;
use crate::sdf3d::Sdf3DNode;
use crate::uv_ao::finalize_part_mesh_ex;
use std::collections::BTreeMap;

#[test]
fn compiles_hybrid_sdf_lathe_extrude_loft_to_valid_glb() {
    let mut materials = BTreeMap::new();
    materials.insert(
        String::from("gold"),
        MeshMaterialSpec {
            color: String::from("#e6b84c"),
            metallic: 0.9,
            roughness: 0.25,
            pattern: SurfacePattern3D::BrushedMetal,
            ..Default::default()
        },
    );
    materials.insert(
        String::from("wood"),
        MeshMaterialSpec {
            color: String::from("wood"),
            metallic: 0.0,
            roughness: 0.72,
            pattern: SurfacePattern3D::Wood,
            ..Default::default()
        },
    );

    let guard = Sdf3DNode::SmoothUnion {
        k: 0.08,
        children: vec![
            Sdf3DNode::RoundedBox {
                center: [0.0, 0.0, 0.0],
                half_extents: [0.21, 0.04, 0.07],
                radius: 0.02,
                rotate_deg: [0.0, 0.0, 0.0],
            },
            Sdf3DNode::Sphere {
                center: [0.0, 0.0, 0.0],
                radius: 0.09,
            },
        ],
    };

    let mut animations = BTreeMap::new();
    animations.insert(
        String::from("idle"),
        ModelAnimClipSpec {
            duration: 1.0,
            tracks: vec![ModelAnimTrackSpec {
                part: String::from("blade"),
                path: String::from("rotation"),
                relative: false,
                interpolation: None,
                keyframes: vec![(0.0, [0.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 0.2, 0.0, 0.98])],
            }],
            ..Default::default()
        },
    );

    let spec = Model3DSpec {
        name: String::from("HeroSword"),
        resolution: 26,
        target_triangles: Some(1800),
        smooth_iterations: 1,
        bake_ao: true,
        anchor_to_ground: false,
        materials,
        parts: vec![
            ModelPartSpec {
                name: String::from("grip"),
                material: String::from("wood"),
                geometry: PartGeometrySpec::Lathe {
                    points: vec![[0.04, -0.22], [0.055, -0.1], [0.045, 0.12]],
                    segments: 16,
                    cap_bottom: true,
                    cap_top: true,
                    arc_deg: 360.0,
                    scale_xz: [1.0, 1.0],
                    thickness: 0.0,
                    subdivisions: 0,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("guard"),
                parent: Some(String::from("grip")),
                position: [0.0, 0.14, 0.0],
                material: String::from("gold"),
                geometry: PartGeometrySpec::Sdf(guard),
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("blade"),
                parent: Some(String::from("guard")),
                position: [0.0, 0.06, 0.0],
                material: String::from("gold"),
                geometry: PartGeometrySpec::Extrude {
                    polygon: vec![
                        [-0.06, 0.0],
                        [0.06, 0.0],
                        [0.04, 0.72],
                        [0.0, 0.88],
                        [-0.04, 0.72],
                    ],
                    depth: 0.028,
                    bevel: 0.008,
                    bevel_steps: 2,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("tassel"),
                parent: Some(String::from("grip")),
                position: [0.0, -0.24, 0.0],
                material: String::from("gold"),
                geometry: PartGeometrySpec::Loft {
                    spine: vec![[0.0, 0.0, 0.0], [0.04, -0.1, 0.0], [0.02, -0.22, 0.02]],
                    radii: vec![0.03, 0.02, 0.01],
                    profile_sides: 8,
                    cap_ends: true,
                    smooth_spine: false,
                    profile: LoftProfile::Circle,
                    scale_xy: Vec::new(),
                    twist_deg: Vec::new(),
                    subdivisions: 0,
                },
                ..Default::default()
            },
        ],
        animations,
        ..Default::default()
    };

    let ron_text = spec.to_ron_pretty().expect("serialize model3d ron");
    let compiled = compile_ron_to_glb(&ron_text).expect("compile model3d to glb");
    assert!(compiled.glb_bytes.starts_with(b"glTF"));
    assert_eq!(compiled.part_count, 4);
    assert!(compiled.triangle_count > 40);

    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None)
        .expect("round-trip parse glb via flopr_core");
    assert_eq!(parsed.meshes.len(), 4);
    assert_eq!(parsed.nodes.len(), 4);
    assert_eq!(parsed.materials.len(), 2);
    assert_eq!(parsed.textures.len(), 6);
    assert!(parsed.materials[0].normal_tex_index.is_some());
    assert!(parsed.materials[0].mr_tex_index.is_some());
    assert_eq!(parsed.animations.len(), 1);
    assert!(!parsed.animations[0].node_channels.is_empty());

    let rest_poses: Vec<flopr_core::NodePoseRest3D> = parsed
        .nodes
        .iter()
        .map(|n| flopr_core::NodePoseRest3D {
            parent: n.parent,
            translation: n.translation,
            rotation: n.rotation,
            scale: n.scale,
        })
        .collect();
    let anim_state = flopr_core::Animator3D {
        current_clip: String::from("idle"),
        playing: true,
        looping: true,
        speed: 1.0,
        time: 0.5,
        ..Default::default()
    };
    let mats =
        flopr_core::evaluate_node_matrices(&rest_poses, &parsed.animations, Some(&anim_state));
    let blade_fwd = mats[2].transform_vector3(glam::Vec3::Z);
    assert!(blade_fwd.x.abs() > 0.05);
}

#[test]
fn anchor_to_ground_euler_relative_smooth_and_presets_compile() {
    let mut materials = BTreeMap::new();
    materials.insert(
        String::from("cloth"),
        MeshMaterialSpec {
            color: String::from("#3a7bd5"),
            roughness: 0.7,
            ..Default::default()
        },
    );
    let mut animations = BTreeMap::new();
    animations.insert(
        String::from("walk"),
        ModelAnimClipSpec {
            duration: 0.8,
            looping: true,
            tracks: Vec::new(),
            preset: Some(ModelAnimPresetSpec::WalkBiped {
                body: Some(String::from("torso")),
                left_leg: String::from("leg_l"),
                right_leg: String::from("leg_r"),
                left_arm: None,
                right_arm: None,
                stride_deg: 30.0,
                bob_height: 0.05,
                left_knee: None,
                right_knee: None,
                left_foot: None,
                right_foot: None,
                left_elbow: None,
                right_elbow: None,
                pelvis: None,
                head: None,
                secondary_parts: Vec::new(),
                knee_bend_deg: 32.0,
                elbow_bend_deg: 20.0,
                secondary_deg: 8.0,
            }),
        },
    );
    animations.insert(
        String::from("inspect"),
        ModelAnimClipSpec {
            duration: 1.0,
            looping: true,
            tracks: vec![ModelAnimTrackSpec {
                part: String::from("torso"),
                path: String::from("rotation_deg"),
                relative: true,
                interpolation: Some(String::from("smooth")),
                keyframes: vec![
                    (0.0, [0.0, 0.0, 0.0, 0.0]),
                    (0.5, [0.0, 45.0, 0.0, 0.0]),
                    (1.0, [0.0, 0.0, 0.0, 0.0]),
                ],
            }],
            preset: None,
        },
    );

    let spec = Model3DSpec {
        name: String::from("Walker"),
        resolution: 16,
        anchor_to_ground: true,
        materials,
        parts: vec![
            ModelPartSpec {
                name: String::from("torso"),
                position: [0.0, 0.2, 0.0],
                material: String::from("cloth"),
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.4, 0.5, 0.25],
                    subdivisions: 1,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("leg_l"),
                parent: Some(String::from("torso")),
                pivot: [0.0, 0.2, 0.0],
                position: [-0.1, -0.25, 0.0],
                material: String::from("cloth"),
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.12, 0.4, 0.12],
                    subdivisions: 1,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("leg_r"),
                parent: Some(String::from("torso")),
                pivot: [0.0, 0.2, 0.0],
                position: [0.1, -0.25, 0.0],
                material: String::from("cloth"),
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.12, 0.4, 0.12],
                    subdivisions: 1,
                },
                ..Default::default()
            },
        ],
        animations,
        ..Default::default()
    };

    let compiled = compile_spec(&spec).expect("compile anchored walker");
    assert!(compiled.aabb_min[1].abs() < 1e-4);
    assert_eq!(compiled.animation_clips.len(), 2);

    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
    assert_eq!(parsed.animations.len(), 2);
    let walk = parsed
        .animations
        .iter()
        .find(|c| c.name == "walk")
        .expect("walk clip");
    assert_eq!(walk.node_channels.len(), 3);
    assert_eq!(
        walk.node_channels[0].interpolation,
        flopr_core::AnimInterpolation3D::CubicSpline
    );

    let rest_poses: Vec<flopr_core::NodePoseRest3D> = parsed
        .nodes
        .iter()
        .map(|n| flopr_core::NodePoseRest3D {
            parent: n.parent,
            translation: n.translation,
            rotation: n.rotation,
            scale: n.scale,
        })
        .collect();
    let anim_state = flopr_core::Animator3D {
        current_clip: String::from("walk"),
        playing: true,
        looping: true,
        speed: 1.0,
        time: 0.2,
        ..Default::default()
    };
    let mats =
        flopr_core::evaluate_node_matrices(&rest_poses, &parsed.animations, Some(&anim_state));
    let leg_fwd = mats[1].transform_vector3(glam::Vec3::Z);
    assert!(leg_fwd.y.abs() > 0.2);
}

#[test]
fn front_planar_uv_and_external_png_texture_embed() {
    let dir = std::env::temp_dir().join("flopr_mesh_tex_embed_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/textures")).unwrap();
    let tex_file = dir.join("assets/textures/decal.png");
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 64, 32, 255]));
    img.save(&tex_file).unwrap();

    let mut materials = BTreeMap::new();
    materials.insert(
        String::from("face"),
        MeshMaterialSpec {
            color: String::from("#ffffff"),
            texture_path: Some(String::from("assets/textures/decal.png")),
            unlit: true,
            ..Default::default()
        },
    );
    let spec = Model3DSpec {
        name: String::from("DecalBox"),
        resolution: 12,
        smooth_iterations: 0,
        bake_ao: false,
        materials,
        parts: vec![
            ModelPartSpec {
                name: String::from("front"),
                material: String::from("face"),
                uv_projection: UvProjection3D::FrontPlanar,
                geometry: PartGeometrySpec::SubdivBox {
                    size: [1.0, 2.0, 0.2],
                    subdivisions: 2,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("cap"),
                position: [0.0, 1.2, 0.0],
                material: String::from("face"),
                uv_projection: UvProjection3D::TopPlanar,
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.5, 0.2, 0.5],
                    subdivisions: 1,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let compiled = compile_spec_with_root(&spec, Some(&dir)).expect("compile with root");
    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
    assert_eq!(parsed.textures.len(), 1);
    assert!(parsed.materials[0].material.unlit);
    for mesh in &parsed.meshes {
        for prim in &mesh.primitives {
            for v in &prim.mesh.vertices {
                assert!(v.uv[0] >= -1e-4 && v.uv[0] <= 1.0001);
                assert!(v.uv[1] >= -1e-4 && v.uv[1] <= 1.0001);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn legacy_material_without_unlit_uses_lighting() {
    let material: MeshMaterialSpec = ron::from_str("()").unwrap();
    assert!(!material.unlit);
}

#[test]
fn triplanar_cylindrical_spherical_split_seams_cleanly() {
    let mut raw_cube = build_subdiv_box([1.0, 1.0, 1.0], 1);
    recompute_normals(&mut raw_cube);
    let tri_pm = finalize_part_mesh_ex(
        &raw_cube,
        String::from("cube"),
        None,
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        [1.0; 3],
        String::from("default"),
        UvProjection3D::Triplanar,
        None,
        None,
        false,
    );
    assert!(tri_pm.vertices.len() > raw_cube.positions.len());
    for tri in tri_pm.indices.chunks_exact(3) {
        let a = tri_pm.vertices[tri[0] as usize];
        let b = tri_pm.vertices[tri[1] as usize];
        let c = tri_pm.vertices[tri[2] as usize];
        let du_ab = (a.uv[0] - b.uv[0]).abs();
        let du_bc = (b.uv[0] - c.uv[0]).abs();
        assert!(du_ab <= 1.01 && du_bc <= 1.01);
    }

    let lathe = build_lathe_ex(
        &[[0.01, -0.5], [0.4, 0.0], [0.01, 0.5]],
        16,
        true,
        true,
        360.0,
        [1.0, 1.0],
    );
    let cyl_pm = finalize_part_mesh_ex(
        &lathe,
        String::from("cyl"),
        None,
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        [1.0; 3],
        String::from("default"),
        UvProjection3D::Cylindrical,
        None,
        None,
        false,
    );
    for tri in cyl_pm.indices.chunks_exact(3) {
        let u0 = cyl_pm.vertices[tri[0] as usize].uv[0];
        let u1 = cyl_pm.vertices[tri[1] as usize].uv[0];
        let u2 = cyl_pm.vertices[tri[2] as usize].uv[0];
        let span = u0.max(u1).max(u2) - u0.min(u1).min(u2);
        assert!(span < 0.55, "cylindrical seam triangle stretched: {span}");
    }

    let sph_pm = finalize_part_mesh_ex(
        &lathe,
        String::from("sph"),
        None,
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        [1.0; 3],
        String::from("default"),
        UvProjection3D::Spherical,
        None,
        None,
        false,
    );
    for tri in sph_pm.indices.chunks_exact(3) {
        let u0 = sph_pm.vertices[tri[0] as usize].uv[0];
        let u1 = sph_pm.vertices[tri[1] as usize].uv[0];
        let u2 = sph_pm.vertices[tri[2] as usize].uv[0];
        let span = u0.max(u1).max(u2) - u0.min(u1).min(u2);
        assert!(span < 0.55, "spherical seam triangle stretched: {span}");
    }
}

#[test]
fn decal_compositing_blocks_back_of_head_leakage() {
    let dir = std::env::temp_dir().join("flopr_mesh_decal_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let eye_path = dir.join("eye.png");
    let eye = image::RgbaImage::from_pixel(16, 16, image::Rgba([20, 40, 220, 255]));
    eye.save(&eye_path).unwrap();

    let mut materials = BTreeMap::new();
    materials.insert(
        String::from("head_skin"),
        MeshMaterialSpec {
            color: String::from("#f6cbaf"),
            roughness: 0.72,
            toon_steps: 4,
            rim_strength: 0.65,
            rim_color: [1.0, 0.9, 0.8],
            alpha_mode: MaterialAlphaMode3D::Mask,
            alpha_cutoff: 0.4,
            double_sided: true,
            decals: vec![MaterialDecalSpec {
                texture_path: String::from("eye.png"),
                projection: DecalProjection3D::Front,
                rect: Some([0.25, 0.25, 0.75, 0.75]),
                center: None,
                size: None,
                rotation_deg: 10.0,
                opacity: 1.0,
            }],
            ..Default::default()
        },
    );
    let spec = Model3DSpec {
        name: String::from("HeadDecal"),
        resolution: 18,
        bake_ao: true,
        materials,
        parts: vec![ModelPartSpec {
            name: String::from("head"),
            material: String::from("head_skin"),
            geometry: PartGeometrySpec::Sdf(Sdf3DNode::Sphere {
                center: [0.0, 0.0, 0.0],
                radius: 0.4,
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let compiled = compile_spec_with_root(&spec, Some(&dir)).expect("compile decal head");
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
    assert_eq!(parsed.textures.len(), 1);
    let tex = image::load_from_memory(&parsed.textures[0].bytes)
        .unwrap()
        .into_rgba8();
    let sz = crate::decal::DECAL_CANVAS_SIZE;
    assert_eq!(tex.dimensions(), (sz, sz));
    let corner = tex.get_pixel(1, 1).0;
    let center_px = tex.get_pixel(sz / 2, sz / 2).0;
    assert!(corner[0] > 200 && corner[2] < 200, "corner must remain skin tone: {corner:?}");
    assert!(center_px[2] > 180, "center must have blue decal: {center_px:?}");

    let mesh = &parsed.meshes[0].primitives[0].mesh;
    let mut back_corner_count = 0usize;
    let mut front_mapped_count = 0usize;
    for tri in mesh.indices.chunks_exact(3) {
        let v0 = &mesh.vertices[tri[0] as usize];
        let v1 = &mesh.vertices[tri[1] as usize];
        let v2 = &mesh.vertices[tri[2] as usize];
        let p0 = Vec3::from_array(v0.position);
        let p1 = Vec3::from_array(v1.position);
        let p2 = Vec3::from_array(v2.position);
        let n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        if n.z < -0.2 {
            for v in [v0, v1, v2] {
                assert!(
                    (v.uv[0] - DECAL_CORNER_UV[0]).abs() < 1e-4
                        && (v.uv[1] - DECAL_CORNER_UV[1]).abs() < 1e-4,
                    "back triangle leaked decal UV: {:?}",
                    v.uv
                );
            }
            back_corner_count += 1;
        } else if n.z > 0.2 {
            assert!(v0.uv[0] > 0.007 && v0.uv[0] < 0.993);
            front_mapped_count += 1;
        }
    }
    assert!(back_corner_count > 10 && front_mapped_count > 10);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subdivided_mesh_exports_identically_with_a_triangle_budget() {
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "bake_ao": false,
        "target_triangles": 60,
        "parts": [{
            "name": "cloth",
            "geometry": {"SubdMesh": {
                "vertices": [[0.0, 0.0, 0.0], [1.0, 0.1, 0.0], [1.0, 1.0, 0.3], [0.0, 1.0, 0.0]],
                "faces": [[0, 1, 2, 3]],
                "subdivisions": 3
            }}
        }]
    }))
    .unwrap();
    let first = compile_spec(&spec).unwrap();
    assert!(first.triangle_count <= 60);
    for _ in 0..3 {
        let next = compile_spec(&spec).unwrap();
        assert!(first.glb_bytes == next.glb_bytes, "output changed across exports");
    }
}

#[test]
fn directional_decals_stay_on_their_surfaces_in_exported_glb() {
    let dir = std::env::temp_dir().join(format!("flopr_mesh_directional_decals_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let red = [240, 45, 50, 255];
    let blue = [25, 75, 245, 255];
    let gold = [230, 170, 28, 255];
    let green = [45, 210, 75, 255];
    let violet = [164, 45, 223, 255];
    let base = [28, 40, 60, 255];
    let decal = |projection, name: &str, color| {
        image::RgbaImage::from_pixel(8, 8, image::Rgba(color))
            .save(dir.join(name))
            .unwrap();
        MaterialDecalSpec {
            texture_path: name.into(),
            projection,
            rect: Some([0.08, 0.08, 0.92, 0.92]),
            center: None,
            size: None,
            rotation_deg: 0.0,
            opacity: 1.0,
        }
    };
    let mut spec = Model3DSpec {
        bake_ao: false,
        materials: BTreeMap::from([(
            "jacket".into(),
            MeshMaterialSpec {
                color: "#1c283c".into(),
                decals: vec![
                    decal(DecalProjection3D::Back, "back.png", blue),
                    decal(DecalProjection3D::Front, "front_under.png", green),
                    decal(DecalProjection3D::Top, "top.png", gold),
                    decal(DecalProjection3D::Right, "right.png", violet),
                    decal(DecalProjection3D::Front, "front.png", red),
                    decal(DecalProjection3D::Left, "left.png", green),
                ],
                ..Default::default()
            },
        )]),
        parts: vec![ModelPartSpec {
            name: "jacket".into(),
            material: "jacket".into(),
            geometry: PartGeometrySpec::Extrude {
                polygon: vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
                depth: 2.0,
                bevel: 0.0,
                bevel_steps: 0,
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let compiled = compile_spec_with_root(&spec, Some(&dir)).unwrap();
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
    spec.materials.get_mut("jacket").unwrap().decals.clear();
    assert_eq!(compiled.triangle_count, compile_spec(&spec).unwrap().triangle_count);
    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    assert_eq!(parsed.textures.len(), 1);
    let tex = image::load_from_memory(&parsed.textures[0].bytes)
        .unwrap()
        .into_rgba8();
    assert_eq!(
        tex.dimensions(),
        (
            crate::decal::DECAL_CANVAS_SIZE * 3,
            crate::decal::DECAL_CANVAS_SIZE * 2
        )
    );
    let mesh = &parsed.meshes[0].primitives[0].mesh;
    for tri in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|idx| &mesh.vertices[idx as usize]);
        let [p0, p1, p2] = [a, b, c].map(|v| Vec3::from_array(v.position));
        let normal = (p1 - p0).cross(p2 - p0).normalize();
        let expected = match normal.to_array() {
            [0.0, 0.0, 1.0] => red,
            [0.0, 0.0, -1.0] => blue,
            [1.0, 0.0, 0.0] => violet,
            [-1.0, 0.0, 0.0] => green,
            [0.0, 1.0, 0.0] => gold,
            [0.0, -1.0, 0.0] => base,
            _ => panic!("unexpected face normal {normal:?}"),
        };
        let u = (a.uv[0] + b.uv[0] + c.uv[0]) / 3.0;
        let v = (a.uv[1] + b.uv[1] + c.uv[1]) / 3.0;
        assert_eq!(
            tex.get_pixel((u * tex.width() as f32) as u32, (v * tex.height() as f32) as u32).0,
            expected,
            "face normal {normal:?}",
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn world_coords_skeleton_skinning_subd_symmetry_and_presets_work() {
    let mut materials = BTreeMap::new();
    materials.insert(
        String::from("hero"),
        MeshMaterialSpec {
            color: String::from("#47cbd0"),
            emissive: Some(String::from("#2288aa")),
            emissive_strength: 1.8,
            toon_steps: 4,
            rim_strength: 0.7,
            rim_color: [0.6, 0.95, 1.0],
            double_sided: true,
            ..Default::default()
        },
    );
    let skeleton = vec![
        BoneSpec {
            name: String::from("pelvis"),
            parent: None,
            head: [0.0, 0.8, 0.0],
            tail: [0.0, 1.0, 0.0],
            radius: 0.22,
        },
        BoneSpec {
            name: String::from("torso"),
            parent: Some(String::from("pelvis")),
            head: [0.0, 1.0, 0.0],
            tail: [0.0, 1.45, 0.0],
            radius: 0.24,
        },
        BoneSpec {
            name: String::from("head"),
            parent: Some(String::from("torso")),
            head: [0.0, 1.48, 0.0],
            tail: [0.0, 1.82, 0.0],
            radius: 0.22,
        },
        BoneSpec {
            name: String::from("leg_l"),
            parent: Some(String::from("pelvis")),
            head: [-0.12, 0.8, 0.0],
            tail: [-0.12, 0.4, 0.0],
            radius: 0.14,
        },
        BoneSpec {
            name: String::from("leg_r"),
            parent: Some(String::from("pelvis")),
            head: [0.12, 0.8, 0.0],
            tail: [0.12, 0.4, 0.0],
            radius: 0.14,
        },
        BoneSpec {
            name: String::from("knee_l"),
            parent: Some(String::from("leg_l")),
            head: [-0.12, 0.4, 0.0],
            tail: [-0.12, 0.02, 0.0],
            radius: 0.12,
        },
        BoneSpec {
            name: String::from("knee_r"),
            parent: Some(String::from("leg_r")),
            head: [0.12, 0.4, 0.0],
            tail: [0.12, 0.02, 0.0],
            radius: 0.12,
        },
    ];

    let mut animations = BTreeMap::new();
    animations.insert(
        String::from("walk"),
        ModelAnimClipSpec {
            duration: 0.8,
            looping: true,
            tracks: Vec::new(),
            preset: Some(ModelAnimPresetSpec::WalkBiped {
                body: Some(String::from("torso")),
                left_leg: String::from("leg_l"),
                right_leg: String::from("leg_r"),
                left_arm: None,
                right_arm: None,
                stride_deg: 28.0,
                bob_height: 0.04,
                left_knee: Some(String::from("knee_l")),
                right_knee: Some(String::from("knee_r")),
                left_foot: None,
                right_foot: None,
                left_elbow: None,
                right_elbow: None,
                pelvis: Some(String::from("pelvis")),
                head: Some(String::from("head")),
                secondary_parts: vec![String::from("ribbon")],
                knee_bend_deg: 35.0,
                elbow_bend_deg: 20.0,
                secondary_deg: 10.0,
            }),
        },
    );
    animations.insert(
        String::from("jump"),
        ModelAnimClipSpec {
            duration: 0.7,
            looping: false,
            tracks: Vec::new(),
            preset: Some(ModelAnimPresetSpec::Jump {
                body: Some(String::from("pelvis")),
                left_leg: Some(String::from("leg_l")),
                right_leg: Some(String::from("leg_r")),
                left_arm: None,
                right_arm: None,
                left_knee: Some(String::from("knee_l")),
                right_knee: Some(String::from("knee_r")),
                secondary_parts: vec![String::from("ribbon")],
                jump_height: 0.35,
                tuck_deg: 28.0,
            }),
        },
    );

    let spec = Model3DSpec {
        name: String::from("SkinnedHero"),
        resolution: 18,
        anchor_to_ground: true,
        world_coords: true,
        materials,
        skeleton,
        parts: vec![
            ModelPartSpec {
                name: String::from("body_mesh"),
                position: [0.0, 1.15, 0.0],
                pivot: [0.0, 0.8, 0.0],
                material: String::from("hero"),
                skin_bind: Some(SkinBindSpec::AutoSmooth {
                    falloff: 1.0,
                    max_bones: 4,
                    bones: Vec::new(),
                }),
                geometry: PartGeometrySpec::SubdMesh {
                    vertices: vec![
                        [0.0, -0.32, 0.14],
                        [0.2, -0.32, 0.12],
                        [0.2, 0.32, 0.12],
                        [0.0, 0.32, 0.14],
                        [0.0, -0.32, -0.14],
                        [0.2, -0.32, -0.12],
                        [0.2, 0.32, -0.12],
                        [0.0, 0.32, -0.14],
                    ],
                    faces: vec![
                        vec![0, 1, 2, 3],
                        vec![1, 5, 6, 2],
                        vec![5, 4, 7, 6],
                        vec![3, 2, 6, 7],
                        vec![4, 5, 1, 0],
                    ],
                    subdivisions: 2,
                    mirror_x: true,
                    solidify: 0.0,
                    creases: Vec::new(),
                    smooth_angle_deg: 45.0,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("leg_mesh_l"),
                position: [-0.12, 0.4, 0.0],
                material: String::from("hero"),
                mirror_copy: Some(MirrorCopySpec {
                    axes: [true, false, false],
                    name: None,
                }),
                skin_bind: Some(SkinBindSpec::AutoSmooth {
                    falloff: 1.0,
                    max_bones: 4,
                    bones: Vec::new(),
                }),
                geometry: PartGeometrySpec::Sdf(Sdf3DNode::Capsule {
                    a: [0.0, 0.38, 0.0],
                    b: [0.0, -0.38, 0.0],
                    ra: 0.09,
                    rb: Some(0.07),
                }),
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("ribbon"),
                parent: Some(String::from("head")),
                position: [0.0, 0.0, 0.0],
                pivot: [0.0, 1.5, -0.1],
                material: String::from("hero"),
                geometry: PartGeometrySpec::Loft {
                    spine: vec![[0.0, 1.5, -0.1], [0.0, 1.25, -0.25], [0.0, 0.95, -0.3]],
                    radii: vec![0.08, 0.1, 0.04],
                    profile_sides: 8,
                    cap_ends: true,
                    smooth_spine: true,
                    profile: LoftProfile::Ribbon {
                        thickness_ratio: 0.18,
                    },
                    scale_xy: Vec::new(),
                    twist_deg: vec![0.0, 12.0, 24.0],
                    subdivisions: 0,
                },
                ..Default::default()
            },
        ],
        animations,
        ..Default::default()
    };

    let compiled = compile_spec(&spec).expect("compile skinned hero");
    assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);
    assert!(compiled.aabb_min[1].abs() < 0.05);

    let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
    assert_eq!(parsed.skeletons.len(), 1);
    assert_eq!(parsed.skeletons[0].joints.len(), 7);
    assert!(parsed.materials[0].material.double_sided);
    assert_eq!(parsed.materials[0].material.base_color[0] > 0.2, true);
    let prim = &parsed.meshes[0].primitives[0];
    for v in &prim.mesh.vertices {
        let sum: f32 = v.weights.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "weights not normalized: {:?}", v.weights);
    }

    let anim_state = flopr_core::Animator3D {
        current_clip: String::from("walk"),
        playing: true,
        looping: true,
        speed: 1.0,
        time: 0.2,
        ..Default::default()
    };
    let skin_mats = flopr_core::evaluate_skinning_matrices(
        &parsed.skeletons[0],
        &parsed.animations,
        Some(&anim_state),
    );
    assert_eq!(skin_mats.len(), 7);
}

#[test]
fn warnings_detect_negative_volume_floating_unparented_and_tiny_high_tri() {
    let spec = Model3DSpec {
        name: String::from("WarningProbe"),
        resolution: 12,
        smooth_iterations: 0,
        bake_ao: false,
        parts: vec![
            ModelPartSpec {
                name: String::from("torso"),
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.5, 0.6, 0.3],
                    subdivisions: 1,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("leg_l"),
                parent: None,
                position: [-0.15, -0.35, 0.0],
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.15, 0.4, 0.15],
                    subdivisions: 1,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("leg_r"),
                parent: None,
                position: [0.15, -0.35, 0.0],
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.15, 0.4, 0.15],
                    subdivisions: 1,
                },
                ..Default::default()
            },
            ModelPartSpec {
                name: String::from("floating_bead"),
                position: [2.0, 2.0, 2.0],
                scale: [1.0, 1.0, -1.0],
                geometry: PartGeometrySpec::SubdivBox {
                    size: [0.06, 0.06, 0.06],
                    subdivisions: 4,
                },
                ..Default::default()
            },
        ],
        animations: [(
            String::from("walk"),
            ModelAnimClipSpec {
                duration: 0.8,
                looping: true,
                tracks: Vec::new(),
                preset: Some(ModelAnimPresetSpec::WalkBiped {
                    body: Some(String::from("torso")),
                    left_leg: String::from("leg_l"),
                    right_leg: String::from("leg_r"),
                    left_arm: None,
                    right_arm: None,
                    stride_deg: 25.0,
                    bob_height: 0.04,
                    left_knee: None,
                    right_knee: None,
                    left_foot: None,
                    right_foot: None,
                    left_elbow: None,
                    right_elbow: None,
                    pelvis: None,
                    head: None,
                    secondary_parts: Vec::new(),
                    knee_bend_deg: 32.0,
                    elbow_bend_deg: 20.0,
                    secondary_deg: 8.0,
                }),
            },
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };

    let compiled = compile_spec(&spec).expect("compile warning probe");
    assert!(compiled.warnings.iter().any(|w| w.contains("negative signed volume")));
    assert!(compiled.warnings.iter().any(|w| w.contains("floating/disconnected")));
    assert!(compiled.warnings.iter().any(|w| w.contains("unparented limb")));
    assert!(compiled.warnings.iter().any(|w| w.contains("excessive triangles")));
}

#[test]
fn backwards_compatibility_with_legacy_3dgame_model_specs() {
    let dir = Path::new("../../3Dgame/assets/models");
    if !dir.exists() {
        return;
    }
    let mut count = 0usize;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("ron")
            && path.to_string_lossy().ends_with(".model3d.ron")
        {
            let raw = std::fs::read_to_string(&path).unwrap();
            let spec = Model3DSpec::from_ron(&raw)
                .unwrap_or_else(|e| panic!("failed parsing {}: {e}", path.display()));
            let compiled = compile_spec(&spec)
                .unwrap_or_else(|e| panic!("failed compiling {}: {e}", path.display()));
            assert!(compiled.glb_bytes.starts_with(b"glTF"));
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn weighted_budget_preserves_feature_detail_and_legacy_defaults() {
    let mut spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "target_triangles": 400,
        "parts": [
            {"name":"face","detail_weight":3,"geometry":{"Sdf":{"Sphere":{"radius":0.3}}}},
            {"name":"button","geometry":{"Sdf":{"Sphere":{"radius":0.3}}}}
        ]
    })).unwrap();
    let counts = |spec: &Model3DSpec| {
        let model = compile_spec(spec).unwrap();
        let asset = flopr_core::parse_gltf_bytes(&model.glb_bytes, None).unwrap();
        asset.meshes.iter().map(|m| m.primitives[0].mesh.indices.len()/3).collect::<Vec<_>>()
    };
    let weighted = counts(&spec);
    assert!(weighted[0] > weighted[1] * 2 && weighted.iter().sum::<usize>() <= 400);
    spec.parts[0].detail_weight = 1;
    assert_eq!(counts(&spec), [200, 200]);
}

#[test]
fn character_budget_accounts_for_repeated_and_mirrored_details() {
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "character": true,
        "target_triangles": 3000,
        "anchor_to_ground": true,
        "parts": [
            {"name": "body", "geometry": {"Sdf": {"Ellipsoid": {"radii": [0.35, 0.5, 0.24]}}}},
            {"name": "fastener_l", "position": [-0.17, -0.2, 0.22],
             "repeat": {"Linear": {"count": 8, "offset": [0.0, 0.05, 0.0], "merge": true}},
             "mirror_copy": {"axes": [true, false, false]},
             "geometry": {"Sdf": {"Sphere": {"radius": 0.02}}}}
        ]
    }))
    .unwrap();
    let compiled = compile_spec(&spec).unwrap();
    let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    let counts: Vec<_> = asset.meshes.iter().map(|m| m.primitives[0].mesh.indices.len() / 3).collect();

    assert_eq!(counts.len(), 3);
    assert_eq!(counts.iter().sum::<usize>(), compiled.triangle_count);
    assert_eq!(counts[1], counts[2]);
    assert!(counts[0] > 4 * (counts[1] / 8) && (2_400..=3_000).contains(&compiled.triangle_count), "{counts:?}");
}

#[test]
fn simplified_sdf_sphere_shades_using_source_surface_normals() {
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "target_triangles": 64,
        "parts": [{"geometry": {"Sdf": {"Sphere": {"radius": 0.5}}}, "name": "sphere"}]
    }))
    .unwrap();
    let compiled = compile_spec(&spec).unwrap();
    let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    let mesh = &asset.meshes[0].primitives[0].mesh;
    assert!(mesh.vertices.iter().all(|v| {
        let radial = Vec3::from_array(v.position).normalize();
        radial.dot(Vec3::from_array(v.normal)) > 0.999
    }));
}

#[test]
fn export_warns_when_mesh_minimums_exceed_target() {
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "target_triangles": 24,
        "parts": [{"name": "tile",
                   "repeat": {"Linear": {"count": 4, "offset": [2.0, 0.0, 0.0]}},
                   "geometry": {"SubdivBox": {"size": [1.0, 1.0, 1.0], "subdivisions": 1}}}]
    }))
    .unwrap();
    let compiled = compile_spec(&spec).unwrap();
    assert!(compiled.warnings.iter().any(|warning| warning.contains("(target 24)")));
}

#[test]
fn merged_radial_repeats_preserve_copy_placement() {
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "parts": [{"name": "stud", "position": [0.7, 0.1, 0.3], "pivot": [0.1, 0.05, 0.1],
                   "rotation_deg": [23.0, 50.0, 0.0], "scale": [0.5, 1.0, 2.0],
                   "repeat": {"Radial": {"count": 8, "radius": 0.4}},
                   "geometry": {"SubdivBox": {"size": [0.1, 0.1, 0.1], "subdivisions": 1}}}]
    }))
    .unwrap();
    let mut part = spec.parts[0].clone();
    let raw = build_part_raw(&spec, &part);
    let places = |parts: &[(ModelPartSpec, RawMesh3D, PartExtraData)], world_coords| {
        parts
            .iter()
            .flat_map(|(part, mesh, _)| {
                let transform = repeat_mesh_transform(part, world_coords);
                mesh.positions.iter().map(move |&p| transform.transform_point3(Vec3::from_array(p)))
            })
            .collect::<Vec<_>>()
    };
    for world_coords in [false, true] {
        let separate = expand_repeat_part(&part, raw.clone(), PartExtraData::default(), world_coords);
        let Some(RepeatSpec::Radial { merge, .. }) = &mut part.repeat else { unreachable!() };
        *merge = true;
        let combined = expand_repeat_part(&part, raw.clone(), PartExtraData::default(), world_coords);
        let Some(RepeatSpec::Radial { merge, .. }) = &mut part.repeat else { unreachable!() };
        *merge = false;
        let separate = places(&separate, world_coords);
        let merged = places(&combined, world_coords);
        assert_eq!(separate.len(), merged.len());
        assert!(separate.iter().zip(merged).all(|(a, b)| a.distance(b) < 1e-5));
    }
}

#[test]
fn biped_support_transfer_and_ankle_angles_survive_export() {
    let part = |name: &str, parent: Option<&str>| serde_json::json!({
        "name":name, "parent":parent, "geometry":{"SubdivBox":{"size":[0.1,0.2,0.1]}}
    });
    let spec: Model3DSpec = serde_json::from_value(serde_json::json!({
        "character":true,
        "parts":[part("root",None),part("leg_l",Some("root")),part("shin_l",Some("leg_l")),part("foot_l",Some("shin_l")),
                 part("leg_r",Some("root")),part("shin_r",Some("leg_r")),part("foot_r",Some("shin_r"))],
        "animations":{"walk":{"duration":1.0,"preset":{"kind":"walk_biped","body":"root","left_leg":"leg_l","right_leg":"leg_r",
            "left_knee":"shin_l","right_knee":"shin_r","left_foot":"foot_l","right_foot":"foot_r"}}}
    })).unwrap();
    let model=compile_spec(&spec).unwrap();
    let asset=flopr_core::parse_gltf_bytes(&model.glb_bytes,None).unwrap();
    assert!(asset.character);
    let pose=|t| asset.evaluate_nodes(Some(&flopr_core::Animator3D { current_clip:"walk".into(), time:t, looping:false, ..Default::default() }));
    let axis=|m: glam::Mat4| m.transform_vector3(glam::Vec3::Z).normalize();
    let start=pose(0.0);
    let half=pose(0.5);
    let end=pose(1.0);
    for (left,right) in [(1,4),(2,5),(3,6)] {
        assert!(axis(start[left]).distance(axis(half[right])) < 1e-4);
        assert!(axis(start[left]).distance(axis(end[left])) < 1e-4);
    }
    let stance=pose(0.125);
    assert!(axis(stance[3]).distance(glam::Vec3::Z) < 1e-4);
    assert!(axis(stance[3]).distance(axis(stance[6])) > 0.15);
}

#[test]
fn cross_part_contact_ao_occludes_under_overlapping_bangs_without_crushing_to_black() {
    let ron = r##"(
        character: true,
        bake_ao: true,
        world_coords: true,
        materials: {
            "face": (color: "#ffffff", diffuse_wrap: 0.5),
            "hair": (color: "#f2c88c", diffuse_wrap: 0.5),
        },
        parts: [
            (
                name: "head",
                position: (0.0, 1.0, 0.0),
                material: "face",
                geometry: StylizedHead(width: 0.44, height: 0.36, depth: 0.36, sides: 24, rings: 12),
            ),
            (
                name: "bangs",
                parent: Some("head"),
                position: (0.0, 1.0, 0.0),
                material: "hair",
                geometry: HairLayer(
                    skull_radii: (0.23, 0.19, 0.19),
                    azimuth_start_deg: -45.0,
                    azimuth_end_deg: 45.0,
                    strands: 5,
                    root_y_frac: 0.55,
                    length: 0.18,
                    strand_width: 0.08,
                    thickness: 0.035,
                    cap_crown: false,
                ),
            ),
        ],
    )"##;
    let compiled = compile_ron_to_glb(ron).unwrap();
    let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    let head = &asset.meshes[0].primitives[0].mesh;
    let mut upper_front_ao = Vec::new();
    let mut chin_ao = Vec::new();
    for v in &head.vertices {
        let ao = v.color[0];
        assert!(ao >= 0.33 && ao <= 1.01, "AO out of soft floor range: {ao}");
        if v.position[2] > 0.10 && v.position[1] > 0.03 {
            upper_front_ao.push(ao);
        }
        if v.position[2] > 0.08 && v.position[1] < -0.09 {
            chin_ao.push(ao);
        }
    }
    let min_forehead = upper_front_ao.iter().copied().fold(1.0_f32, f32::min);
    let avg_chin = chin_ao.iter().sum::<f32>() / chin_ao.len().max(1) as f32;
    assert!(
        min_forehead < 0.85 && avg_chin > min_forehead + 0.10,
        "expected cross-part contact AO under bangs (min_forehead={min_forehead}, avg_chin={avg_chin})"
    );
}

#[test]
fn surface_and_socket_attach_work_with_world_coords_and_mirror_copy() {
    let ron = r##"(
        character: true,
        world_coords: true,
        anchor_to_ground: false,
        materials: {
            "skin": (color: "#ffe3cc", roughness: 0.65, diffuse_wrap: 0.5),
            "hair": (color: "#f2c794", roughness: 0.72, diffuse_wrap: 0.5),
            "shirt": (color: "#ffffff", roughness: 0.84, diffuse_wrap: 0.5),
        },
        parts: [
            (
                name: "head",
                position: (0.0, 0.90, 0.0),
                material: "skin",
                geometry: StylizedHead(width: 0.44, height: 0.36, depth: 0.36, sides: 24, rings: 12),
            ),
            (
                name: "eyes_sclera",
                parent: Some("head"),
                attach: Some(Socket(target: Some("head"), anchor: Front, offset: (0.0, 0.0, -0.02))),
                material: "shirt",
                geometry: EyePair(spacing: 0.16, eye_width: 0.12, eye_height: 0.09, eye_depth: 0.03, sides: 10, rings: 5, subdivisions: 0, part_mode: Sclera),
            ),
            (
                name: "ear_l",
                parent: Some("head"),
                attach: Some(Surface(
                    target: Some("head"),
                    azimuth_deg: 40.0,
                    elevation_deg: 48.0,
                    offset: -0.01,
                    align_normal: true,
                )),
                mirror_copy: "x",
                material: "hair",
                geometry: AnimalEar(width: 0.14, height: 0.16, depth: 0.07),
            ),
            (
                name: "torso",
                position: (0.0, 0.6, 0.0),
                material: "shirt",
                geometry: SubdivBox(size: (0.28, 0.34, 0.20), subdivisions: 1),
            ),
            (
                name: "sleeve_l",
                parent: Some("torso"),
                attach: Some(Socket(target: Some("torso"), anchor: TopLeft, offset: (-0.01, -0.04, 0.0))),
                pivot: (0.0, 0.08, 0.0),
                rotation_deg: (0.0, 0.0, 40.0),
                material: "shirt",
                geometry: Lathe(points: [(0.05, 0.08), (0.08, -0.08)], segments: 12, cap_bottom: false, cap_top: false, thickness: 0.012),
            ),
            (
                name: "hand_l",
                parent: Some("sleeve_l"),
                attach: Some(Socket(target: Some("sleeve_l"), anchor: Bottom, offset: (0.0, -0.03, 0.0))),
                material: "skin",
                geometry: Sdf(Sphere(radius: 0.05)),
                resolution: Some(10),
            ),
        ],
    )"##;
    let compiled = compile_ron_to_glb(ron).unwrap();
    assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);
    let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    let globals = asset.evaluate_nodes(None);
    let idx = |name: &str| asset.nodes.iter().position(|n| n.name == name).unwrap();
    let ear_l_pos = globals[idx("ear_l")].transform_point3(glam::Vec3::ZERO);
    let ear_r_pos = globals[idx("ear_r")].transform_point3(glam::Vec3::ZERO);
    assert!(
        ear_l_pos.x > 0.06 && ear_l_pos.y > 0.98 && ear_l_pos.z > 0.04,
        "ear_l_pos={ear_l_pos:?}"
    );
    assert!((ear_l_pos.x + ear_r_pos.x).abs() < 1e-3);
    assert!((ear_l_pos.y - ear_r_pos.y).abs() < 1e-3);
    let hand_pos = globals[idx("hand_l")].transform_point3(glam::Vec3::ZERO);
    assert!(hand_pos.x > 0.20 && hand_pos.y < 0.72, "hand_pos={hand_pos:?}");
}

#[cfg(test)]
mod subd_migrated_tests {
    use crate::subd::*;
    use crate::surface_nets::signed_volume;

    fn unit_cube_cage() -> (Vec<[f32; 3]>, Vec<Vec<u32>>) {
        let verts = vec![
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, 0.5, 0.5],
            [-0.5, 0.5, 0.5],
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
        ];
        let faces = vec![
            vec![0, 1, 2, 3],
            vec![1, 5, 6, 2],
            vec![5, 4, 7, 6],
            vec![4, 0, 3, 7],
            vec![3, 2, 6, 7],
            vec![4, 5, 1, 0],
        ];
        (verts, faces)
    }

    #[test]
    fn subd_cube_subdivides_smoothly_and_respects_creases() {
        let (verts, faces) = unit_cube_cage();
        let smooth = build_subd_mesh(&verts, &faces, 2, false, 0.0, &[], 180.0);
        assert_eq!(smooth.indices.len() / 3, 192);
        let smooth_vol = signed_volume(&smooth);
        assert!(smooth_vol > 0.25 && smooth_vol < 0.45, "got {smooth_vol}");

        let all_edges = vec![
            [0, 1], [1, 2], [2, 3], [3, 0],
            [4, 5], [5, 6], [6, 7], [7, 4],
            [0, 4], [1, 5], [2, 6], [3, 7],
        ];
        let creased = build_subd_mesh(&verts, &faces, 2, false, 0.0, &all_edges, 45.0);
        assert!((signed_volume(&creased) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn subd_mirror_x_and_solidify_open_cape_produce_positive_volume() {
        let verts = vec![
            [0.0, 0.0, 0.0],
            [0.4, 0.0, 0.05],
            [0.5, 0.5, 0.1],
            [0.0, 0.5, 0.05],
        ];
        let faces = vec![vec![0, 1, 2, 3]];
        let cape = build_subd_mesh(&verts, &faces, 2, true, 0.04, &[], 45.0);
        assert!(signed_volume(&cape) > 0.01);
        assert!(cape.positions.iter().any(|p| p[0] < -0.35));
        assert!(cape.positions.iter().any(|p| p[0] > 0.35));
    }

    #[test]
    fn modifiers_pipeline_works_on_raw_mesh() {
        let (verts, faces) = unit_cube_cage();
        let mut mesh = build_subd_mesh(&verts, &faces, 1, false, 0.0, &[], 180.0);
        apply_mesh_modifiers(
            &mut mesh,
            &[
                MeshModifierSpec::Taper { factor: -0.4, axis: String::from("y") },
                MeshModifierSpec::Bend { angle_deg: 25.0, axis: String::from("x") },
                MeshModifierSpec::Weld { epsilon: 1e-4 },
                MeshModifierSpec::CreaseNormals { angle_deg: 50.0 },
            ],
        );
        assert!(signed_volume(&mesh) > 0.25);
        assert_eq!(mesh.positions.len(), mesh.normals.len());
    }

    #[test]
    fn subdivide_modifier_works_on_solidified_lathe_and_raw_mesh() {
        let ron = r#"(
            parts: [
                (
                    name: "sleeve",
                    material: "default",
                    geometry: Lathe(
                        points: [(0.06, 0.1), (0.09, -0.1)],
                        segments: 12,
                        cap_bottom: false,
                        cap_top: false,
                        thickness: 0.015,
                    ),
                    modifiers: [Subdivide(levels: 1, crease_angle_deg: 180.0)],
                ),
            ],
        )"#;
        let compiled = crate::compile_ron_to_glb(ron).unwrap();
        assert!(compiled.triangle_count > 100);
        assert!(compiled.warnings.is_empty(), "{:?}", compiled.warnings);

        let (verts, faces) = unit_cube_cage();
        let mut raw = build_subd_mesh(&verts, &faces, 0, false, 0.0, &[], 180.0);
        apply_mesh_modifier(
            &mut raw,
            &MeshModifierSpec::Subdivide { levels: 1, crease_angle_deg: 180.0 },
        );
        assert!(signed_volume(&raw) > 0.35);
    }
}

#[test]
fn humanoid_body_auto_rig_garment_and_conform_surface_compile_cleanly() {
    let ron = r##"(
        character: true,
        auto_rig: true,
        world_coords: true,
        anchor_to_ground: true,
        materials: {
            "skin": (color: "#f2c6aa", roughness: 0.65, diffuse_wrap: 0.45),
            "top": (color: "#386898", roughness: 0.82, pattern: Fabric),
            "pants": (color: "#2b3242", roughness: 0.84, pattern: Fabric),
            "boots": (color: "#4a3228", roughness: 0.55, pattern: Leather),
            "sclera": (color: "#ffffff", roughness: 0.25),
            "iris": (color: "#2a5c88", roughness: 0.22),
            "hair": (color: "#3d2a22", roughness: 0.72),
        },
        parts: [
            (name: "body", material: "skin", geometry: HumanoidBody(archetype: Stylized, height: 1.65, hand_style: Mitten)),
            (name: "shirt", parent: Some("body"), material: "top", geometry: Garment(kind: Top(sleeve_length: 0.45), fit_target: Some("body"))),
            (name: "pants", parent: Some("body"), material: "pants", geometry: Garment(kind: Pants(length: 0.90), fit_target: Some("body"))),
            (name: "boots", parent: Some("body"), material: "boots", geometry: Garment(kind: Boot(height: 0.22), fit_target: Some("body"))),
            (name: "eyes_sclera", parent: Some("body"), attach: Some(Socket(target: Some("body"), socket_name: Some("FaceFront"), offset: (0.0, 0.01, -0.02))), material: "sclera", geometry: EyePair(spacing: 0.075, eye_width: 0.048, eye_height: 0.036, eye_depth: 0.016, sides: 10, rings: 5, subdivisions: 0, part_mode: Sclera)),
            (name: "eyes_iris", parent: Some("eyes_sclera"), attach: Some(ConformSurface(target: Some("eyes_sclera"), surface_offset: 0.001)), material: "iris", geometry: EyePair(spacing: 0.075, eye_width: 0.048, eye_height: 0.036, eye_depth: 0.016, iris_width: 0.024, iris_height: 0.028, sides: 10, rings: 4, subdivisions: 0, part_mode: Iris)),
            (name: "hair", parent: Some("body"), attach: Some(Socket(target: Some("body"), socket_name: Some("HeadTop"), offset: (0.0, -0.10, 0.0))), material: "hair", geometry: HairLayer(skull_radii: (0.11, 0.13, 0.12), strands: 8, style: ShortCrop)),
        ],
        animations: {
            "walk": (
                duration: 0.9,
                preset: Some((kind: "walk_biped", body: Some("pelvis"), left_leg: "thigh_l", right_leg: "thigh_r", left_knee: Some("shin_l"), right_knee: Some("shin_r"), left_foot: Some("foot_l"), right_foot: Some("foot_r"), left_arm: Some("upper_arm_l"), right_arm: Some("upper_arm_r"), left_elbow: Some("forearm_l"), right_elbow: Some("forearm_r"), head: Some("head"))),
            ),
        },
    )"##;
    let compiled = compile_ron_to_glb(ron).unwrap();
    assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);
    assert_eq!(compiled.animation_clips, vec!["walk"]);
    let asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).unwrap();
    assert!(!asset.skeletons.is_empty());
    assert!(asset.skeletons[0].joints.len() >= 19);
    assert!(!asset.animations.is_empty());
    let iris_mesh = asset.meshes.iter().find(|m| m.name == "eyes_iris").unwrap();
    let iris_v_y = iris_mesh.primitives[0].mesh.vertices[0].position[1];
    assert!(iris_v_y > 1.2, "eyes_iris dropped below head height: y={iris_v_y}");
}
