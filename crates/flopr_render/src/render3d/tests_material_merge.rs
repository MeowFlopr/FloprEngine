use crate::render3d::material_gpu::{
    merge_gltf_material, resolve_asset_submesh_material_indexed,
};
use crate::{RenderOptions, SceneRenderer};
use flopr_core::{
    AlphaMode3D, Animator3D, Camera, CameraMode, EngineWorld, EntityData, GltfMaterialEntry,
    Material3D, MaterialField3D, MaterialMergeMode3D, MaterialSlotOverride3D, Mesh3D, MeshKind,
    TonemapMode3D, ViewMode, linear_to_srgb, srgb_to_linear_channel,
};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn sample_entry(name: &str, base_color: [f32; 4]) -> GltfMaterialEntry {
    GltfMaterialEntry {
        name: String::from(name),
        material: Material3D {
            base_color,
            metallic: 0.85,
            roughness: 0.24,
            normal_scale: 1.4,
            ao_strength: 0.9,
            emissive: [0.4, 0.2, 0.1],
            emissive_strength: 1.5,
            alpha_mode: AlphaMode3D::Mask { cutoff: 0.42 },
            double_sided: true,
            unlit: true,
            toon_steps: 3,
            diffuse_wrap: 0.4,
            shadow_color: Some([0.3, 0.35, 0.5]),
            ..Default::default()
        },
        albedo_tex_index: Some(0),
        normal_tex_index: Some(1),
        mr_tex_index: Some(2),
        ao_tex_index: Some(3),
        emissive_tex_index: Some(4),
    }
}

#[test]
fn material_merge_tint_multiplies_linear_and_preserves_maps() {
    let left = sample_entry("RedCoat", [0.85, 0.20, 0.15, 1.0]);
    let right = sample_entry("BlueCap", [0.15, 0.30, 0.85, 1.0]);
    let tint = Material3D {
        merge_mode: MaterialMergeMode3D::Tint,
        base_color: [0.99, 1.0, 1.0, 1.0],
        set_fields: BTreeSet::from([MaterialField3D::BaseColor]),
        ..Default::default()
    };

    let (m_left, emb_left) = merge_gltf_material(&left, &tint);
    let (m_right, emb_right) = merge_gltf_material(&right, &tint);
    assert_eq!(emb_left, [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(emb_right, [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert!(m_left.base_color[0] > m_left.base_color[2] + 0.4);
    assert!(m_right.base_color[2] > m_right.base_color[0] + 0.4);

    let warm = Material3D {
        merge_mode: MaterialMergeMode3D::Tint,
        base_color: [0.5, 0.8, 0.4, 0.5],
        set_fields: BTreeSet::from([MaterialField3D::BaseColor]),
        ..Default::default()
    };
    let (m_warm, _) = merge_gltf_material(&left, &warm);
    let expected_r = linear_to_srgb(srgb_to_linear_channel(0.85) * srgb_to_linear_channel(0.5));
    assert!((m_warm.base_color[0] - expected_r).abs() < 1e-4);
    assert!((m_warm.base_color[3] - 0.5).abs() < 1e-5);
}

#[test]
fn material_merge_override_distinguishes_zero_default_white_and_clear() {
    let entry = sample_entry("Brass", [0.88, 0.72, 0.56, 1.0]);
    let ov = Material3D {
        merge_mode: MaterialMergeMode3D::Override,
        base_color: [1.0, 1.0, 1.0, 1.0],
        metallic: 0.0,
        roughness: 0.5,
        normal_texture: None,
        double_sided: false,
        unlit: false,
        shadow_color: None,
        alpha_mode: AlphaMode3D::Blend,
        set_fields: BTreeSet::from([
            MaterialField3D::BaseColor,
            MaterialField3D::Metallic,
            MaterialField3D::Roughness,
            MaterialField3D::NormalTexture,
            MaterialField3D::DoubleSided,
            MaterialField3D::Unlit,
            MaterialField3D::ShadowColor,
            MaterialField3D::AlphaMode,
        ]),
        ..Default::default()
    };
    let (merged, emb) = merge_gltf_material(&entry, &ov);
    assert_eq!(merged.base_color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(merged.metallic, 0.0);
    assert!((merged.roughness - 0.5).abs() < 1e-5);
    assert!(!merged.double_sided);
    assert!(!merged.unlit);
    assert_eq!(merged.shadow_color, None);
    assert_eq!(merged.alpha_mode, AlphaMode3D::Blend);
    assert_eq!(emb, [Some(0), None, Some(2), Some(3), Some(4)]);
    assert_eq!(merged.toon_steps, 3);
    assert!((merged.emissive_strength - 1.5).abs() < 1e-5);
}

#[test]
fn material_merge_slot_index_and_unambiguous_name() {
    let mats = vec![
        sample_entry("Trim", [0.9, 0.8, 0.2, 1.0]),
        sample_entry("Body", [0.8, 0.2, 0.2, 1.0]),
        sample_entry("Dup", [0.1, 0.2, 0.9, 1.0]),
        sample_entry("Dup", [0.2, 0.8, 0.2, 1.0]),
    ];

    let ov = Material3D {
        slot_overrides: vec![
            MaterialSlotOverride3D {
                slot_index: None,
                slot_name: Some(String::from("Trim")),
                mode: MaterialMergeMode3D::Override,
                material: Material3D {
                    merge_mode: MaterialMergeMode3D::Override,
                    roughness: 0.1,
                    set_fields: BTreeSet::from([MaterialField3D::Roughness]),
                    ..Default::default()
                },
            },
            MaterialSlotOverride3D {
                slot_index: None,
                slot_name: Some(String::from("Dup")),
                mode: MaterialMergeMode3D::Replace,
                material: Material3D {
                    merge_mode: MaterialMergeMode3D::Replace,
                    base_color: [0.0, 0.0, 0.0, 1.0],
                    ..Default::default()
                },
            },
            MaterialSlotOverride3D {
                slot_index: Some(3),
                slot_name: None,
                mode: MaterialMergeMode3D::Tint,
                material: Material3D {
                    merge_mode: MaterialMergeMode3D::Tint,
                    base_color: [0.5, 1.0, 1.0, 1.0],
                    set_fields: BTreeSet::from([MaterialField3D::BaseColor]),
                    ..Default::default()
                },
            },
        ],
        ..Default::default()
    };

    let (r0, e0) = resolve_asset_submesh_material_indexed(Some(&ov), &mats, Some(0), false);
    assert!((r0.roughness - 0.1).abs() < 1e-5);
    assert_eq!(e0[0], Some(0));

    let (r1, _) = resolve_asset_submesh_material_indexed(Some(&ov), &mats, Some(1), false);
    assert!((r1.roughness - 0.24).abs() < 1e-5);

    let (r2, _) = resolve_asset_submesh_material_indexed(Some(&ov), &mats, Some(2), false);
    assert!((r2.base_color[2] - 0.9).abs() < 1e-5);

    let (r3, e3) = resolve_asset_submesh_material_indexed(Some(&ov), &mats, Some(3), false);
    assert!(r3.base_color[0] < 0.19 && r3.base_color[1] > 0.75);
    assert_eq!(e3[0], Some(0));
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn push_f32s(buf: &mut Vec<u8>, vals: &[f32]) -> (usize, usize) {
    pad4(buf);
    let off = buf.len();
    for v in vals {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    (off, buf.len() - off)
}

fn push_u16s(buf: &mut Vec<u8>, vals: &[u16]) -> (usize, usize) {
    pad4(buf);
    let off = buf.len();
    for v in vals {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    (off, buf.len() - off)
}

fn push_bytes(buf: &mut Vec<u8>, data: &[u8]) -> (usize, usize) {
    pad4(buf);
    let off = buf.len();
    buf.extend_from_slice(data);
    (off, data.len())
}

fn pack_glb(json_str: String, mut bin: Vec<u8>) -> Vec<u8> {
    pad4(&mut bin);
    let mut json_bytes = json_str.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

fn solid_png(rgba: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(4, 4, Rgba(rgba));
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(img.as_raw(), 4, 4, image::ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn build_two_slot_skinned_glb() -> Vec<u8> {
    let left_pos: [f32; 12] = [-1.0, -0.5, 0.0, -0.05, -0.5, 0.0, -0.05, 0.5, 0.0, -1.0, 0.5, 0.0];
    let right_pos: [f32; 12] = [0.05, -0.5, 0.0, 1.0, -0.5, 0.0, 1.0, 0.5, 0.0, 0.05, 0.5, 0.0];
    let nrms: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let uvs: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let joints: [u8; 16] = [0; 16];
    let mut weights = [0.0_f32; 16];
    for i in 0..4 {
        weights[i * 4] = 1.0;
    }
    let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let ibm: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let times: [f32; 2] = [0.0, 1.0];
    let trans: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let red_tex = solid_png([235, 30, 30, 255]);
    let blue_tex = solid_png([30, 45, 235, 255]);
    let flat_nrm = solid_png([128, 128, 255, 255]);

    let mut bin = Vec::new();
    let bvs = [
        push_f32s(&mut bin, &left_pos),
        push_f32s(&mut bin, &right_pos),
        push_f32s(&mut bin, &nrms),
        push_f32s(&mut bin, &uvs),
        push_bytes(&mut bin, &joints),
        push_f32s(&mut bin, &weights),
        push_u16s(&mut bin, &idx),
        push_f32s(&mut bin, &ibm),
        push_f32s(&mut bin, &times),
        push_f32s(&mut bin, &trans),
        push_bytes(&mut bin, &red_tex),
        push_bytes(&mut bin, &blue_tex),
        push_bytes(&mut bin, &flat_nrm),
    ];
    let bv_json = bvs
        .iter()
        .map(|(o, l)| format!("{{\"buffer\":0,\"byteOffset\":{o},\"byteLength\":{l}}}"))
        .collect::<Vec<_>>()
        .join(",");

    let json_str = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\"}},",
            "\"buffers\":[{{\"byteLength\":{}}}],",
            "\"bufferViews\":[{}],",
            "\"accessors\":[",
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",\"min\":[-1,-0.5,0],\"max\":[-0.05,0.5,0]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",\"min\":[0.05,-0.5,0],\"max\":[1,0.5,0]}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":3,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":4,\"componentType\":5121,\"count\":4,\"type\":\"VEC4\"}},",
            "{{\"bufferView\":5,\"componentType\":5126,\"count\":4,\"type\":\"VEC4\"}},",
            "{{\"bufferView\":6,\"componentType\":5123,\"count\":6,\"type\":\"SCALAR\"}},",
            "{{\"bufferView\":7,\"componentType\":5126,\"count\":1,\"type\":\"MAT4\"}},",
            "{{\"bufferView\":8,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]}},",
            "{{\"bufferView\":9,\"componentType\":5126,\"count\":2,\"type\":\"VEC3\"}}",
            "],",
            "\"images\":[",
            "{{\"bufferView\":10,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":11,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":12,\"mimeType\":\"image/png\"}}",
            "],",
            "\"textures\":[{{\"source\":0}},{{\"source\":1}},{{\"source\":2}}],",
            "\"materials\":[",
            "{{\"name\":\"LeftMat\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[1,1,1,1],\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0.0,\"roughnessFactor\":0.6}},\"normalTexture\":{{\"index\":2}},\"doubleSided\":true}},",
            "{{\"name\":\"RightMat\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[1,1,1,1],\"baseColorTexture\":{{\"index\":1}},\"metallicFactor\":0.0,\"roughnessFactor\":0.6}},\"normalTexture\":{{\"index\":2}},\"doubleSided\":true}}",
            "],",
            "\"meshes\":[{{\"primitives\":[",
            "{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":2,\"TEXCOORD_0\":3,\"JOINTS_0\":4,\"WEIGHTS_0\":5}},\"indices\":6,\"material\":0,\"mode\":4}},",
            "{{\"attributes\":{{\"POSITION\":1,\"NORMAL\":2,\"TEXCOORD_0\":3,\"JOINTS_0\":4,\"WEIGHTS_0\":5}},\"indices\":6,\"material\":1,\"mode\":4}}",
            "]}}],",
            "\"skins\":[{{\"joints\":[1],\"inverseBindMatrices\":7}}],",
            "\"nodes\":[",
            "{{\"name\":\"MeshNode\",\"mesh\":0,\"skin\":0}},",
            "{{\"name\":\"Root\"}}",
            "],",
            "\"animations\":[{{\"name\":\"Idle\",\"channels\":[{{\"sampler\":0,\"target\":{{\"node\":1,\"path\":\"translation\"}}}}],\"samplers\":[{{\"input\":8,\"interpolation\":\"LINEAR\",\"output\":9}}]}}],",
            "\"scenes\":[{{\"nodes\":[0,1]}}],\"scene\":0}}"
        ),
        bin.len(),
        bv_json
    );
    pack_glb(json_str, bin)
}

#[test]
fn entity_material3d_gpu_tint_override_replace_and_instancing_isolation() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_mat_merge_gpu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("two.glb"), build_two_slot_skinned_glb()).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.tonemap = TonemapMode3D::None;
    world.env3d.shadows_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 5.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut inst_a = EntityData::new_empty(0, "InstA");
    inst_a.transform.position = [-1.4, 0.0, 0.0];
    inst_a.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("two.glb")),
        unlit: true,
        ..Default::default()
    });
    inst_a.animator3d = Some(Animator3D {
        current_clip: String::from("Idle"),
        playing: true,
        ..Default::default()
    });
    inst_a.material3d = Some(Material3D {
        merge_mode: MaterialMergeMode3D::Tint,
        base_color: [0.99, 1.0, 1.0, 1.0],
        set_fields: BTreeSet::from([MaterialField3D::BaseColor]),
        ..Default::default()
    });
    let id_a = world.spawn_from_data(inst_a);

    let mut inst_b = EntityData::new_empty(0, "InstB");
    inst_b.transform.position = [1.4, 0.0, 0.0];
    inst_b.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("two.glb")),
        unlit: true,
        ..Default::default()
    });
    world.spawn_from_data(inst_b);

    let png = renderer
        .render_to_png(&device, &queue, &world, 256, 128, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let a_left = img.get_pixel(80, 64).0;
    let a_right = img.get_pixel(105, 64).0;
    let b_left = img.get_pixel(151, 64).0;
    let b_right = img.get_pixel(176, 64).0;
    assert!(a_left[0] > a_left[2].saturating_add(80), "expected tinted InstA left red, got {a_left:?}");
    assert!(a_right[2] > a_right[0].saturating_add(80), "expected tinted InstA right blue, got {a_right:?}");
    assert!(b_left[0] > b_left[2].saturating_add(80) && b_right[2] > b_right[0].saturating_add(80));

    let mut d_a = world.get_entity_data(id_a).unwrap();
    d_a.material3d = Some(Material3D {
        slot_overrides: vec![MaterialSlotOverride3D {
            slot_index: None,
            slot_name: Some(String::from("RightMat")),
            mode: MaterialMergeMode3D::Replace,
            material: Material3D {
                merge_mode: MaterialMergeMode3D::Replace,
                base_color: [0.1, 0.9, 0.15, 1.0],
                unlit: true,
                double_sided: true,
                ..Default::default()
            },
        }],
        ..Default::default()
    });
    world.update_entity_data(d_a).unwrap();

    let png2 = renderer
        .render_to_png(&device, &queue, &world, 256, 128, RenderOptions::default())
        .unwrap();
    let img2 = image::load_from_memory(&png2).unwrap().to_rgba8();
    let a_left2 = img2.get_pixel(80, 64).0;
    let a_right2 = img2.get_pixel(105, 64).0;
    let b_right2 = img2.get_pixel(176, 64).0;
    assert!(a_left2[0] > a_left2[2].saturating_add(80), "InstA left should stay red, got {a_left2:?}");
    assert!(a_right2[1] > a_right2[0].saturating_add(80), "InstA RightMat slot should turn green, got {a_right2:?}");
    assert!(b_right2[2] > b_right2[0].saturating_add(80), "InstB right should remain blue, got {b_right2:?}");

    let mut d_a2 = world.get_entity_data(id_a).unwrap();
    d_a2.material3d = Some(Material3D {
        merge_mode: MaterialMergeMode3D::Replace,
        base_color: [0.95, 0.95, 0.95, 1.0],
        double_sided: true,
        ..Default::default()
    });
    world.update_entity_data(d_a2).unwrap();
    let png3 = renderer
        .render_to_png(&device, &queue, &world, 256, 128, RenderOptions::default())
        .unwrap();
    let img3 = image::load_from_memory(&png3).unwrap().to_rgba8();
    let a_left3 = img3.get_pixel(80, 64).0;
    let a_right3 = img3.get_pixel(105, 64).0;
    let b_left3 = img3.get_pixel(151, 64).0;
    assert!(a_left3[0].abs_diff(a_right3[0]) <= 3 && a_left3[2].abs_diff(a_right3[2]) <= 3);
    assert!(b_left3[0] > b_left3[2].saturating_add(80));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entity_material3d_gpu_alpha_emissive_toon_clay_and_maps_preserved() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf =
        std::env::temp_dir().join(format!("flopr_mat_modes_pbr_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let pos: [f32; 12] = [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0];
    let nrms: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let uvs: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let cols: [f32; 16] = [1.0; 16];
    let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut alpha_img = RgbaImage::from_pixel(4, 4, Rgba([220, 40, 40, 255]));
    alpha_img.put_pixel(0, 0, Rgba([220, 40, 40, 0]));
    let mut albedo_png = Vec::new();
    PngEncoder::new(&mut albedo_png)
        .write_image(alpha_img.as_raw(), 4, 4, image::ExtendedColorType::Rgba8)
        .unwrap();
    let em_png = solid_png([20, 240, 60, 255]);
    let mr_png = solid_png([0, 200, 0, 255]);
    let ao_png = solid_png([255, 255, 255, 255]);
    let nrm_png = solid_png([128, 128, 255, 255]);

    let mut bin = Vec::new();
    let bvs = [
        push_f32s(&mut bin, &pos),
        push_f32s(&mut bin, &nrms),
        push_f32s(&mut bin, &uvs),
        push_f32s(&mut bin, &cols),
        push_u16s(&mut bin, &idx),
        push_bytes(&mut bin, &albedo_png),
        push_bytes(&mut bin, &em_png),
        push_bytes(&mut bin, &mr_png),
        push_bytes(&mut bin, &ao_png),
        push_bytes(&mut bin, &nrm_png),
    ];
    let bv_json = bvs
        .iter()
        .map(|(o, l)| format!("{{\"buffer\":0,\"byteOffset\":{o},\"byteLength\":{l}}}"))
        .collect::<Vec<_>>()
        .join(",");
    let json_str = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\"}},",
            "\"buffers\":[{{\"byteLength\":{}}}],",
            "\"bufferViews\":[{}],",
            "\"accessors\":[",
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",\"min\":[-1,-1,0],\"max\":[1,1,0]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":3,\"componentType\":5126,\"count\":4,\"type\":\"VEC4\"}},",
            "{{\"bufferView\":4,\"componentType\":5123,\"count\":6,\"type\":\"SCALAR\"}}",
            "],",
            "\"images\":[",
            "{{\"bufferView\":5,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":6,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":7,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":8,\"mimeType\":\"image/png\"}},",
            "{{\"bufferView\":9,\"mimeType\":\"image/png\"}}",
            "],",
            "\"textures\":[{{\"source\":0}},{{\"source\":1}},{{\"source\":2}},{{\"source\":3}},{{\"source\":4}}],",
            "\"materials\":[{{\"name\":\"Mapped\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[1,1,1,1],\"baseColorTexture\":{{\"index\":0}},\"metallicRoughnessTexture\":{{\"index\":2}},\"metallicFactor\":0.0,\"roughnessFactor\":0.8}},\"normalTexture\":{{\"index\":4}},\"occlusionTexture\":{{\"index\":3}},\"emissiveTexture\":{{\"index\":1}},\"emissiveFactor\":[0,1,0],\"alphaMode\":\"MASK\",\"alphaCutoff\":0.5,\"doubleSided\":true}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2,\"COLOR_0\":3}},\"indices\":4,\"material\":0,\"mode\":4}}]}}],",
            "\"nodes\":[{{\"mesh\":0}}],",
            "\"scenes\":[{{\"nodes\":[0]}}],\"scene\":0}}"
        ),
        bin.len(),
        bv_json
    );
    std::fs::write(dir.join("mapped.glb"), pack_glb(json_str, bin)).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.tonemap = TonemapMode3D::None;
    world.env3d.shadows_enabled = false;
    world.env3d.sun_direction = [0.0, 0.0, -1.0];

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 3.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut ent = EntityData::new_empty(0, "MappedQuad");
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("mapped.glb")),
        ..Default::default()
    });
    ent.material3d = Some(Material3D {
        merge_mode: MaterialMergeMode3D::Override,
        diffuse_wrap: 0.45,
        toon_steps: 0,
        set_fields: BTreeSet::from([MaterialField3D::DiffuseWrap, MaterialField3D::ToonSteps]),
        ..Default::default()
    });
    let eid = world.spawn_from_data(ent);

    let png_clay = renderer
        .render_to_png(&device, &queue, &world, 96, 96, RenderOptions::default())
        .unwrap();
    let px_clay = image::load_from_memory(&png_clay).unwrap().to_rgba8().get_pixel(48, 48).0;
    assert!(px_clay[1] > 100 && px_clay[0] > 40, "expected green emissive + red albedo preserved in Clay override, got {px_clay:?}");

    let mut d2 = world.get_entity_data(eid).unwrap();
    d2.material3d = Some(Material3D {
        merge_mode: MaterialMergeMode3D::Override,
        toon_steps: 3,
        alpha_mode: AlphaMode3D::Blend,
        base_color: [1.0, 1.0, 1.0, 0.5],
        set_fields: BTreeSet::from([
            MaterialField3D::ToonSteps,
            MaterialField3D::AlphaMode,
            MaterialField3D::BaseColor,
        ]),
        ..Default::default()
    });
    world.update_entity_data(d2).unwrap();
    let png_toon = renderer
        .render_to_png(&device, &queue, &world, 96, 96, RenderOptions::default())
        .unwrap();
    assert!(!png_toon.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

