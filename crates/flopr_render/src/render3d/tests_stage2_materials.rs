use crate::render3d::procedural_materials::generate_pattern_textures;
use crate::{RenderOptions, SceneRenderer};
use flopr_core::{
    Camera, CameraMode, EngineWorld, EntityData, Light3D, LightKind3D, Material3D,
    MaterialPattern3D, Mesh3D, MeshKind, TonemapMode3D, ViewMode,
};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use std::path::PathBuf;
use std::time::Instant;

fn stripe_png(w: u32, h: u32) -> Vec<u8> {
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dark = x < w / 2;
            let c = if dark {
                [28, 28, 34, 255]
            } else {
                [230, 224, 212, 255]
            };
            img.put_pixel(x, y, Rgba(c));
        }
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn split_atlas_png(w: u32, h: u32) -> Vec<u8> {
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = if x < w / 2 {
                [235, 35, 35, 255]
            } else {
                [35, 70, 235, 255]
            };
            img.put_pixel(x, y, Rgba(c));
        }
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn pack_quad_glb(uvs: [f32; 8], albedo_png: &[u8]) -> Vec<u8> {
    let pad4 = |buf: &mut Vec<u8>| {
        while !buf.len().is_multiple_of(4) {
            buf.push(0);
        }
    };
    let push_f32s = |buf: &mut Vec<u8>, vals: &[f32]| -> (usize, usize) {
        pad4(buf);
        let off = buf.len();
        for v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        (off, buf.len() - off)
    };
    let push_u16s = |buf: &mut Vec<u8>, vals: &[u16]| -> (usize, usize) {
        pad4(buf);
        let off = buf.len();
        for v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        (off, buf.len() - off)
    };
    let push_bytes = |buf: &mut Vec<u8>, data: &[u8]| -> (usize, usize) {
        pad4(buf);
        let off = buf.len();
        buf.extend_from_slice(data);
        (off, data.len())
    };
    let pos: [f32; 12] = [-0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.5, 0.5, 0.0, -0.5, 0.5, 0.0];
    let nrms: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut bin = Vec::new();
    let bvs = [
        push_f32s(&mut bin, &pos),
        push_f32s(&mut bin, &nrms),
        push_f32s(&mut bin, &uvs),
        push_u16s(&mut bin, &idx),
        push_bytes(&mut bin, albedo_png),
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
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",\"min\":[-0.5,-0.5,0],\"max\":[0.5,0.5,0]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":3,\"componentType\":5123,\"count\":6,\"type\":\"SCALAR\"}}",
            "],",
            "\"images\":[{{\"bufferView\":4,\"mimeType\":\"image/png\"}}],",
            "\"textures\":[{{\"source\":0}}],",
            "\"materials\":[{{\"name\":\"Atlas\",\"doubleSided\":true,\"pbrMetallicRoughness\":{{\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0.0,\"roughnessFactor\":0.8}}}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2}},\"indices\":3,\"material\":0}}]}}],",
            "\"nodes\":[{{\"mesh\":0}}],\"scenes\":[{{\"nodes\":[0]}}],\"scene\":0}}"
        ),
        bin.len(),
        bv_json
    );
    pad4(&mut bin);
    let mut jb = json_bytes_padded(json_str);
    let total_len = 12 + 8 + jb.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.append(&mut jb);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

fn json_bytes_padded(s: String) -> Vec<u8> {
    let mut b = s.into_bytes();
    while !b.len().is_multiple_of(4) {
        b.push(b' ');
    }
    b
}

fn base_world(dir: &std::path::Path, cam_pos: [f32; 3], target: [f32; 3]) -> EngineWorld {
    let mut world = EngineWorld::new();
    world.project_root = Some(dir.to_path_buf());
    world.view_mode = ViewMode::Mode3D;
    world.env3d.ambient_intensity = 0.7;
    world.env3d.sun_intensity = 1.4;
    world.env3d.sun_direction = [-0.35, -0.85, -0.40];
    world.env3d.fog_enabled = false;
    world.env3d.tonemap = TonemapMode3D::AgX;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = cam_pos;
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D { fov_deg: 45.0, target },
        active: true,
        near: 0.1,
        far: 300.0,
        ..Default::default()
    });
    world.spawn_from_data(cam);
    world
}

fn count_row_transitions(img: &RgbaImage, y: u32, x0: u32, x1: u32) -> usize {
    let mut prev_dark = img.get_pixel(x0, y).0[0] < 120;
    let mut trans = 0usize;
    for x in (x0 + 1)..x1 {
        let dark = img.get_pixel(x, y).0[0] < 120;
        if dark != prev_dark {
            trans += 1;
            prev_dark = dark;
        }
    }
    trans
}

#[test]
fn stage2_deck_vs_deck_long_tile_size_m_identical_physical_period() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_s2_tile_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/tex")).unwrap();
    std::fs::write(dir.join("assets/tex/stripe.png"), stripe_png(64, 16)).unwrap();

    let mut w_short = base_world(&dir, [0.0, 5.5, 0.001], [0.0, 0.0, 0.0]);
    let mut short_ent = EntityData::new_empty(0, "Deck");
    short_ent.transform.position = [0.0, 0.0, 0.0];
    short_ent.transform.scale = [4.0, 1.0, 2.0];
    short_ent.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    short_ent.material3d = Some(Material3D {
        albedo_texture: Some("assets/tex/stripe.png".into()),
        tile_size_m: Some([1.0, 1.0]),
        pixel_art: true,
        unlit: true,
        ..Default::default()
    });
    w_short.spawn_from_data(short_ent);

    let mut w_long = base_world(&dir, [0.0, 5.5, 0.001], [0.0, 0.0, 0.0]);
    let mut long_ent = EntityData::new_empty(0, "DeckLong");
    long_ent.transform.position = [2.0, 0.0, 0.0];
    long_ent.transform.scale = [8.0, 1.0, 2.0];
    long_ent.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    long_ent.material3d = Some(Material3D {
        albedo_texture: Some("assets/tex/stripe.png".into()),
        tile_size_m: Some([1.0, 1.0]),
        pixel_art: true,
        unlit: true,
        ..Default::default()
    });
    w_long.spawn_from_data(long_ent);

    let p_short = renderer
        .render_to_png(&device, &queue, &w_short, 256, 128, RenderOptions::default())
        .unwrap();
    let p_long = renderer
        .render_to_png(&device, &queue, &w_long, 256, 128, RenderOptions::default())
        .unwrap();
    let i_short = image::load_from_memory(&p_short).unwrap().to_rgba8();
    let i_long = image::load_from_memory(&p_long).unwrap().to_rgba8();

    let tr_short = count_row_transitions(&i_short, 64, 80, 176);
    let tr_long = count_row_transitions(&i_long, 64, 80, 176);
    assert!(
        tr_short >= 4,
        "expected multiple metric stripe transitions across Deck overlapping region, got {tr_short}"
    );
    assert_eq!(
        tr_short, tr_long,
        "Deck ({tr_short}) and DeckLong ({tr_long}) must match stripe repeat frequency per meter"
    );

    let mut mismatch = 0usize;
    for x in 80..176 {
        let a = i_short.get_pixel(x, 64).0[0];
        let b = i_long.get_pixel(x, 64).0[0];
        if a.abs_diff(b) > 25 {
            mismatch += 1;
        }
    }
    assert!(
        mismatch <= 6,
        "Deck vs DeckLong physical tile positions shifted: {mismatch} mismatched pixels"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage2_parent_scale_child_rotation_and_moving_non_swimming() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_s2_hier_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/tex")).unwrap();
    std::fs::write(dir.join("assets/tex/stripe.png"), stripe_png(64, 16)).unwrap();

    let spawn_rig = |offset_x: f32| -> EngineWorld {
        let mut w = base_world(&dir, [offset_x, 8.0, 0.001], [offset_x, 0.0, 0.0]);
        let mut parent = EntityData::new_empty(0, "Parent");
        parent.transform.position = [offset_x, 0.0, 0.0];
        parent.transform.scale = [2.0, 1.0, 3.0];
        let pid = w.spawn_from_data(parent);

        let mut child = EntityData::new_empty(0, "RotatedDeck");
        child.parent = Some(pid);
        child.transform.rotation_deg = [0.0, 90.0, 0.0];
        child.transform.scale = [1.5, 1.0, 2.0];
        child.mesh = Some(Mesh3D {
            kind: MeshKind::Plane,
            ..Default::default()
        });
        child.material3d = Some(Material3D {
            albedo_texture: Some("assets/tex/stripe.png".into()),
            tile_size_m: Some([1.0, 1.0]),
            pixel_art: true,
            unlit: true,
            ..Default::default()
        });
        w.spawn_from_data(child);
        w
    };

    let w_a = spawn_rig(0.0);
    let w_b = spawn_rig(4.37);
    let img_a = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w_a, 256, 128, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();
    let img_b = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w_b, 256, 128, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();

    let mut max_diff = 0u8;
    for y in 40..88 {
        for x in 60..196 {
            let pa = img_a.get_pixel(x, y).0;
            let pb = img_b.get_pixel(x, y).0;
            max_diff = max_diff.max(pa[0].abs_diff(pb[0]));
        }
    }
    assert!(
        max_diff <= 2,
        "moving object swam across UVs (max pixel diff {max_diff} > 2)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage2_explicit_glb_uvs_preserved_when_tile_size_none() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_s2_glb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/models")).unwrap();
    let glb = pack_quad_glb([0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0], &split_atlas_png(32, 32));
    std::fs::write(dir.join("assets/models/atlas_quad.glb"), glb).unwrap();

    let mut w = base_world(&dir, [0.0, 0.0, 4.5], [0.0, 0.0, 0.0]);
    let mut ent = EntityData::new_empty(0, "AtlasQuad");
    ent.transform.scale = [6.0, 2.0, 1.0];
    ent.mesh = Some(Mesh3D {
        kind: MeshKind::Asset,
        asset_path: Some("assets/models/atlas_quad.glb".into()),
        unlit: true,
        ..Default::default()
    });
    ent.material3d = Some(Material3D {
        tile_size_m: None,
        pixel_art: true,
        unlit: true,
        ..Default::default()
    });
    w.spawn_from_data(ent);

    let img = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w, 256, 128, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();
    let left = img.get_pixel(88, 64).0;
    let right = img.get_pixel(168, 64).0;
    assert!(left[0] > left[2].saturating_add(100), "left should stay red, got {left:?}");
    assert!(right[2] > right[0].saturating_add(100), "right should stay blue, got {right:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage2_triplanar_works_non_swimming_and_measures_cost() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_s2_tri_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let make_scene = |offset_x: f32, triplanar: bool, count: usize| -> EngineWorld {
        let mut w = base_world(&dir, [offset_x + 3.5, 2.5, 4.5], [offset_x, 0.0, 0.0]);
        for i in 0..count {
            let mut e = EntityData::new_empty(0, &format!("Wall_{i}"));
            e.transform.position = [offset_x, 0.0, -(i as f32) * 0.25];
            e.transform.scale = [6.0, 2.0, 1.0];
            e.mesh = Some(Mesh3D {
                kind: MeshKind::Cube,
                ..Default::default()
            });
            e.material3d = Some(Material3D {
                pattern: MaterialPattern3D::Brick,
                tile_size_m: Some([1.0, 1.0]),
                triplanar,
                roughness: 0.9,
                ..Default::default()
            });
            w.spawn_from_data(e);
        }
        w
    };

    let w_t0 = make_scene(0.0, true, 1);
    let w_t1 = make_scene(5.5, true, 1);
    let img_0 = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w_t0, 256, 256, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();
    let img_1 = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w_t1, 256, 256, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();
    let mut max_diff = 0u8;
    for y in 90..170 {
        for x in 90..170 {
            max_diff = max_diff.max(img_0.get_pixel(x, y).0[0].abs_diff(img_1.get_pixel(x, y).0[0]));
        }
    }
    assert!(
        max_diff <= 2,
        "triplanar moved across translation: max pixel diff {max_diff}"
    );

    let bench_std = make_scene(0.0, false, 16);
    let bench_tri = make_scene(0.0, true, 16);
    let _ = renderer.render_to_png(&device, &queue, &bench_std, 640, 360, RenderOptions::default());
    let _ = renderer.render_to_png(&device, &queue, &bench_tri, 640, 360, RenderOptions::default());

    let t0 = Instant::now();
    for _ in 0..8 {
        let _ = renderer.render_to_png(&device, &queue, &bench_std, 640, 360, RenderOptions::default());
    }
    let std_ms = t0.elapsed().as_secs_f64() * 1000.0 / 8.0;

    let t1 = Instant::now();
    for _ in 0..8 {
        let _ = renderer.render_to_png(&device, &queue, &bench_tri, 640, 360, RenderOptions::default());
    }
    let tri_ms = t1.elapsed().as_secs_f64() * 1000.0 / 8.0;
    assert!(std_ms > 0.0 && tri_ms > 0.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage2_roughness_05_vs_10_and_fabric_calibration() {
    let fab = generate_pattern_textures(MaterialPattern3D::Fabric, 64);
    assert_eq!(fab.albedo_rgba.len(), 64 * 64 * 4);
    let mut min_r = u8::MAX;
    let mut max_r = 0u8;
    for px in fab.mr_rgba.chunks_exact(4) {
        min_r = min_r.min(px[1]);
        max_r = max_r.max(px[1]);
    }
    assert!(
        min_r >= (0.78 * 255.0) as u8 && max_r <= (0.98 * 255.0) as u8,
        "fabric roughness bytes out of calibrated range: {min_r}..={max_r}"
    );

    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut w = EngineWorld::new();
    w.view_mode = ViewMode::Mode3D;
    w.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    w.env3d.sky_top_color = [0.02, 0.02, 0.03];
    w.env3d.sky_horizon_color = [0.02, 0.02, 0.03];
    w.env3d.sky_ground_color = [0.02, 0.02, 0.03];
    w.env3d.ambient_intensity = 0.25;
    w.env3d.sun_intensity = 2.6;
    w.env3d.sun_direction = [-0.25, -0.75, -0.60];
    w.env3d.fog_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 1.0, 3.8];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 45.0,
            target: [0.0, 0.0, 0.0],
        },
        active: true,
        ..Default::default()
    });
    w.spawn_from_data(cam);

    for (name, x, rough) in [("Half", -0.85, 0.5_f32), ("Matte", 0.85, 1.0_f32)] {
        let mut s = EntityData::new_empty(0, name);
        s.transform.position = [x, 0.0, 0.0];
        s.mesh = Some(Mesh3D {
            kind: MeshKind::Sphere,
            ..Default::default()
        });
        s.material3d = Some(Material3D {
            base_color: [0.16, 0.18, 0.22, 1.0],
            roughness: rough,
            metallic: 0.0,
            ..Default::default()
        });
        w.spawn_from_data(s);
    }

    let mut fill = EntityData::new_empty(0, "SpotKey");
    fill.transform.position = [0.0, 2.2, 2.2];
    fill.light3d = Some(Light3D {
        kind: LightKind3D::Point { range: 16.0 },
        intensity: 8.0,
        color: [1.0, 0.98, 0.94],
        enabled: true,
        ..Default::default()
    });
    w.spawn_from_data(fill);

    let img = image::load_from_memory(
        &renderer
            .render_to_png(&device, &queue, &w, 256, 128, RenderOptions::default())
            .unwrap(),
    )
    .unwrap()
    .to_rgba8();
    let max_in_box = |x0: u32, x1: u32| -> u8 {
        let mut m = 0u8;
        for y in 30..98 {
            for x in x0..x1 {
                m = m.max(img.get_pixel(x, y).0[0]);
            }
        }
        m
    };
    let peak_half = max_in_box(40, 120);
    let peak_matte = max_in_box(136, 216);
    assert!(
        peak_half > peak_matte + 15,
        "roughness 0.5 ({peak_half}) must have noticeably stronger specular highlight than roughness 1.0 ({peak_matte})"
    );
}

#[test]
fn stage3_surface_preset_dry_wet_seed_and_fpk_offline_render() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let dir: PathBuf = std::env::temp_dir().join(format!("flopr_s3_gpu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets/models")).unwrap();
    let glb = pack_quad_glb([0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0], &stripe_png(32, 32));
    std::fs::write(dir.join("assets/models/packed_panel.glb"), &glb).unwrap();
    let pack_path = dir.join("game.fpk");
    flopr_core::AssetPack::pack_project_dir(&dir, &pack_path).unwrap();
    let pack = std::sync::Arc::new(flopr_core::AssetPack::from_file(&pack_path).unwrap());

    let render_preset = |renderer: &mut SceneRenderer, wet: f32, seed: u32, use_pack: bool| -> RgbaImage {
        let mut w = if use_pack {
            let mut ew = base_world(&dir, [0.0, 1.8, 3.6], [0.0, 0.3, 0.0]);
            ew.project_root = None;
            ew.asset_pack = Some(pack.clone());
            ew
        } else {
            base_world(&dir, [0.0, 1.8, 3.6], [0.0, 0.3, 0.0])
        };
        w.env3d.sun_direction = [-0.25, -0.35, -0.90];
        w.env3d.sun_intensity = 2.6;
        w.env3d.ambient_intensity = 0.22;

        let mut floor = EntityData::new_empty(0, "TileFloor");
        floor.transform.scale = [4.0, 1.0, 4.0];
        floor.mesh = Some(Mesh3D {
            kind: MeshKind::Plane,
            ..Default::default()
        });
        let mut m = Material3D {
            variation_seed: seed,
            ..Default::default()
        };
        flopr_core::apply_surface_preset(
            &mut m,
            "ceramic_tile_dry",
            Some(wet),
            Some(seed),
            None,
        )
        .unwrap();
        floor.material3d = Some(m);
        w.spawn_from_data(floor);

        let mut panel = EntityData::new_empty(0, "Panel");
        panel.transform.position = [0.0, 0.9, -0.8];
        panel.mesh = Some(Mesh3D {
            kind: MeshKind::Asset,
            asset_path: Some("assets/models/packed_panel.glb".into()),
            ..Default::default()
        });
        w.spawn_from_data(panel);

        image::load_from_memory(
            &renderer
                .render_to_png(&device, &queue, &w, 256, 128, RenderOptions::default())
                .unwrap(),
        )
        .unwrap()
        .to_rgba8()
    };

    let dry_s1 = render_preset(&mut renderer, 0.0, 1, false);
    let wet_s1 = render_preset(&mut renderer, 0.9, 1, false);
    let _ = std::fs::remove_dir_all(&dir);
    let wet_s2_pack = render_preset(&mut renderer, 0.9, 42, true);

    let mean_luma = |img: &RgbaImage| -> f32 {
        let mut sum = 0.0f32;
        for y in 72..120 {
            for x in 48..208 {
                let p = img.get_pixel(x, y).0;
                sum += p[0] as f32 + p[1] as f32 + p[2] as f32;
            }
        }
        sum / (48.0 * 160.0 * 3.0)
    };
    assert!(
        (mean_luma(&dry_s1) - mean_luma(&wet_s1)).abs() > 2.0,
        "dry ({}) and wet ({}) presets must render visually distinct",
        mean_luma(&dry_s1),
        mean_luma(&wet_s1)
    );
    let mut seed_diff = 0usize;
    for y in 72..120 {
        for x in 48..208 {
            if wet_s1.get_pixel(x, y).0[0].abs_diff(wet_s2_pack.get_pixel(x, y).0[0]) > 4 {
                seed_diff += 1;
            }
        }
    }
    assert!(
        seed_diff >= 30,
        "changing variation_seed across packed .fpk render must change local detail pixels ({seed_diff})"
    );
}
