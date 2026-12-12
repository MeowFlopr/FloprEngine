use flopr_core::{
    Camera, CameraMode, Collider2D, EntityData, Environment3D, Light3D, LightKind3D, Material3D,
    Mesh3D, MeshKind, ProjectConfig, RigidBody2D, SceneData, Script, ScriptValue, Shape2D,
    ShapeKind2D, Sprite2D, TileMap2D, UiAnchor, UiElement, UiKind, UiTextAlign, Velocity, ViewMode,
};
use flopr_timeline::compile_rhai_sequence;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectTemplate {
    Blank2D,
    Platformer2D,
    TopDown2D,
    Sandbox3D,
    MotionDesign2D,
    Clip3D,
}

impl ProjectTemplate {
    pub const ALL: [Self; 6] = [
        Self::Platformer2D,
        Self::TopDown2D,
        Self::MotionDesign2D,
        Self::Sandbox3D,
        Self::Clip3D,
        Self::Blank2D,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blank2D => "Blank 2D",
            Self::Platformer2D => "Platformer 2D",
            Self::TopDown2D => "Top-Down 2D",
            Self::Sandbox3D => "3D Sandbox",
            Self::MotionDesign2D => "Motion Design 2D",
            Self::Clip3D => "3D Clip Studio",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Blank2D => "Clean 2D scene with an orthographic camera.",
            Self::Platformer2D => "Player with jump, TileMap floor, one-way platform, pickup, and HUD.",
            Self::TopDown2D => "Zero-gravity arena, 8-way player movement, shooting prefab, and camera follow.",
            Self::Sandbox3D => "3D perspective camera, ground plane, and rotating lit cube.",
            Self::MotionDesign2D => "Vector Shape2D + Trim Paths, kinetic UI titles, and starter intro timeline.",
            Self::Clip3D => "Golden-hour lighting, SplineCamera + CameraCut rig, and DoF showcase timeline.",
        }
    }

    pub fn view_mode(self) -> ViewMode {
        match self {
            Self::Sandbox3D | Self::Clip3D => ViewMode::Mode3D,
            _ => ViewMode::Mode2D,
        }
    }
}

pub fn create_project_from_template(
    root: &Path,
    name: &str,
    template: ProjectTemplate,
) -> Result<PathBuf, String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(String::from("Project name cannot be empty"));
    }
    if root.join("project.ron").exists() {
        return Err(format!(
            "A project already exists at {}",
            root.display()
        ));
    }

    for sub in [
        "scenes",
        "scripts",
        "prefabs",
        "sequences",
        "assets/textures",
        "assets/audio",
    ] {
        fs::create_dir_all(root.join(sub)).map_err(|e| e.to_string())?;
    }

    let mut config = ProjectConfig {
        name: trimmed_name.to_string(),
        default_view: template.view_mode(),
        ui_reference_size: [1280.0, 720.0],
        ..Default::default()
    };
    if matches!(template, ProjectTemplate::TopDown2D) {
        config.gravity = [0.0, 0.0];
    }

    let cfg_text =
        ron::ser::to_string_pretty(&config, Default::default()).map_err(|e| e.to_string())?;
    fs::write(root.join("project.ron"), cfg_text).map_err(|e| e.to_string())?;

    let scene = match template {
        ProjectTemplate::Blank2D => build_blank_2d_scene(),
        ProjectTemplate::Platformer2D => {
            fs::write(
                root.join("scripts/player.rhai"),
                PLATFORMER_PLAYER_SCRIPT,
            )
            .map_err(|e| e.to_string())?;
            build_platformer_2d_scene()
        }
        ProjectTemplate::TopDown2D => {
            fs::write(
                root.join("scripts/topdown.rhai"),
                TOPDOWN_PLAYER_SCRIPT,
            )
            .map_err(|e| e.to_string())?;
            fs::write(root.join("scripts/bullet.rhai"), BULLET_SCRIPT)
                .map_err(|e| e.to_string())?;
            let bullet_prefab = build_bullet_prefab();
            let bullet_text = ron::ser::to_string_pretty(&bullet_prefab, Default::default())
                .map_err(|e| e.to_string())?;
            fs::write(root.join("prefabs/shot.ron"), bullet_text).map_err(|e| e.to_string())?;
            build_topdown_2d_scene()
        }
        ProjectTemplate::Sandbox3D => {
            fs::write(root.join("scripts/spin.rhai"), SPIN_3D_SCRIPT)
                .map_err(|e| e.to_string())?;
            build_sandbox_3d_scene()
        }
        ProjectTemplate::MotionDesign2D => {
            let seq = compile_rhai_sequence(MOTION_2D_SEQUENCE_RHAI).map_err(|e| e.to_string())?;
            seq.save_file(root.join("sequences/intro.seq.ron"))
                .map_err(|e| e.to_string())?;
            build_motion_design_2d_scene()
        }
        ProjectTemplate::Clip3D => {
            let seq = compile_rhai_sequence(CLIP_3D_SEQUENCE_RHAI).map_err(|e| e.to_string())?;
            seq.save_file(root.join("sequences/showcase.seq.ron"))
                .map_err(|e| e.to_string())?;
            build_clip_3d_scene()
        }
    };

    let scene_text =
        ron::ser::to_string_pretty(&scene, Default::default()).map_err(|e| e.to_string())?;
    fs::write(root.join("scenes/main.ron"), scene_text).map_err(|e| e.to_string())?;

    Ok(root.to_path_buf())
}

fn build_blank_2d_scene() -> SceneData {
    let mut cam = EntityData::new_empty(1, "MainCamera");
    cam.tag = String::from("camera");
    cam.camera = Some(Camera::default());
    SceneData {
        name: String::from("Main"),
        view_mode: ViewMode::Mode2D,
        entities: vec![cam],
        ..Default::default()
    }
}

fn build_platformer_2d_scene() -> SceneData {
    let mut cam = EntityData::new_empty(1, "MainCamera");
    cam.tag = String::from("camera");
    cam.camera = Some(Camera {
        follow_target: Some(String::from("Player")),
        follow_smooth: 8.0,
        clear_color: [0.07, 0.09, 0.14, 1.0],
        ..Default::default()
    });

    let mut player = EntityData::new_empty(2, "Player");
    player.tag = String::from("player");
    player.transform.position = [0.0, 48.0, 1.0];
    player.sprite = Some(Sprite2D {
        size: [36.0, 48.0],
        color: [0.42, 0.78, 0.98, 1.0],
        layer: 2,
        ..Default::default()
    });
    player.velocity = Some(Velocity::default());
    player.collider2d = Some(Collider2D {
        half_extents: [18.0, 24.0],
        ..Default::default()
    });
    player.rigidbody2d = Some(RigidBody2D::default());
    let mut params = BTreeMap::new();
    params.insert(String::from("move_speed"), ScriptValue::Float(240.0));
    params.insert(String::from("jump_speed"), ScriptValue::Float(470.0));
    player.script = Some(Script {
        path: String::from("scripts/player.rhai"),
        params,
    });

    let mut tiles_ent = EntityData::new_empty(3, "GroundTiles");
    tiles_ent.tag = String::from("world");
    let mut tm = TileMap2D {
        tile_size: [32.0, 32.0],
        ..Default::default()
    };
    for c in -10..=10 {
        tm.tiles.insert((c, -3), 0);
    }
    tiles_ent.tilemap = Some(tm);

    let mut one_way = EntityData::new_empty(4, "OneWayPlatform");
    one_way.tag = String::from("world");
    one_way.transform.position = [140.0, 20.0, 0.0];
    one_way.sprite = Some(Sprite2D {
        size: [140.0, 16.0],
        color: [0.46, 0.68, 0.56, 1.0],
        ..Default::default()
    });
    one_way.collider2d = Some(Collider2D {
        half_extents: [70.0, 8.0],
        is_static: true,
        is_one_way: true,
        ..Default::default()
    });

    let mut coin = EntityData::new_empty(5, "Coin");
    coin.tag = String::from("pickup");
    coin.transform.position = [140.0, 56.0, 1.0];
    coin.sprite = Some(Sprite2D {
        size: [24.0, 24.0],
        color: [1.0, 0.85, 0.25, 1.0],
        layer: 1,
        ..Default::default()
    });
    coin.collider2d = Some(Collider2D {
        half_extents: [12.0, 12.0],
        is_static: true,
        is_trigger: true,
        ..Default::default()
    });

    let mut score = EntityData::new_empty(6, "ScoreLabel");
    score.tag = String::from("ui");
    score.ui = Some(UiElement {
        anchor: UiAnchor::TopLeft,
        offset: [20.0, 20.0],
        size: [220.0, 24.0],
        kind: UiKind::Label {
            text: String::from("SCORE: 0"),
            font_size: 18.0,
            color: [1.0, 0.92, 0.4, 1.0],
            font: None,
            align: UiTextAlign::Left,
            wrap: false,
            visible_chars: None,
            shadow_color: None,
            shadow_offset: [0.0, 0.0],
            outline_color: None,
            outline_width: 0.0,
        },
        layer: 1,
        visible: true,
        ..Default::default()
    });

    SceneData {
        name: String::from("Main"),
        view_mode: ViewMode::Mode2D,
        entities: vec![cam, player, tiles_ent, one_way, coin, score],
        ..Default::default()
    }
}

fn build_bullet_prefab() -> EntityData {
    let mut shot = EntityData::new_empty(0, "Shot");
    shot.tag = String::from("projectile");
    shot.sprite = Some(Sprite2D {
        size: [12.0, 12.0],
        color: [1.0, 0.82, 0.35, 1.0],
        layer: 3,
        ..Default::default()
    });
    shot.velocity = Some(Velocity::default());
    shot.collider2d = Some(Collider2D {
        half_extents: [6.0, 6.0],
        is_trigger: true,
        ..Default::default()
    });
    shot.script = Some(Script {
        path: String::from("scripts/bullet.rhai"),
        params: BTreeMap::new(),
    });
    shot
}

fn build_topdown_2d_scene() -> SceneData {
    let mut cam = EntityData::new_empty(1, "MainCamera");
    cam.tag = String::from("camera");
    cam.camera = Some(Camera {
        follow_target: Some(String::from("Player")),
        follow_smooth: 10.0,
        clear_color: [0.06, 0.08, 0.12, 1.0],
        ..Default::default()
    });

    let mut player = EntityData::new_empty(2, "Player");
    player.tag = String::from("player");
    player.sprite = Some(Sprite2D {
        size: [36.0, 36.0],
        color: [0.46, 0.86, 0.62, 1.0],
        layer: 2,
        ..Default::default()
    });
    player.velocity = Some(Velocity::default());
    player.collider2d = Some(Collider2D {
        half_extents: [18.0, 18.0],
        ..Default::default()
    });
    player.rigidbody2d = Some(RigidBody2D {
        gravity_scale: 0.0,
        drag: 0.0,
        max_speed: 0.0,
        ..Default::default()
    });
    let mut params = BTreeMap::new();
    params.insert(String::from("speed"), ScriptValue::Float(240.0));
    player.script = Some(Script {
        path: String::from("scripts/topdown.rhai"),
        params,
    });

    let mut wall = EntityData::new_empty(3, "WallTop");
    wall.tag = String::from("world");
    wall.transform.position = [0.0, 180.0, 0.0];
    wall.sprite = Some(Sprite2D {
        size: [520.0, 28.0],
        color: [0.28, 0.34, 0.46, 1.0],
        ..Default::default()
    });
    wall.collider2d = Some(Collider2D {
        half_extents: [260.0, 14.0],
        is_static: true,
        ..Default::default()
    });

    let mut hint = EntityData::new_empty(4, "HintLabel");
    hint.tag = String::from("ui");
    hint.ui = Some(UiElement {
        anchor: UiAnchor::TopLeft,
        offset: [20.0, 20.0],
        size: [360.0, 22.0],
        kind: UiKind::Label {
            text: String::from("WASD: MOVE | LMB: SHOOT"),
            font_size: 16.0,
            color: [0.9, 0.92, 0.98, 1.0],
            font: None,
            align: UiTextAlign::Left,
            wrap: false,
            visible_chars: None,
            shadow_color: None,
            shadow_offset: [0.0, 0.0],
            outline_color: None,
            outline_width: 0.0,
        },
        layer: 1,
        visible: true,
        ..Default::default()
    });

    SceneData {
        name: String::from("Main"),
        view_mode: ViewMode::Mode2D,
        entities: vec![cam, player, wall, hint],
        ..Default::default()
    }
}

fn build_sandbox_3d_scene() -> SceneData {
    crate::editor3d::templates3d::build_sandbox_3d_pbr_scene()
}

const PLATFORMER_PLAYER_SCRIPT: &str = r#"fn on_start() {
    set_global("score", 0);
}

fn on_update(dt) {
    let spd = get_param_or("move_speed", 240.0);
    let jump = get_param_or("jump_speed", 470.0);
    let vx = 0.0;
    if is_action_down("move_right") {
        vx += spd;
    }
    if is_action_down("move_left") {
        vx -= spd;
    }
    set_vx(vx);
    if is_action_just_pressed("jump") && is_grounded() {
        set_vy(jump);
    }
}

fn on_trigger_enter(other) {
    if other.tag == "pickup" {
        let s = get_global_or("score", 0) + 1;
        set_global("score", s);
        set_ui_text("ScoreLabel", "SCORE: " + s);
        despawn_by_id(other.id);
    }
}
"#;

const TOPDOWN_PLAYER_SCRIPT: &str = r#"fn on_update(dt) {
    let spd = get_param_or("speed", 240.0);
    let vx = 0.0;
    let vy = 0.0;
    if is_action_down("move_right") { vx += 1.0; }
    if is_action_down("move_left") { vx -= 1.0; }
    if is_action_down("move_up") { vy += 1.0; }
    if is_action_down("move_down") { vy -= 1.0; }
    let len = (vx * vx + vy * vy).sqrt();
    if len > 0.01 {
        set_velocity(vx / len * spd, vy / len * spd, 0.0);
    } else {
        set_velocity(0.0, 0.0, 0.0);
    }
    if is_action_just_pressed("fire") {
        let dx = mouse_world_x() - get_x();
        let dy = mouse_world_y() - get_y();
        let dlen = (dx * dx + dy * dy).sqrt();
        if dlen > 1.0 {
            let sid = spawn_prefab("prefabs/shot.ron", get_x(), get_y());
            set_entity_vel(sid, dx / dlen * 480.0, dy / dlen * 480.0);
            camera_shake(2.5, 0.08);
        }
    }
}
"#;

const BULLET_SCRIPT: &str = r#"let life = 1.5;

fn on_update(dt) {
    life -= dt;
    if life <= 0.0 {
        despawn_self();
    }
}

fn on_trigger_enter(other) {
    if other.tag == "world" {
        despawn_self();
    }
}
"#;

const SPIN_3D_SCRIPT: &str = r#"let angle = 0.0;

fn on_update(dt) {
    angle += 45.0 * dt;
    set_rotation(15.0, angle, 0.0);
}
"#;

const MOTION_2D_SEQUENCE_RHAI: &str = r#"sequence("MotionIntro", 60, 4.0);
resolution(1280, 720);
marker(0.0, "Start");
marker(1.2, "TitleReveal");
let ring_trim = track_prop("AccentRing", "trim_end", [
    [0.0, 0.0, "ease_out"],
    [1.4, 1.0, "linear"]
]);
add_oscillate(ring_trim, 0.25, 0.02, 0.0);
track_rot("AccentRing", [[0.0, [0.0, 0.0, 0.0]], [4.0, [0.0, 0.0, 180.0]]]);
text_stagger(["TitleWord", "SubWord"], 0.6, 0.35, 0.7, 18.0);
"#;

const CLIP_3D_SEQUENCE_RHAI: &str = r#"sequence("ClipShowcase", 30, 5.0);
resolution(1280, 720);
marker(0.0, "WideOrbit");
marker(2.6, "CloseDetail");
camera_cut("CamWide", 0.0, 2.6);
camera_cut("CamClose", 2.6, 5.0);
spline_camera("CamWide",
    [[0.0, [-5.0, 2.8, 7.5]], [1.3, [0.0, 3.2, 6.2]], [2.6, [5.0, 2.5, 6.8]]],
    [[0.0, [0.0, 0.9, 0.0]], [2.6, [0.0, 1.1, 0.0]]],
    [[0.0, 52.0], [2.6, 42.0]]
);
track_rot("Centerpiece", [[0.0, [0.0, 0.0, 0.0]], [5.0, [0.0, 220.0, 0.0]]]);
env_track("dof_focus_distance", [[0.0, 7.5], [2.6, 4.2], [5.0, 3.6]]);
"#;

fn build_motion_design_2d_scene() -> SceneData {
    let mut cam = EntityData::new_empty(1, "MainCamera");
    cam.tag = String::from("camera");
    cam.camera = Some(Camera {
        clear_color: [0.06, 0.08, 0.13, 1.0],
        ..Default::default()
    });

    let mut ring = EntityData::new_empty(2, "AccentRing");
    ring.shape2d = Some(Shape2D {
        kind: ShapeKind2D::Ring {
            outer_radius: 170.0,
            inner_radius: 146.0,
            segments: 64,
        },
        fill_color: [0.18, 0.72, 0.82, 0.25],
        stroke_color: [0.32, 0.88, 0.95, 1.0],
        stroke_width: 6.0,
        trim_end: 0.85,
        layer: 1,
        ..Default::default()
    });

    let mut badge = EntityData::new_empty(3, "CenterBadge");
    badge.shape2d = Some(Shape2D {
        kind: ShapeKind2D::Rect {
            size: [260.0, 110.0],
            corner_radius: 22.0,
        },
        fill_color: [0.12, 0.16, 0.26, 0.92],
        stroke_color: [0.42, 0.65, 1.0, 0.9],
        stroke_width: 3.0,
        layer: 2,
        ..Default::default()
    });

    let mut title = EntityData::new_empty(4, "TitleWord");
    title.ui = Some(UiElement {
        anchor: UiAnchor::Center,
        offset: [0.0, -14.0],
        size: [420.0, 48.0],
        layer: 5,
        kind: UiKind::Label {
            text: String::from("FLOPR STUDIO"),
            font_size: 36.0,
            color: [0.96, 0.98, 1.0, 1.0],
            font: None,
            align: UiTextAlign::Center,
            wrap: false,
            visible_chars: None,
            shadow_color: Some([0.0, 0.0, 0.0, 0.65]),
            shadow_offset: [2.0, 2.0],
            outline_color: None,
            outline_width: 0.0,
        },
        ..Default::default()
    });

    let mut sub = EntityData::new_empty(5, "SubWord");
    sub.ui = Some(UiElement {
        anchor: UiAnchor::Center,
        offset: [0.0, 24.0],
        size: [420.0, 30.0],
        layer: 5,
        kind: UiKind::Label {
            text: String::from("MOTION TIMELINE & VIDEO"),
            font_size: 16.0,
            color: [0.45, 0.85, 0.95, 1.0],
            font: None,
            align: UiTextAlign::Center,
            wrap: false,
            visible_chars: None,
            shadow_color: None,
            shadow_offset: [0.0, 0.0],
            outline_color: None,
            outline_width: 0.0,
        },
        ..Default::default()
    });

    SceneData {
        name: String::from("MotionIntro"),
        view_mode: ViewMode::Mode2D,
        entities: vec![cam, ring, badge, title, sub],
        ..Default::default()
    }
}

fn build_clip_3d_scene() -> SceneData {
    let mut env3d = Environment3D::from_preset("golden_hour").unwrap_or_default();
    env3d.dof_enabled = true;
    env3d.dof_focus_distance = 7.5;
    env3d.dof_focus_range = 3.5;
    env3d.dof_bokeh_radius = 6.0;

    let mut cam_wide = EntityData::new_empty(1, "CamWide");
    cam_wide.transform.position = [-5.0, 2.8, 7.5];
    cam_wide.transform.rotation_deg = [-16.0, -32.0, 0.0];
    cam_wide.camera = Some(Camera {
        active: true,
        mode: CameraMode::Perspective3D {
            fov_deg: 52.0,
            target: [0.0, 1.0, 0.0],
        },
        ..Default::default()
    });

    let mut cam_close = EntityData::new_empty(2, "CamClose");
    cam_close.transform.position = [1.8, 1.9, 3.6];
    cam_close.transform.rotation_deg = [-14.0, 26.0, 0.0];
    cam_close.camera = Some(Camera {
        active: false,
        mode: CameraMode::Perspective3D {
            fov_deg: 36.0,
            target: [0.0, 1.2, 0.0],
        },
        ..Default::default()
    });

    let mut floor = EntityData::new_empty(3, "StageFloor");
    floor.transform.scale = [18.0, 1.0, 18.0];
    floor.mesh = Some(Mesh3D {
        kind: MeshKind::Plane,
        ..Default::default()
    });
    floor.material3d = Some(Material3D {
        base_color: [0.22, 0.24, 0.29, 1.0],
        roughness: 0.45,
        metallic: 0.15,
        ..Default::default()
    });

    let mut centerpiece = EntityData::new_empty(4, "Centerpiece");
    centerpiece.transform.position = [0.0, 1.2, 0.0];
    centerpiece.transform.scale = [1.4, 1.4, 1.4];
    centerpiece.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        ..Default::default()
    });
    centerpiece.material3d = Some(Material3D {
        base_color: [0.95, 0.68, 0.28, 1.0],
        metallic: 0.85,
        roughness: 0.22,
        ..Default::default()
    });

    let mut spot = EntityData::new_empty(5, "RimSpot");
    spot.transform.position = [3.5, 4.8, -3.5];
    spot.transform.rotation_deg = [-42.0, 135.0, 0.0];
    spot.light3d = Some(Light3D {
        kind: LightKind3D::Spot {
            range: 18.0,
            inner_cone_deg: 18.0,
            outer_cone_deg: 36.0,
        },
        color: [1.0, 0.86, 0.65],
        intensity: 6.0,
        cast_shadows: true,
        volumetric: 0.8,
        ..Default::default()
    });

    SceneData {
        name: String::from("ClipShowcase"),
        view_mode: ViewMode::Mode3D,
        env3d,
        entities: vec![cam_wide, cam_close, floor, centerpiece, spot],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::EngineWorld;
    use flopr_script::ScriptHost;

    #[test]
    fn all_templates_create_valid_projects_and_scripts() {
        let base = std::env::temp_dir().join("flopr_templates_test");
        let _ = fs::remove_dir_all(&base);
        let host = ScriptHost::new();

        for tmpl in ProjectTemplate::ALL {
            let dir = base.join(tmpl.label().replace(' ', "_"));
            create_project_from_template(&dir, tmpl.label(), tmpl).unwrap();
            let mut world = EngineWorld::new();
            world.open_project(&dir).unwrap();
            assert!(!world.list_entities().is_empty());

            let scripts_dir = dir.join("scripts");
            if let Ok(entries) = fs::read_dir(scripts_dir) {
                for entry in entries.flatten() {
                    let src = fs::read_to_string(entry.path()).unwrap();
                    host.validate_source(&src).unwrap();
                }
            }
            let seq_dir = dir.join("sequences");
            if let Ok(entries) = fs::read_dir(seq_dir) {
                for entry in entries.flatten() {
                    flopr_timeline::Sequence::load_file(entry.path()).unwrap();
                }
            }
        }
        let _ = fs::remove_dir_all(&base);
    }
}
