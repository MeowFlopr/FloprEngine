use crate::{RenderOptions, SceneRenderer};
use flopr_core::{
    Camera, CameraMode, Decal3D, EngineWorld, EntityData, Light3D, LightKind3D, Material3D,
    Mesh3D, MeshKind, ReflectionProbe3D, ViewMode,
};

fn base_world_3d() -> EngineWorld {
    let mut world = EngineWorld::new();
    world.view_mode = ViewMode::Mode3D;
    let mut cam = EntityData::new_empty(0, "Cam");
    cam.transform.position = [0.0, 2.2, 5.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 0.8, 0.0],
        },
        active: true,
        ..Default::default()
    });
    world.spawn_from_data(cam);
    world
}

fn spawn_mesh(
    world: &mut EngineWorld,
    name: &str,
    pos: [f32; 3],
    scale: [f32; 3],
    kind: MeshKind,
    mat: Material3D,
) {
    let mut e = EntityData::new_empty(0, name);
    e.transform.position = pos;
    e.transform.scale = scale;
    e.mesh = Some(Mesh3D {
        kind,
        color: mat.base_color,
        cast_shadows: true,
        receive_shadows: true,
        ..Default::default()
    });
    e.material3d = Some(mat);
    world.spawn_from_data(e);
}

#[test]
fn ssr_and_wetness_render_valid_reflection_output() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = base_world_3d();
    world.env3d.ssr_enabled = true;
    world.env3d.ssr_intensity = 0.9;
    world.env3d.fxaa_enabled = true;

    spawn_mesh(
        &mut world,
        "WetFloor",
        [0.0, 0.0, 0.0],
        [10.0, 1.0, 10.0],
        MeshKind::Plane,
        Material3D {
            base_color: [0.18, 0.20, 0.24, 1.0],
            metallic: 0.2,
            roughness: 0.65,
            wetness: 0.95,
            ..Default::default()
        },
    );
    spawn_mesh(
        &mut world,
        "BrightBeacon",
        [0.0, 1.5, -1.5],
        [1.4, 1.4, 1.4],
        MeshKind::Sphere,
        Material3D {
            base_color: [1.0, 0.45, 0.15, 1.0],
            emissive: [1.0, 0.5, 0.15],
            emissive_strength: 6.0,
            ..Default::default()
        },
    );

    let png_ssr = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .expect("render with SSR");
    let img_ssr = image::load_from_memory(&png_ssr).unwrap().to_rgba8();
    assert_eq!(img_ssr.dimensions(), (160, 96));

    world.env3d.ssr_enabled = false;
    let png_no_ssr = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .expect("render without SSR");
    let img_no_ssr = image::load_from_memory(&png_no_ssr).unwrap().to_rgba8();

    let mut diff = 0u64;
    for (a, b) in img_ssr.pixels().zip(img_no_ssr.pixels()) {
        diff += a.0[0].abs_diff(b.0[0]) as u64
            + a.0[1].abs_diff(b.0[1]) as u64
            + a.0[2].abs_diff(b.0[2]) as u64;
    }
    assert!(diff > 0, "SSR should alter wet floor reflections");
}

#[test]
fn reflection_probe_bakes_inside_closed_room_without_crash() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = base_world_3d();
    spawn_mesh(
        &mut world,
        "RoomBox",
        [0.0, 2.0, 0.0],
        [8.0, 4.0, 8.0],
        MeshKind::Cube,
        Material3D {
            base_color: [0.6, 0.25, 0.2, 1.0],
            double_sided: true,
            roughness: 0.85,
            ..Default::default()
        },
    );
    spawn_mesh(
        &mut world,
        "MirrorBall",
        [0.0, 1.0, 0.0],
        [1.2, 1.2, 1.2],
        MeshKind::Sphere,
        Material3D {
            base_color: [0.95, 0.95, 0.95, 1.0],
            metallic: 1.0,
            roughness: 0.08,
            ..Default::default()
        },
    );
    let mut probe = EntityData::new_empty(0, "RoomProbe");
    probe.transform.position = [0.0, 1.5, 0.0];
    probe.reflection_probe3d = Some(ReflectionProbe3D {
        box_extents: [4.0, 2.0, 4.0],
        intensity: 1.0,
        blend_distance: 0.5,
        priority: 1,
        bake_dirty: true,
        indoor_only: true,
    });
    world.spawn_from_data(probe);

    let png = renderer
        .render_to_png(&device, &queue, &world, 128, 96, RenderOptions::default())
        .expect("render with reflection probe");
    assert!(!png.is_empty());
}

#[test]
fn decal_projects_onto_floor_plane_distinctly() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = base_world_3d();
    world.env3d.fxaa_enabled = false;
    spawn_mesh(
        &mut world,
        "Floor",
        [0.0, 0.0, 0.0],
        [8.0, 1.0, 8.0],
        MeshKind::Plane,
        Material3D {
            base_color: [0.85, 0.85, 0.85, 1.0],
            roughness: 0.8,
            ..Default::default()
        },
    );
    let png_base = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .unwrap();
    let img_base = image::load_from_memory(&png_base).unwrap().to_rgba8();

    let mut decal = EntityData::new_empty(0, "RedDecal");
    decal.transform.position = [0.0, 0.0, 0.0];
    decal.decal3d = Some(Decal3D {
        size: [3.0, 1.5, 3.0],
        texture_path: String::new(),
        color: [0.95, 0.1, 0.1, 1.0],
        roughness: 0.4,
        normal_strength: 0.0,
        opacity: 0.95,
        layer_order: 1,
    });
    world.spawn_from_data(decal);

    let png_decal = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .unwrap();
    let img_decal = image::load_from_memory(&png_decal).unwrap().to_rgba8();

    let mut diff = 0u64;
    for (a, b) in img_base.pixels().zip(img_decal.pixels()) {
        diff += a.0[0].abs_diff(b.0[0]) as u64
            + a.0[1].abs_diff(b.0[1]) as u64
            + a.0[2].abs_diff(b.0[2]) as u64;
    }
    assert!(diff > 500, "decal should visibly tint floor pixels, diff={diff}");
}

#[test]
fn fxaa_area_shadow_contact_shadows_and_point_volumetrics_run_cleanly() {
    let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
        return;
    };
    let mut world = base_world_3d();
    world.env3d.contact_shadows = true;
    world.env3d.volumetric_intensity = 0.45;
    world.env3d.volumetric_steps = 12;
    world.env3d.fxaa_enabled = true;

    spawn_mesh(
        &mut world,
        "Floor",
        [0.0, 0.0, 0.0],
        [10.0, 1.0, 10.0],
        MeshKind::Plane,
        Material3D {
            base_color: [0.6, 0.6, 0.62, 1.0],
            roughness: 0.6,
            ..Default::default()
        },
    );
    spawn_mesh(
        &mut world,
        "Pillar",
        [0.0, 1.0, 0.0],
        [1.0, 2.0, 1.0],
        MeshKind::Cube,
        Material3D {
            base_color: [0.7, 0.7, 0.75, 1.0],
            roughness: 0.5,
            ..Default::default()
        },
    );
    let mut area = EntityData::new_empty(0, "AreaPanel");
    area.transform.position = [2.5, 3.5, 1.5];
    area.transform.rotation_deg = [-45.0, 35.0, 0.0];
    area.light3d = Some(Light3D {
        kind: LightKind3D::Area {
            width: 2.5,
            height: 1.2,
            range: 14.0,
            double_sided: false,
        },
        color: [0.95, 0.9, 0.8],
        intensity: 4.0,
        cast_shadows: true,
        enabled: true,
        volumetric: 0.5,
        shadow_bias: 0.0015,
    });
    world.spawn_from_data(area);

    let mut pt = EntityData::new_empty(0, "VolPoint");
    pt.transform.position = [-1.8, 1.8, 0.8];
    pt.light3d = Some(Light3D {
        kind: LightKind3D::Point { range: 10.0 },
        color: [0.3, 0.65, 1.0],
        intensity: 3.5,
        cast_shadows: true,
        enabled: true,
        volumetric: 1.0,
        shadow_bias: 0.002,
    });
    world.spawn_from_data(pt);

    let png_fxaa = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .expect("render with area shadow, point volumetrics, contact shadows, FXAA");
    assert!(!png_fxaa.is_empty());

    world.env3d.fxaa_enabled = false;
    let png_no_fxaa = renderer
        .render_to_png(&device, &queue, &world, 160, 96, RenderOptions::default())
        .expect("render without FXAA");
    assert!(!png_no_fxaa.is_empty());
}
