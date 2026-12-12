use crate::render3d::material_gpu::{merge_gltf_material, resolve_asset_submesh_material};
use crate::{RenderOptions, SceneRenderer};
use flopr_core::{
    AlphaMode3D, Animator3D, Camera, CameraMode, EngineWorld, EntityData, GltfMaterialEntry,
    Material3D, Mesh3D, MeshKind, TonemapMode3D, ViewMode,
};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use std::path::PathBuf;

fn make_solid_png(rgba: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(4, 4, Rgba(rgba));
    let mut out = Vec::new();
    let enc = PngEncoder::new(&mut out);
    enc.write_image(img.as_raw(), 4, 4, image::ExtendedColorType::Rgba8)
        .unwrap();
    out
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

fn build_quad_glb(
    vertex_color: [f32; 4],
    albedo_png: Option<&[u8]>,
    base_factor: [f32; 4],
    double_sided: bool,
) -> Vec<u8> {
    let positions: [f32; 12] = [
        -1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0,
    ];
    let normals: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let uvs: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let mut colors = [0.0_f32; 16];
    for i in 0..4 {
        colors[i * 4..i * 4 + 4].copy_from_slice(&vertex_color);
    }
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];

    let mut bin = Vec::new();
    let (pos_off, pos_len) = push_f32s(&mut bin, &positions);
    let (nrm_off, nrm_len) = push_f32s(&mut bin, &normals);
    let (uv_off, uv_len) = push_f32s(&mut bin, &uvs);
    let (col_off, col_len) = push_f32s(&mut bin, &colors);
    let (idx_off, idx_len) = push_u16s(&mut bin, &indices);

    let mut bv_json = format!(
        concat!(
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}},",
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}},",
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}},",
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}},",
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}}}"
        ),
        pos_off, pos_len, nrm_off, nrm_len, uv_off, uv_len, col_off, col_len, idx_off, idx_len
    );

    let (tex_extra, pbr_tex_extra) = if let Some(png) = albedo_png {
        let (img_off, img_len) = push_bytes(&mut bin, png);
        bv_json.push_str(&format!(
            ",{{\"buffer\":0,\"byteOffset\":{img_off},\"byteLength\":{img_len}}}"
        ));
        (
            String::from(",\"images\":[{\"bufferView\":5,\"mimeType\":\"image/png\"}],\"textures\":[{\"source\":0}]"),
            String::from(",\"baseColorTexture\":{\"index\":0}"),
        )
    } else {
        (String::new(), String::new())
    };
    let ds_str = if double_sided { "true" } else { "false" };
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
            "\"materials\":[{{\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},{}],\"metallicFactor\":0.0,\"roughnessFactor\":0.5{}}},\"doubleSided\":{}}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2,\"COLOR_0\":3}},\"indices\":4,\"material\":0,\"mode\":4}}]}}],",
            "\"nodes\":[{{\"mesh\":0}}],",
            "\"scenes\":[{{\"nodes\":[0]}}],\"scene\":0",
            "{}}}"
        ),
        bin.len(),
        bv_json,
        base_factor[0],
        base_factor[1],
        base_factor[2],
        base_factor[3],
        pbr_tex_extra,
        ds_str,
        tex_extra
    );

    pack_glb(json_str, bin)
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("flopr_render_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn material_merge_preserves_glb_textures_and_applies_stylization() {
    let glb_entry = GltfMaterialEntry {
        material: Material3D {
            base_color: [0.88, 0.72, 0.56, 1.0],
            metallic: 0.85,
            roughness: 0.24,
            alpha_mode: AlphaMode3D::Mask { cutoff: 0.42 },
            double_sided: true,
            toon_steps: 2,
            rim_strength: 0.3,
            rim_color: [1.0, 0.5, 0.2],
            ..Default::default()
        },
        albedo_tex_index: Some(0),
        normal_tex_index: Some(1),
        mr_tex_index: Some(2),
        ao_tex_index: Some(3),
        emissive_tex_index: Some(4),
    };

    let stylize_override = Material3D {
        toon_steps: 4,
        rim_strength: 0.9,
        rim_color: [0.2, 0.8, 1.0],
        unlit: true,
        ..Default::default()
    };
    let (merged, emb) = merge_gltf_material(&glb_entry, &stylize_override);
    assert_eq!(merged.base_color, [0.88, 0.72, 0.56, 1.0]);
    assert_eq!(emb, [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(merged.alpha_mode, AlphaMode3D::Mask { cutoff: 0.42 });
    assert!(merged.double_sided);
    assert!((merged.metallic - 0.85).abs() < 1e-5);
    assert!((merged.roughness - 0.24).abs() < 1e-5);
    assert_eq!(merged.toon_steps, 4);
    assert!((merged.rim_strength - 0.9).abs() < 1e-5);
    assert_eq!(merged.rim_color, [0.2, 0.8, 1.0]);
    assert!(merged.unlit);

    let mr_override = Material3D {
        metallic: 0.9,
        roughness: 0.2,
        ..Default::default()
    };
    let (chalice_merged, chalice_emb) = merge_gltf_material(&glb_entry, &mr_override);
    assert_eq!(chalice_emb[0], Some(0));
    assert!((chalice_merged.metallic - 0.9).abs() < 1e-5);
    assert!((chalice_merged.roughness - 0.2).abs() < 1e-5);
    assert_eq!(chalice_merged.toon_steps, 2);

    let full_color_override = Material3D {
        base_color: [0.9, 0.1, 0.1, 1.0],
        ..Default::default()
    };
    let (replaced, replaced_emb) =
        resolve_asset_submesh_material(Some(&full_color_override), Some(&glb_entry), false);
    assert_eq!(replaced.base_color, [0.9, 0.1, 0.1, 1.0]);
    assert_eq!(replaced_emb, [None; 5]);

    let full_tex_override = Material3D {
        albedo_texture: Some(String::from("custom.png")),
        ..Default::default()
    };
    let (_, tex_replaced_emb) =
        resolve_asset_submesh_material(Some(&full_tex_override), Some(&glb_entry), false);
    assert_eq!(tex_replaced_emb, [None; 5]);
}

#[test]
fn vertex_color_linear_ao_not_double_gamma_crushed() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("linear_vcol");
    let glb = build_quad_glb([0.5, 0.5, 0.5, 1.0], None, [1.0, 1.0, 1.0, 1.0], true);
    std::fs::write(dir.join("quad.glb"), glb).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.tonemap = TonemapMode3D::None;
    world.env3d.exposure = 1.0;
    world.post_process.bloom_intensity = 0.0;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 2.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut ent = EntityData::new_empty(0, "Quad");
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("quad.glb")),
        unlit: true,
        ..Default::default()
    });
    world.spawn_from_data(ent);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let px = img.get_pixel(64, 64).0;
    assert!(
        px[0] > 165 && px[0] < 210,
        "expected linear 0.5 encoded to ~187 sRGB without double-gamma crush, got {px:?}"
    );
}

#[test]
fn entity_material3d_stylize_preserves_embedded_glb_texture_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("preserve_tex");
    let red_png = make_solid_png([220, 30, 30, 255]);
    let glb = build_quad_glb(
        [1.0, 1.0, 1.0, 1.0],
        Some(&red_png),
        [1.0, 1.0, 1.0, 1.0],
        true,
    );
    std::fs::write(dir.join("textured.glb"), glb).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sun_direction = [0.0, -0.2, -1.0];

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 2.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut ent = EntityData::new_empty(0, "StylizedAsset");
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("textured.glb")),
        ..Default::default()
    });
    ent.material3d = Some(Material3D {
        toon_steps: 3,
        rim_strength: 0.7,
        rim_color: [0.2, 0.85, 1.0],
        ..Default::default()
    });
    world.spawn_from_data(ent);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let px = img.get_pixel(64, 64).0;
    assert!(
        px[0] > 140 && px[1] < 95 && px[2] < 95,
        "expected embedded red texture preserved with toon override, got {px:?}"
    );
}

#[test]
fn double_sided_backface_toon_lighting_renders_cleanly_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("backface_toon");
    let glb = build_quad_glb([1.0, 1.0, 1.0, 1.0], None, [0.85, 0.25, 0.05, 1.0], true);
    std::fs::write(dir.join("ds_quad.glb"), glb).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sun_direction = [0.0, 0.0, 1.0];
    world.env3d.sun_intensity = 1.8;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, -2.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut ent = EntityData::new_empty(0, "BackfaceQuad");
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("ds_quad.glb")),
        ..Default::default()
    });
    ent.material3d = Some(Material3D {
        toon_steps: 4,
        rim_strength: 0.6,
        double_sided: true,
        ..Default::default()
    });
    world.spawn_from_data(ent);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let px = img.get_pixel(64, 64).0;
    assert!(
        px[0] > 160 && px[0] > px[2].saturating_add(80),
        "expected backface double-sided toon quad lit warmly, got {px:?}"
    );
}

fn build_skinned_non_joint_ancestor_glb() -> Vec<u8> {
    let positions: [f32; 12] = [
        -0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.5, 0.5, 0.0, -0.5, 0.5, 0.0,
    ];
    let normals: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let uvs: [f32; 8] = [0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let joints: [u8; 16] = [0; 16];
    let mut weights = [0.0_f32; 16];
    for i in 0..4 {
        weights[i * 4] = 1.0;
    }
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let ibm: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let anim_times: [f32; 2] = [0.0, 1.0];
    let anim_trans: [f32; 6] = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0];

    let mut bin = Vec::new();
    let bvs = [
        push_f32s(&mut bin, &positions),
        push_f32s(&mut bin, &normals),
        push_f32s(&mut bin, &uvs),
        push_bytes(&mut bin, &joints),
        push_f32s(&mut bin, &weights),
        push_u16s(&mut bin, &indices),
        push_f32s(&mut bin, &ibm),
        push_f32s(&mut bin, &anim_times),
        push_f32s(&mut bin, &anim_trans),
    ];

    let bv_json: String = bvs
        .iter()
        .map(|(off, len)| format!("{{\"buffer\":0,\"byteOffset\":{off},\"byteLength\":{len}}}"))
        .collect::<Vec<_>>()
        .join(",");

    let json_str = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\"}},",
            "\"buffers\":[{{\"byteLength\":{}}}],",
            "\"bufferViews\":[{}],",
            "\"accessors\":[",
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",\"min\":[-0.5,-0.5,0],\"max\":[0.5,0.5,0]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":3,\"componentType\":5121,\"count\":4,\"type\":\"VEC4\"}},",
            "{{\"bufferView\":4,\"componentType\":5126,\"count\":4,\"type\":\"VEC4\"}},",
            "{{\"bufferView\":5,\"componentType\":5123,\"count\":6,\"type\":\"SCALAR\"}},",
            "{{\"bufferView\":6,\"componentType\":5126,\"count\":1,\"type\":\"MAT4\"}},",
            "{{\"bufferView\":7,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]}},",
            "{{\"bufferView\":8,\"componentType\":5126,\"count\":2,\"type\":\"VEC3\"}}",
            "],",
            "\"materials\":[{{\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.1,0.9,0.2,1.0],\"metallicFactor\":0.0,\"roughnessFactor\":0.5}},\"extensions\":{{\"KHR_materials_unlit\":{{}}}}}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2,\"JOINTS_0\":3,\"WEIGHTS_0\":4}},\"indices\":5,\"material\":0,\"mode\":4}}]}}],",
            "\"skins\":[{{\"joints\":[2],\"inverseBindMatrices\":6}}],",
            "\"nodes\":[",
            "{{\"name\":\"ArmatureRoot\",\"children\":[1,2]}},",
            "{{\"name\":\"SkinnedMesh\",\"mesh\":0,\"skin\":0}},",
            "{{\"name\":\"HipJoint\"}}",
            "],",
            "\"animations\":[{{\"name\":\"ShiftRight\",\"channels\":[{{\"sampler\":0,\"target\":{{\"node\":0,\"path\":\"translation\"}}}}],\"samplers\":[{{\"input\":7,\"interpolation\":\"LINEAR\",\"output\":8}}]}}],",
            "\"scenes\":[{{\"nodes\":[0]}}],\"scene\":0}}"
        ),
        bin.len(),
        bv_json
    );

    pack_glb(json_str, bin)
}

#[test]
fn skinned_mesh_animated_non_joint_ancestor_and_bone_override_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("skinned_ancestor");
    std::fs::write(dir.join("rig.glb"), build_skinned_non_joint_ancestor_glb()).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 4.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    let cam_id = world.spawn_from_data(cam);

    let mut rig = EntityData::new_empty(0, "Rig");
    rig.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("rig.glb")),
        unlit: true,
        ..Default::default()
    });
    rig.animator3d = Some(Animator3D {
        current_clip: String::from("ShiftRight"),
        playing: false,
        looping: false,
        time: 0.0,
        ..Default::default()
    });
    let rig_id = world.spawn_from_data(rig);

    let png_t0 = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let px_t0 = image::load_from_memory(&png_t0)
        .unwrap()
        .to_rgba8()
        .get_pixel(64, 64)
        .0;
    assert!(
        px_t0[1] > 180 && px_t0[0] < 120,
        "expected green skinned quad at origin at t=0, got {px_t0:?}"
    );

    if let Some(&ent) = world.id_to_entity.get(&rig_id)
        && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
    {
        anim.time = 1.0;
    }
    if let Some(&ent) = world.id_to_entity.get(&cam_id) {
        if let Ok(mut tr) = world.ecs.get::<&mut flopr_core::Transform>(ent) {
            tr.position = [2.0, 0.0, 4.0];
        }
        if let Ok(mut cam_c) = world.ecs.get::<&mut Camera>(ent) {
            cam_c.mode = CameraMode::Perspective3D {
                fov_deg: 45.0,
                target: [2.0, 0.0, 0.0],
            };
        }
    }
    let png_t1 = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let px_t1 = image::load_from_memory(&png_t1)
        .unwrap()
        .to_rgba8()
        .get_pixel(64, 64)
        .0;
    assert!(
        px_t1[1] > 180 && px_t1[0] < 120,
        "expected green skinned quad moved to x=2 via non-joint ancestor animation, got {px_t1:?}"
    );

    if let Some(&ent) = world.id_to_entity.get(&rig_id)
        && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
    {
        anim.time = 0.0;
        anim.set_bone_translation("HipJoint", [-2.0, 0.0, 0.0]);
    }
    if let Some(&ent) = world.id_to_entity.get(&cam_id) {
        if let Ok(mut tr) = world.ecs.get::<&mut flopr_core::Transform>(ent) {
            tr.position = [-2.0, 0.0, 4.0];
        }
        if let Ok(mut cam_c) = world.ecs.get::<&mut Camera>(ent) {
            cam_c.mode = CameraMode::Perspective3D {
                fov_deg: 45.0,
                target: [-2.0, 0.0, 0.0],
            };
        }
    }
    let png_ov = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let px_ov = image::load_from_memory(&png_ov)
        .unwrap()
        .to_rgba8()
        .get_pixel(64, 64)
        .0;
    assert!(
        px_ov[1] > 180 && px_ov[0] < 120,
        "expected green skinned quad moved to x=-2 via bone override, got {px_ov:?}"
    );
}

#[test]
fn toon_shadow_tint_and_inverted_hull_outline_render_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_top_color = [0.85, 0.90, 0.95];
    world.env3d.sky_horizon_color = [0.85, 0.90, 0.95];
    world.env3d.sky_ground_color = [0.85, 0.90, 0.95];
    world.env3d.sun_direction = [-1.0, 0.0, 0.0];
    world.env3d.sun_intensity = 2.2;
    world.env3d.shadows_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 2.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 40.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut sphere = EntityData::new_empty(0, "ToonSphere");
    sphere.mesh = Some(Mesh3D {
        kind: MeshKind::Sphere,
        ..Default::default()
    });
    sphere.material3d = Some(Material3D {
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.9,
        toon_steps: 2,
        shadow_color: Some([0.35, 0.55, 0.95]),
        outline_width: 0.05,
        outline_color: [0.08, 0.04, 0.06],
        ..Default::default()
    });
    world.spawn_from_data(sphere);

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 160, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let lit_px = img.get_pixel(95, 80).0;
    let shadow_px = img.get_pixel(58, 80).0;
    assert!(
        lit_px[0] > 180 && lit_px[1] > 180 && lit_px[2] > 180,
        "expected bright lit cel band on right side, got {lit_px:?}"
    );
    assert!(
        shadow_px[2] > shadow_px[0].saturating_add(30),
        "expected blue-tinted cel shadow on left side, got {shadow_px:?}"
    );
    let has_outline_pixel = (0..160).any(|x| {
        let p = img.get_pixel(x, 80).0;
        p[0] < 70 && p[1] < 70 && p[2] < 70
    });
    assert!(has_outline_pixel, "expected dark inverted-hull outline pixels at silhouette");
}

#[test]
fn clay_vinyl_wrap_shading_renders_smooth_luminous_gradient_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_top_color = [0.65, 0.70, 0.78];
    world.env3d.sky_horizon_color = [0.65, 0.70, 0.78];
    world.env3d.sky_ground_color = [0.65, 0.70, 0.78];
    world.env3d.sun_direction = [-1.0, 0.0, 0.0];
    world.env3d.sun_intensity = 2.4;
    world.env3d.ambient_intensity = 0.56;
    world.env3d.ibl_intensity = 0.78;
    world.env3d.shadows_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 2.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 40.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut sphere = EntityData::new_empty(0, "ClaySphere");
    sphere.mesh = Some(Mesh3D {
        kind: MeshKind::Sphere,
        ..Default::default()
    });
    sphere.material3d = Some(Material3D {
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.48,
        toon_steps: 0,
        diffuse_wrap: 0.55,
        shadow_color: Some([0.74, 0.79, 0.88]),
        outline_width: 0.0,
        ..Default::default()
    });
    world.spawn_from_data(sphere);

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 160, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let lit_px = img.get_pixel(98, 80).0;
    let mid_px = img.get_pixel(80, 80).0;
    let shadow_px = img.get_pixel(56, 80).0;
    assert!(
        lit_px[0] > 205 && lit_px[1] > 205 && lit_px[2] > 205,
        "expected luminous white lit clay side, got {lit_px:?}"
    );
    assert!(
        mid_px[0] < lit_px[0] && mid_px[0] > shadow_px[0],
        "expected smooth wrap gradient across terminator: lit={lit_px:?} mid={mid_px:?} shadow={shadow_px:?}"
    );
    assert!(
        shadow_px[0] > 140 && shadow_px[2] > shadow_px[0].saturating_add(8),
        "expected airy cool-tinted white shadow instead of dark gray, got {shadow_px:?}"
    );
}

#[test]
fn agx_neutral_tonemap_and_clearcoat_subsurface_sheen_render_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d = flopr_core::Environment3D::from_preset("studio").unwrap();
    world.env3d.shadows_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 2.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 40.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut sphere = EntityData::new_empty(0, "CoatedVelvetSphere");
    sphere.mesh = Some(Mesh3D {
        kind: MeshKind::Sphere,
        ..Default::default()
    });
    sphere.material3d = Some(Material3D {
        base_color: [0.85, 0.55, 0.45, 1.0],
        roughness: 0.65,
        clearcoat: 0.9,
        clearcoat_roughness: 0.08,
        subsurface: 0.75,
        subsurface_color: [1.0, 0.28, 0.18],
        sheen: 0.65,
        ..Default::default()
    });
    let sid = world.spawn_from_data(sphere);

    let agx_png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let agx_img = image::load_from_memory(&agx_png).unwrap().to_rgba8();
    let center_px = agx_img.get_pixel(64, 64).0;
    assert!(
        center_px[0] > 40 && center_px[0] >= center_px[2],
        "expected warm lit sphere under AgX studio, got {center_px:?}"
    );

    world.env3d.tonemap = TonemapMode3D::Neutral;
    let neutral_png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    assert_ne!(agx_png, neutral_png);

    let _ = sid;
}

#[test]
fn instancing_batches_identical_opaque_meshes_into_single_draw_call() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 6.0, 14.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let shared_mat = Material3D {
        base_color: [0.78, 0.36, 0.24, 1.0],
        roughness: 0.65,
        pattern: flopr_core::MaterialPattern3D::Brick,
        ..Default::default()
    };
    for gx in -2..=2 {
        for gz in -2..=2 {
            let mut cube = EntityData::new_empty(0, format!("Cube_{gx}_{gz}"));
            cube.transform.position = [gx as f32 * 1.6, 0.0, gz as f32 * 1.6];
            cube.mesh = Some(Mesh3D {
                kind: MeshKind::Cube,
                ..Default::default()
            });
            cube.material3d = Some(shared_mat.clone());
            world.spawn_from_data(cube);
        }
    }

    let png = renderer
        .render_to_png(&device, &queue, &world, 192, 192, RenderOptions::default())
        .unwrap();
    assert!(!png.is_empty());
    let (draw_calls, instances) = renderer.last_3d_batch_stats();
    assert_eq!(draw_calls, 1, "expected 25 cubes batched into 1 draw call, got {draw_calls}");
    assert_eq!(instances, 25, "expected 25 visible instances, got {instances}");
}

#[test]
fn terrain3d_and_procedural_pbr_pattern_render_non_empty() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.cloud_coverage = 0.55;
    world.env3d.horizon_haze = 0.45;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 10.0, 22.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 2.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut ter = EntityData::new_empty(0, "MountainValley");
    ter.terrain3d = Some(flopr_core::Terrain3D {
        width: 80.0,
        depth: 80.0,
        height_scale: 12.0,
        resolution_x: 32,
        resolution_z: 32,
        preset: flopr_core::TerrainPreset3D::AlpineValley,
        ..Default::default()
    });
    world.spawn_from_data(ter);

    let mut emitter = EntityData::new_empty(0, "Sparks");
    emitter.transform.position = [0.0, 2.0, 0.0];
    emitter.particles3d = Some(flopr_core::ParticleEmitter3D {
        emitting: true,
        rate: 30.0,
        ..Default::default()
    });
    world.spawn_from_data(emitter);
    world.step_physics_3d(1.0 / 60.0);

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let ground_px = img.get_pixel(80, 95).0;
    let sky_px = img.get_pixel(80, 12).0;
    assert_ne!(ground_px, sky_px, "expected terrain silhouette distinct from sky");
}

#[test]
fn spot_light_local_shadow_occludes_floor_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.02, 0.02, 0.03];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 0.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.shadows_enabled = true;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 5.5, 6.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut floor = EntityData::new_empty(0, "Floor");
    floor.transform.scale = [12.0, 1.0, 12.0];
    floor.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    floor.material3d = Some(Material3D {
        base_color: [0.85, 0.85, 0.85, 1.0],
        roughness: 0.9,
        ..Default::default()
    });
    world.spawn_from_data(floor);

    let mut cube = EntityData::new_empty(0, "Occluder");
    cube.transform.position = [-0.6, 1.35, 0.0];
    cube.transform.scale = [1.1, 1.1, 1.1];
    cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    cube.material3d = Some(Material3D::default());
    world.spawn_from_data(cube);

    let mut spot = EntityData::new_empty(0, "Spot");
    spot.transform.position = [-0.6, 5.2, 0.0];
    spot.transform.rotation_deg = [-90.0, 0.0, 0.0];
    spot.light3d = Some(flopr_core::Light3D {
        kind: flopr_core::LightKind3D::Spot {
            range: 20.0,
            inner_cone_deg: 28.0,
            outer_cone_deg: 50.0,
        },
        color: [1.0, 1.0, 1.0],
        intensity: 8.0,
        cast_shadows: true,
        enabled: true,
        ..Default::default()
    });
    world.spawn_from_data(spot);

    let png_shadowed = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let img_s = image::load_from_memory(&png_shadowed).unwrap().to_rgba8();

    let mut luma_lit_max = 0u16;
    let mut luma_shadow_min = 255u16;
    for x in 25..135 {
        let p = img_s.get_pixel(x, 82).0;
        let l = (p[0] as u16 + p[1] as u16 + p[2] as u16) / 3;
        luma_lit_max = luma_lit_max.max(l);
        luma_shadow_min = luma_shadow_min.min(l);
    }
    assert!(
        luma_lit_max > 80 && luma_lit_max > luma_shadow_min + 45,
        "expected spot shadow contrast on floor, got lit_max={luma_lit_max}, shadow_min={luma_shadow_min}"
    );
}

#[test]
fn area_light_illuminates_surface_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.0, 0.0, 0.0];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 0.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 3.0, 5.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut floor = EntityData::new_empty(0, "Floor");
    floor.transform.scale = [10.0, 1.0, 10.0];
    floor.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    floor.material3d = Some(Material3D {
        base_color: [0.9, 0.9, 0.9, 1.0],
        roughness: 0.35,
        ..Default::default()
    });
    world.spawn_from_data(floor);

    let mut area = EntityData::new_empty(0, "Softbox");
    area.transform.position = [0.0, 2.5, 0.0];
    area.transform.rotation_deg = [-90.0, 0.0, 0.0];
    area.light3d = Some(flopr_core::Light3D {
        kind: flopr_core::LightKind3D::Area {
            width: 3.0,
            height: 2.0,
            range: 16.0,
            double_sided: true,
        },
        color: [0.4, 0.9, 1.0],
        intensity: 6.0,
        ..Default::default()
    });
    world.spawn_from_data(area);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 96, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let px = img.get_pixel(64, 60).0;
    assert!(
        px[2] > 70 && px[2] > px[0] + 15,
        "expected area light cyan illumination on floor, got {px:?}"
    );
}

#[test]
fn cinematic_dof_volumetric_height_fog_and_color_grading_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d = flopr_core::Environment3D::from_preset("golden_hour").unwrap();
    world.env3d.dof_enabled = true;
    world.env3d.dof_focus_distance = 5.0;
    world.env3d.dof_focus_range = 2.0;
    world.env3d.dof_bokeh_radius = 6.0;
    world.env3d.volumetric_intensity = 0.45;
    world.env3d.fog_enabled = true;
    world.env3d.fog_height_falloff = 0.25;
    world.env3d.grade_saturation = 0.0;
    world.env3d.film_grain = 0.0;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 2.0, 5.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.5, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut cube = EntityData::new_empty(0, "RedCube");
    cube.transform.position = [0.0, 0.5, 0.0];
    cube.transform.scale = [2.0, 2.0, 2.0];
    cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    cube.material3d = Some(Material3D {
        base_color: [0.95, 0.12, 0.12, 1.0],
        ..Default::default()
    });
    world.spawn_from_data(cube);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 96, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let center = img.get_pixel(64, 48).0;
    assert!(
        center[0].abs_diff(center[1]) <= 3 && center[1].abs_diff(center[2]) <= 3,
        "expected desaturated grayscale output from grade_saturation=0.0, got {center:?}"
    );
}
