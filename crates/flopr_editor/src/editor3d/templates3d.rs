use flopr_core::{
    Camera, CameraMode, EntityData, Environment3D, Light3D, LightKind3D, Material3D, Mesh3D,
    MeshKind, SceneData, Script, ViewMode,
};
use std::collections::BTreeMap;

pub(crate) fn build_3d_entity_preset(name: &str) -> Option<EntityData> {
    let mut ent = EntityData::new_empty(0, name.replace(' ', ""));
    match name {
        "Sphere" => {
            ent.mesh = Some(Mesh3D {
                kind: MeshKind::Sphere,
                ..Default::default()
            });
            ent.material3d = Some(Material3D {
                base_color: [0.35, 0.72, 0.96, 1.0],
                metallic: 0.25,
                roughness: 0.3,
                ..Default::default()
            });
        }
        "Capsule" => {
            ent.mesh = Some(Mesh3D {
                kind: MeshKind::Capsule,
                ..Default::default()
            });
            ent.material3d = Some(Material3D::default());
        }
        "Cylinder" => {
            ent.mesh = Some(Mesh3D {
                kind: MeshKind::Cylinder,
                ..Default::default()
            });
            ent.material3d = Some(Material3D::default());
        }
        "Torus" => {
            ent.mesh = Some(Mesh3D {
                kind: MeshKind::Torus,
                ..Default::default()
            });
            ent.material3d = Some(Material3D {
                base_color: [0.95, 0.76, 0.28, 1.0],
                metallic: 0.85,
                roughness: 0.22,
                ..Default::default()
            });
        }
        "GLTF Model" => {
            ent.mesh = Some(Mesh3D {
                kind: MeshKind::Asset,
                ..Default::default()
            });
        }
        "Sun Light 3D" => {
            ent.tag = String::from("light");
            ent.transform.position = [0.0, 8.0, 0.0];
            ent.transform.rotation_deg = [-50.0, 35.0, 0.0];
            ent.light3d = Some(Light3D {
                kind: LightKind3D::Directional,
                color: [1.0, 0.97, 0.92],
                intensity: 2.4,
                cast_shadows: true,
                enabled: true,
                ..Default::default()
            });
        }
        "Point Light 3D" => {
            ent.tag = String::from("light");
            ent.transform.position = [0.0, 2.5, 0.0];
            ent.light3d = Some(Light3D {
                kind: LightKind3D::Point { range: 12.0 },
                color: [1.0, 0.85, 0.55],
                intensity: 3.5,
                cast_shadows: false,
                enabled: true,
                ..Default::default()
            });
        }
        _ => return None,
    }
    Some(ent)
}

pub(crate) fn build_sandbox_3d_pbr_scene() -> SceneData {
    let mut cam = EntityData::new_empty(1, "MainCamera");
    cam.tag = String::from("camera");
    cam.transform.position = [5.5, 4.2, 7.5];
    cam.camera = Some(Camera {
        mode: CameraMode::Perspective3D {
            fov_deg: 55.0,
            target: [0.0, 0.8, 0.0],
        },
        clear_color: [0.08, 0.10, 0.15, 1.0],
        ..Default::default()
    });

    let mut sun = EntityData::new_empty(2, "SunLight");
    sun.tag = String::from("light");
    sun.transform.position = [0.0, 8.0, 0.0];
    sun.transform.rotation_deg = [-52.0, 38.0, 0.0];
    sun.light3d = Some(Light3D {
        kind: LightKind3D::Directional,
        color: [1.0, 0.97, 0.92],
        intensity: 2.5,
        cast_shadows: true,
        enabled: true,
        ..Default::default()
    });

    let mut floor = EntityData::new_empty(3, "Floor");
    floor.tag = String::from("world");
    floor.transform.scale = [16.0, 1.0, 16.0];
    floor.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    floor.material3d = Some(Material3D {
        base_color: [0.28, 0.32, 0.38, 1.0],
        metallic: 0.05,
        roughness: 0.78,
        ..Default::default()
    });

    let mut cube = EntityData::new_empty(4, "SpinCube");
    cube.tag = String::from("prop");
    cube.transform.position = [0.0, 0.9, 0.0];
    cube.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    cube.material3d = Some(Material3D {
        base_color: [0.62, 0.51, 1.0, 1.0],
        metallic: 0.25,
        roughness: 0.32,
        ..Default::default()
    });
    cube.script = Some(Script {
        path: String::from("scripts/spin.rhai"),
        params: BTreeMap::new(),
    });

    let mut sphere = EntityData::new_empty(5, "ChromeSphere");
    sphere.tag = String::from("prop");
    sphere.transform.position = [-2.2, 0.7, -1.0];
    sphere.mesh = Some(Mesh3D {
        kind: MeshKind::Sphere,
        ..Default::default()
    });
    sphere.material3d = Some(Material3D {
        base_color: [0.92, 0.78, 0.45, 1.0],
        metallic: 0.92,
        roughness: 0.18,
        ..Default::default()
    });

    SceneData {
        name: String::from("Main"),
        view_mode: ViewMode::Mode3D,
        env3d: Environment3D::default(),
        entities: vec![cam, sun, floor, cube, sphere],
        ..Default::default()
    }
}
