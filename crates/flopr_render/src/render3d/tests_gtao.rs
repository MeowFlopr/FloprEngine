use crate::SceneRenderer;
use crate::types::RenderOptions;
use flopr_core::{Camera, CameraMode, EngineWorld, EntityData, Material3D, Mesh3D, MeshKind, ViewMode};

#[test]
fn gtao_prepass_darkens_concave_floor_corner_without_crushing_open_floor() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    world.env3d.sky_mode = flopr_core::SkyMode3D::SolidColor;
    world.env3d.sky_top_color = [0.7, 0.72, 0.76];
    world.env3d.sky_horizon_color = [0.7, 0.72, 0.76];
    world.env3d.sky_ground_color = [0.7, 0.72, 0.76];
    world.env3d.sun_intensity = 0.0;
    world.env3d.ambient_intensity = 1.0;
    world.env3d.ibl_intensity = 1.0;
    world.env3d.shadows_enabled = false;

    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 1.35, 3.0];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 42.0,
            target: [0.0, 0.45, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);

    let mut floor = EntityData::new_empty(0, "Floor");
    floor.transform.position = [0.0, -0.5, 0.0];
    floor.transform.scale = [10.0, 1.0, 10.0];
    floor.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    floor.material3d = Some(Material3D {
        base_color: [0.9, 0.9, 0.9, 1.0],
        roughness: 0.85,
        ..Default::default()
    });
    world.spawn_from_data(floor);

    let mut block = EntityData::new_empty(0, "WallBlock");
    block.transform.position = [0.0, 0.5, 0.0];
    block.transform.scale = [1.0, 1.0, 1.0];
    block.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    block.material3d = Some(Material3D {
        base_color: [0.9, 0.9, 0.9, 1.0],
        roughness: 0.85,
        ..Default::default()
    });
    let block_id = world.spawn_from_data(block);

    let png = renderer
        .render_to_png(&device, &queue, &world, 192, 192, RenderOptions::default())
        .unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let min_corner = (96..168).map(|y| img.get_pixel(96, y).0[0]).min().unwrap();
    let open_px = img.get_pixel(20, 172).0;
    assert!(
        min_corner + 8 < open_px[0],
        "expected GTAO contact darkening at cube-floor corner vs open floor: min_corner={min_corner} open={open_px:?}"
    );
    assert!(
        min_corner > 45,
        "GTAO must not crush corners to black: min_corner={min_corner}"
    );

    let mut block = world.get_entity_data(block_id).unwrap();
    block.material3d.as_mut().unwrap().alpha_mode = flopr_core::AlphaMode3D::Mask { cutoff: 0.5 };
    world.update_entity_data(block.clone()).unwrap();
    let mut render = |w: &EngineWorld| {
        let png = renderer
            .render_to_png(&device, &queue, w, 192, 192, RenderOptions::default())
            .unwrap();
        image::load_from_memory(&png).unwrap().to_rgba8()
    };
    let max_delta = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels()
            .zip(b.pixels())
            .map(|(x, y)| x[0].abs_diff(y[0]))
            .max()
            .unwrap()
    };
    let opaque_mask = render(&world);
    let solid_delta = max_delta(&img, &opaque_mask);
    block.material3d.as_mut().unwrap().base_color[3] = 0.1;
    world.update_entity_data(block).unwrap();
    let open_mask = render(&world);
    world.set_entity_active(block_id, false);
    let no_wall = render(&world);
    let hole_delta = max_delta(&open_mask, &no_wall);
    eprintln!("GTAO masked wall: opaque delta={solid_delta}, cutout delta={hole_delta}");
    assert!(solid_delta <= 3, "solid mask lost its contact shadow: {solid_delta}");
    assert!(hole_delta <= 3, "invisible cutout left a phantom shadow: {hole_delta}");
}
