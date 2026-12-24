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
        name: String::from("chalice"),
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
    let cube_id = world.spawn_from_data(cube);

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

    for i in 0..2 {
        let mut bulb = EntityData::new_empty(0, "Dormant bulb");
        bulb.transform.position = [0.0, 5.0, 5.5];
        bulb.light3d = Some(flopr_core::Light3D {
            kind: flopr_core::LightKind3D::Point { range: 15.0 },
            color: if i == 0 { [0.0; 3] } else { [1.0; 3] },
            intensity: if i == 0 { 1.0 } else { 0.0 },
            cast_shadows: true,
            enabled: true,
            ..Default::default()
        });
        world.spawn_from_data(bulb);
    }
    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let delta = img_s.pixels().zip(img.pixels())
        .map(|(a, b)| a[0].abs_diff(b[0]))
        .max().unwrap();
    eprintln!("Spot floor: light={luma_lit_max}, shadow={luma_shadow_min}, dormant bulb delta={delta}");
    assert!(delta <= 2, "inactive bulbs displaced a spotlight shadow: max delta={delta}");

    // A closed sphere casts from its nearest surface in both material modes.
    let mut sphere = world.get_entity_data(cube_id).unwrap();
    sphere.transform.position[1] = 0.55;
    sphere.mesh.as_mut().unwrap().kind = MeshKind::Sphere;
    let mut render_sphere = |double_sided: bool| {
        sphere.material3d.as_mut().unwrap().double_sided = double_sided;
        world.update_entity_data(sphere.clone()).unwrap();
        let png = renderer
            .render_to_png(&device, &queue, &world, 320, 240, RenderOptions::default())
            .unwrap();
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let single = render_sphere(false);
    let double = render_sphere(true);
    let leaks = single
        .pixels()
        .zip(double.pixels())
        .filter(|(a, b)| a[0].saturating_sub(b[0]) > 25)
        .count();
    eprintln!("Sphere shadow: {leaks} bright pixels relative to double-sided reference");
    assert!(leaks < 16, "contact shadow contains a light leak: {leaks} pixels");
}

#[test]
fn solid_black_sky_has_no_studio_reflections_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.0; 3];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 0.0;
    world.env3d.ibl_intensity = 1.0;
    world.env3d.shadows_enabled = false;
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
        roughness: 0.25,
        metallic: 0.9,
        clearcoat: 0.8,
        ..Default::default()
    });
    world.spawn_from_data(floor);


    let png = renderer
        .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let peak = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).max().unwrap();
    eprintln!("Solid black environment: peak channel={peak}");
    assert!(peak <= 3, "unexpected energy in black environment: peak={peak}");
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

#[test]
fn mesh_cache_hot_reloads_modified_glb_and_invalidates_embedded_textures_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("glb_hot_reload");
    let red_png = make_solid_png([230, 35, 35, 255]);
    let blue_png = make_solid_png([35, 65, 235, 255]);
    let glb_path = dir.join("prop.glb");
    std::fs::write(
        &glb_path,
        build_quad_glb([1.0, 1.0, 1.0, 1.0], Some(&red_png), [1.0, 1.0, 1.0, 1.0], true),
    )
    .unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sun_direction = [0.0, -0.2, -1.0];
    world.env3d.sun_intensity = 2.2;
    world.env3d.ambient_intensity = 0.5;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 3.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut prop = EntityData::new_empty(0, "Prop");
    prop.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some(String::from("prop.glb")),
        ..Default::default()
    });
    world.spawn_from_data(prop);

    let first_png = renderer
        .render_to_png(&device, &queue, &world, 64, 64, RenderOptions::default())
        .unwrap();
    let first_px = image::load_from_memory(&first_png)
        .unwrap()
        .to_rgba8()
        .get_pixel(32, 32)
        .0;
    assert!(
        first_px[0] > first_px[2] + 60,
        "expected initial red GLB render, got {first_px:?}"
    );

    std::fs::write(
        &glb_path,
        build_quad_glb([1.0, 1.0, 1.0, 1.0], Some(&blue_png), [0.99, 1.0, 1.0, 1.0], true),
    )
    .unwrap();

    let second_png = renderer
        .render_to_png(&device, &queue, &world, 64, 64, RenderOptions::default())
        .unwrap();
    let second_px = image::load_from_memory(&second_png)
        .unwrap()
        .to_rgba8()
        .get_pixel(32, 32)
        .0;
    assert!(
        second_px[2] > second_px[0] + 60,
        "expected hot-reloaded blue GLB render, got {second_px:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn make_half_masked_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(32, 32);
    for y in 0..32 {
        for x in 0..32 {
            let alpha = if x < 16 { 255 } else { 0 };
            img.put_pixel(x, y, image::Rgba([220, 220, 220, alpha]));
        }
    }
    let mut bytes = Vec::new();
    let mut cur = std::io::Cursor::new(&mut bytes);
    img.write_to(&mut cur, image::ImageFormat::Png).unwrap();
    bytes
}

#[test]
fn alpha_masked_card_casts_cutout_shadow_not_solid_rect_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("alpha_masked_shadow");
    std::fs::write(dir.join("half_mask.png"), make_half_masked_png()).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.05, 0.05, 0.06];
    world.env3d.sun_direction = [0.0, -1.0, -0.15];
    world.env3d.sun_color = [1.0, 1.0, 1.0];
    world.env3d.sun_intensity = 3.2;
    world.env3d.ambient_intensity = 0.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.shadows_enabled = true;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 5.5, 7.0];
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
    floor.transform.scale = [14.0, 1.0, 14.0];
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

    let mut cutout = EntityData::new_empty(0, "CutoutCard");
    cutout.transform.position = [0.0, 2.8, 0.0];
    cutout.transform.scale = [3.0, 1.0, 3.0];
    cutout.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    cutout.material3d = Some(Material3D {
        albedo_texture: Some(String::from("half_mask.png")),
        alpha_mode: AlphaMode3D::Mask { cutoff: 0.5 },
        double_sided: true,
        unlit: true,
        ..Default::default()
    });
    world.spawn_from_data(cutout);

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let img = image::load_from_memory(&png).unwrap().to_rgba8();

    let mut left_min = 255u16;
    let mut right_min = 255u16;
    for y in 52..72 {
        for x in 55..75 {
            let p = img.get_pixel(x, y).0;
            left_min = left_min.min((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
        for x in 85..105 {
            let p = img.get_pixel(x, y).0;
            right_min = right_min.min((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
    }
    assert!(
        right_min > left_min + 45,
        "expected cutout shadow on left floor (left_min={left_min}) and lit right floor (right_min={right_min})"
    );
}

#[test]
fn ortho3d_camera_preserves_size_across_depth_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.0, 0.0, 0.0];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 1.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "OrthoCam");
    cam.transform.position = [0.0, 0.0, 10.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Ortho3D {
            ortho_height: 6.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    for (name, x, z) in [("NearCube", -2.0_f32, 2.0_f32), ("FarCube", 2.0_f32, -10.0_f32)] {
        let mut cube = EntityData::new_empty(0, name);
        cube.transform.position = [x, 0.0, z];
        cube.transform.scale = [1.5, 1.5, 1.5];
        cube.mesh = Some(Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        cube.material3d = Some(Material3D {
            base_color: [0.95, 0.35, 0.2, 1.0],
            unlit: true,
            ..Default::default()
        });
        world.spawn_from_data(cube);
    }

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();

    let count_lit_rows = |x_range: std::ops::Range<u32>| -> usize {
        (0..120u32)
            .filter(|&y| {
                x_range
                    .clone()
                    .any(|x| img.get_pixel(x, y).0[0] > 120)
            })
            .count()
    };
    let near_rows = count_lit_rows(0..80);
    let far_rows = count_lit_rows(80..160);
    assert!(
        near_rows >= 20 && near_rows.abs_diff(far_rows) <= 1,
        "expected equal screen height in Ortho3D across depths, got near_rows={near_rows}, far_rows={far_rows}"
    );
}

#[test]
fn lit_billboard3d_receives_light_and_casts_cutout_shadow_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("lit_billboard3d_shadow");
    std::fs::write(dir.join("half_mask.png"), make_half_masked_png()).unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.02, 0.02, 0.03];
    world.env3d.sun_direction = [0.0, -0.65, -0.76];
    world.env3d.sun_color = [1.0, 1.0, 1.0];
    world.env3d.sun_intensity = 3.5;
    world.env3d.ambient_intensity = 0.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.shadows_enabled = true;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 4.2, 4.8];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.6, -0.8],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut floor = EntityData::new_empty(0, "Floor");
    floor.transform.scale = [16.0, 1.0, 16.0];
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

    let mut bb_ent = EntityData::new_empty(0, "PaperStandee");
    bb_ent.transform.position = [0.0, 0.0, 0.0];
    bb_ent.billboard3d = Some(flopr_core::Billboard3D {
        size: [2.4, 2.2],
        color: [0.95, 0.6, 0.4, 1.0],
        texture: Some(String::from("half_mask.png")),
        pixel_art: true,
        facing: Some(flopr_core::BillboardFacing3D::Fixed),
        pivot: [0.5, 0.0],
        unlit: false,
        cast_shadows: true,
        receive_shadows: true,
        alpha_cutoff: 0.5,
        ..Default::default()
    });
    world.spawn_from_data(bb_ent);

    let lit_png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let lit_img = image::load_from_memory(&lit_png).unwrap().to_rgba8();

    let mut left_floor_min = 255u16;
    let mut right_floor_max = 0u16;
    for y in 42..64 {
        for x in 55..74 {
            let p = lit_img.get_pixel(x, y).0;
            left_floor_min = left_floor_min.min((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
        for x in 86..105 {
            let p = lit_img.get_pixel(x, y).0;
            right_floor_max = right_floor_max.max((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
    }
    assert!(
        right_floor_max > left_floor_min + 45,
        "expected cutout shadow behind opaque left billboard half (left_floor_min={left_floor_min}, right_floor_max={right_floor_max})"
    );

    let mut lit_card_max = 0u16;
    for y in 66..95 {
        for x in 56..76 {
            let p = lit_img.get_pixel(x, y).0;
            lit_card_max = lit_card_max.max((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
    }

    world.env3d.sun_intensity = 0.0;
    let dark_png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let dark_img = image::load_from_memory(&dark_png).unwrap().to_rgba8();

    let mut dark_card_max = 0u16;
    for y in 66..95 {
        for x in 56..76 {
            let p = dark_img.get_pixel(x, y).0;
            dark_card_max = dark_card_max.max((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3);
        }
    }
    assert!(
        lit_card_max > dark_card_max + 60,
        "expected lit Billboard3D to respond to directional light (lit={lit_card_max}, dark={dark_card_max})"
    );
}

#[test]
fn custom_shader3d_fragment_hook_and_builtin_and_invalid_fallback_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir = temp_test_dir("custom_shader3d");
    let custom_wgsl = r#"
fn custom_fragment(in: CustomFragIn) -> vec4<f32> {
    let tint = mat.shader_params.rgb;
    let boost = max(mat.shader_params.a, 1.0);
    return vec4<f32>(tint * boost, 1.0);
}
"#;
    std::fs::write(dir.join("custom.wgsl"), custom_wgsl).unwrap();
    std::fs::write(dir.join("broken.wgsl"), "not valid wgsl syntax @@@").unwrap();

    let mut world = EngineWorld::new();
    world.project_root = Some(dir.clone());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.02, 0.02, 0.02];
    world.env3d.sun_intensity = 1.0;
    world.env3d.ambient_intensity = 0.2;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 1.2, 6.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 50.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut custom_cube = EntityData::new_empty(0, "CustomHookCube");
    custom_cube.transform.position = [-1.8, 0.0, 0.0];
    custom_cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    custom_cube.material3d = Some(Material3D {
        shader: Some(String::from("custom.wgsl")),
        shader_params: [0.05, 0.9, 0.1, 1.5],
        ..Default::default()
    });
    world.spawn_from_data(custom_cube);

    let mut holo_cube = EntityData::new_empty(0, "HoloCube");
    holo_cube.transform.position = [0.0, 0.0, 0.0];
    holo_cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    holo_cube.material3d = Some(Material3D {
        base_color: [0.1, 0.7, 1.0, 1.0],
        alpha_mode: AlphaMode3D::Blend,
        shader: Some(String::from("builtin:hologram")),
        shader_params: [14.0, 2.0, 2.0, 0.9],
        ..Default::default()
    });
    world.spawn_from_data(holo_cube);

    let mut fallback_cube = EntityData::new_empty(0, "BrokenShaderCube");
    fallback_cube.transform.position = [1.8, 0.0, 0.0];
    fallback_cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    fallback_cube.material3d = Some(Material3D {
        base_color: [0.95, 0.1, 0.1, 1.0],
        unlit: true,
        shader: Some(String::from("broken.wgsl")),
        ..Default::default()
    });
    world.spawn_from_data(fallback_cube);

    let png = renderer
        .render_to_png(&device, &queue, &world, 160, 120, RenderOptions::default())
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let img = image::load_from_memory(&png).unwrap().to_rgba8();

    let mut left_green_max = 0u8;
    for y in 40..85 {
        for x in 20..55 {
            let p = img.get_pixel(x, y).0;
            if p[1] > p[0] + 60 && p[1] > p[2] + 60 {
                left_green_max = left_green_max.max(p[1]);
            }
        }
    }
    assert!(
        left_green_max > 140,
        "expected custom_fragment green output on left cube (left_green_max={left_green_max})"
    );

    let mut center_blue_max = 0u8;
    for y in 40..85 {
        for x in 65..95 {
            let p = img.get_pixel(x, y).0;
            if p[2] > p[0] + 20 {
                center_blue_max = center_blue_max.max(p[2]);
            }
        }
    }
    assert!(
        center_blue_max > 50,
        "expected builtin:hologram blue output in center (center_blue_max={center_blue_max})"
    );

    let mut right_red_max = 0u8;
    for y in 40..85 {
        for x in 105..140 {
            let p = img.get_pixel(x, y).0;
            if p[0] > p[1] + 80 {
                right_red_max = right_red_max.max(p[0]);
            }
        }
    }
    assert!(
        right_red_max > 140,
        "expected broken.wgsl to fall back cleanly to unlit red PBR (right_red_max={right_red_max})"
    );
}

#[test]
fn camera_render_target_displays_live_3d_feed_on_screen_mesh_headless() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_horizon_color = [0.1, 0.02, 0.02];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 1.0;
    world.env3d.ibl_intensity = 0.0;
    world.env3d.tonemap = flopr_core::TonemapMode3D::None;

    for i in 0..4 {
        let mut unused = EntityData::new_empty(0, "2D feed");
        unused.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            active: true,
            render_target: Some(format!("unused_{i}")),
            ..Default::default()
        });
        world.spawn_from_data(unused);
    }
    let mut sec_cam = EntityData::new_empty(0, "SecurityCam");
    sec_cam.transform.position = [100.0, 2.0, 5.0];
    sec_cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [100.0, 0.0, 0.0],
        },
        active: true,
        render_target: Some(String::from("security")),
        render_target_size: [128, 128],
        ..Default::default()
    });
    world.spawn_from_data(sec_cam);

    let mut green_cube = EntityData::new_empty(0, "GreenSubject");
    green_cube.transform.position = [100.0, 0.0, 0.0];
    green_cube.transform.scale = [3.0, 3.0, 3.0];
    green_cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    green_cube.material3d = Some(Material3D {
        base_color: [0.05, 0.95, 0.1, 1.0],
        unlit: true,
        ..Default::default()
    });
    world.spawn_from_data(green_cube);

    let mut main_cam = EntityData::new_empty(0, "MainCam");
    main_cam.transform.position = [0.0, 0.0, 3.5];
    main_cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(main_cam);

    let mut monitor = EntityData::new_empty(0, "MonitorCard");
    monitor.transform.position = [0.0, 0.0, 0.0];
    monitor.billboard3d = Some(flopr_core::Billboard3D {
        size: [2.2, 2.2],
        facing: Some(flopr_core::BillboardFacing3D::Fixed),
        unlit: false,
        cast_shadows: false,
        receive_shadows: false,
        ..Default::default()
    });
    monitor.material3d = Some(Material3D {
        albedo_texture: Some(String::from("rt:security")),
        unlit: true,
        ..Default::default()
    });
    world.spawn_from_data(monitor);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let c = img.get_pixel(64, 64).0;
    assert!(
        c[1] > c[0].saturating_add(60) && c[1] > c[2].saturating_add(60) && c[1] > 120,
        "expected monitor center pixel to display green RTT feed, got {c:?}"
    );
}

#[test]
fn procedural_mesh_renders_and_updates_without_disk() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 0.0, 3.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let quad = flopr_core::MeshData3D {
        vertices: vec![
            flopr_core::MeshVertex3D {
                position: [-1.0, -1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0, 1.0],
                ..Default::default()
            },
            flopr_core::MeshVertex3D {
                position: [1.0, -1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [1.0, 1.0],
                ..Default::default()
            },
            flopr_core::MeshVertex3D {
                position: [1.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [1.0, 0.0],
                ..Default::default()
            },
            flopr_core::MeshVertex3D {
                position: [-1.0, 1.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0, 0.0],
                ..Default::default()
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    let key = world.register_proc_mesh_3d("live_quad", quad);
    assert_eq!(key, "proc:live_quad");

    let mut ent = EntityData::new_empty(0, "ProcQuad");
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        color: [0.95, 0.2, 0.15, 1.0],
        unlit: true,
        asset_path: Some(key),
        ..Default::default()
    });
    ent.material3d = Some(Material3D {
        base_color: [0.95, 0.2, 0.15, 1.0],
        unlit: true,
        double_sided: true,
        ..Default::default()
    });
    world.spawn_from_data(ent);

    let png1 = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let img1 = image::load_from_memory(&png1).unwrap().to_rgba8();
    let c1 = img1.get_pixel(64, 64).0;
    assert!(
        c1[0] > c1[1].saturating_add(60) && c1[0] > c1[2].saturating_add(60),
        "expected red procedural quad center pixel, got {c1:?}"
    );

    let tiny = flopr_core::MeshData3D {
        vertices: vec![
            flopr_core::MeshVertex3D {
                position: [-0.05, -0.05, 0.0],
                normal: [0.0, 0.0, 1.0],
                ..Default::default()
            },
            flopr_core::MeshVertex3D {
                position: [0.05, -0.05, 0.0],
                normal: [0.0, 0.0, 1.0],
                ..Default::default()
            },
            flopr_core::MeshVertex3D {
                position: [0.0, 0.05, 0.0],
                normal: [0.0, 0.0, 1.0],
                ..Default::default()
            },
        ],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    world.register_proc_mesh_3d("live_quad", tiny);
    let png2 = renderer
        .render_to_png(&device, &queue, &world, 128, 128, RenderOptions::default())
        .unwrap();
    let img2 = image::load_from_memory(&png2).unwrap().to_rgba8();
    let corner_before = img1.get_pixel(44, 44).0;
    let corner_after = img2.get_pixel(44, 44).0;
    assert!(
        corner_before[0] > corner_before[2].saturating_add(60),
        "expected old quad to cover (44,44), got {corner_before:?}"
    );
    assert!(
        corner_after[0] < corner_before[0].saturating_sub(40),
        "expected updated tiny mesh to uncover (44,44), before={corner_before:?} after={corner_after:?}"
    );
}
