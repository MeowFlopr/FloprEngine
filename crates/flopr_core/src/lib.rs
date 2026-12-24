//! Core ECS world, serialized component schemas, 2D physics/UI stepping, and 3D scene data.
//!
//! Keeps domain logic decoupled from `wgpu`, `egui`, `rhai`, and `rodio`; stored colors are sRGB `[0.0..1.0]`.

pub mod cinematics;
pub mod components;
pub mod controllers;
pub mod input;
pub mod narrative;
pub mod pack;
pub mod physics;
pub mod plugins;
pub mod scene3d;
pub mod shape2d;
pub mod tilemap_tools;
pub mod ui_motion;
pub mod world;

pub use cinematics::*;
pub use components::*;
pub use controllers::*;
pub use hecs;
pub use input::*;
pub use narrative::*;
pub use pack::*;
pub use physics::*;
pub use scene3d::*;
pub use shape2d::*;
pub use tilemap_tools::*;
pub use world::*;

pub const FLOPR_LOGO_256_PNG: &[u8] = include_bytes!("../../../assets/brand/flopr_logo_256.png");

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn scene_round_trip_preserves_entities() {
        let mut world = EngineWorld::new();
        let mut player = EntityData::new_empty(0, "Player");
        player.sprite = Some(Sprite2D::default());
        player.animation = Some(SpriteAnimation::default());
        player.rigidbody2d = Some(RigidBody2D::default());
        player.velocity = Some(Velocity {
            linear: [10.0, 20.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        let id = world.spawn_from_data(player);
        assert_eq!(id, 1);

        let scene = world.to_scene_data();
        let encoded = ron::to_string(&scene).unwrap();
        let decoded: SceneData = ron::from_str(&encoded).unwrap();

        let mut world2 = EngineWorld::new();
        world2.load_scene_data(&decoded);
        let restored = world2.get_entity_data(1).unwrap();
        assert_eq!(restored.name, "Player");
        assert!(restored.sprite.is_some());
        assert!(restored.animation.is_some());
        assert!(restored.rigidbody2d.is_some());
    }

    #[test]
    fn collision_resolves_dynamic_against_static() {
        let mut world = EngineWorld::new();
        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, -50.0, 0.0];
        floor.collider2d = Some(Collider2D {
            half_extents: [100.0, 20.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut box_ent = EntityData::new_empty(0, "Box");
        box_ent.transform.position = [0.0, -25.0, 0.0];
        box_ent.velocity = Some(Velocity {
            linear: [0.0, -100.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        box_ent.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            is_static: false,
            ..Default::default()
        });
        let box_id = world.spawn_from_data(box_ent);

        world.step_physics(0.1);
        let updated = world.get_entity_data(box_id).unwrap();
        assert!((updated.transform.position[1] - (-14.0)).abs() < 0.01);
        assert_eq!(updated.velocity.unwrap().linear[1], 0.0);
    }

    #[test]
    fn rigidbody_gravity_grounded_and_inplace_update() {
        let mut world = EngineWorld::new();
        let mut floor = EntityData::new_empty(0, "Floor");
        floor.transform.position = [0.0, -50.0, 0.0];
        floor.collider2d = Some(Collider2D {
            half_extents: [100.0, 20.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut player = EntityData::new_empty(0, "Player");
        player.transform.position = [0.0, -10.0, 0.0];
        player.collider2d = Some(Collider2D {
            half_extents: [10.0, 20.0],
            is_static: false,
            ..Default::default()
        });
        player.rigidbody2d = Some(RigidBody2D::default());
        let pid = world.spawn_from_data(player);

        for _ in 0..10 {
            world.step_physics(1.0 / 60.0);
        }
        assert!(world.is_entity_grounded(pid));

        let mut data = world.get_entity_data(pid).unwrap();
        let hecs_ent = world.id_to_entity[&pid];
        data.transform.position[0] = 5.0;
        world.update_entity_data(data).unwrap();
        assert_eq!(world.id_to_entity[&pid], hecs_ent);
        assert!(world.is_entity_grounded(pid));
    }

    #[test]
    fn dynamic_vs_dynamic_and_triggers_and_layers() {
        let mut world = EngineWorld::new();

        let mut a = EntityData::new_empty(0, "DynA");
        a.transform.position = [-8.0, 0.0, 0.0];
        a.velocity = Some(Velocity {
            linear: [100.0, 0.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        a.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            layer: 1,
            mask: 1,
            ..Default::default()
        });
        let id_a = world.spawn_from_data(a);

        let mut b = EntityData::new_empty(0, "DynB");
        b.transform.position = [8.0, 0.0, 0.0];
        b.velocity = Some(Velocity {
            linear: [-100.0, 0.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        b.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            layer: 1,
            mask: 1,
            ..Default::default()
        });
        let id_b = world.spawn_from_data(b);

        let mut coin = EntityData::new_empty(0, "Coin");
        coin.transform.position = [0.0, 0.0, 0.0];
        coin.collider2d = Some(Collider2D {
            half_extents: [12.0, 12.0],
            is_static: true,
            is_trigger: true,
            layer: 1,
            mask: 1,
            ..Default::default()
        });
        world.spawn_from_data(coin);

        let mut ghost = EntityData::new_empty(0, "Ghost");
        ghost.transform.position = [0.0, 0.0, 0.0];
        ghost.collider2d = Some(Collider2D {
            half_extents: [12.0, 12.0],
            is_static: true,
            layer: 4,
            mask: 4,
            ..Default::default()
        });
        world.spawn_from_data(ghost);

        world.step_physics(1.0 / 60.0);
        assert_eq!(world.collision_events.len(), 1);
        assert_eq!(world.trigger_events.len(), 2);
        let pos_a = world.get_entity_data(id_a).unwrap().transform.position[0];
        let pos_b = world.get_entity_data(id_b).unwrap().transform.position[0];
        assert!(pos_b - pos_a >= 19.99);
    }

    #[test]
    fn raycast_animation_picking_and_screen_to_world() {
        let mut world = EngineWorld::new();
        let mut wall = EntityData::new_empty(0, "Wall");
        wall.transform.position = [100.0, 0.0, 0.0];
        wall.sprite = Some(Sprite2D {
            size: [40.0, 80.0],
            layer: 2,
            ..Default::default()
        });
        wall.collider2d = Some(Collider2D {
            half_extents: [20.0, 40.0],
            is_static: true,
            ..Default::default()
        });
        let wall_id = world.spawn_from_data(wall);

        let mut anim_obj = EntityData::new_empty(0, "Anim");
        anim_obj.sprite = Some(Sprite2D {
            sheet_grid: [4, 1],
            frame: 0,
            ..Default::default()
        });
        anim_obj.animation = Some(SpriteAnimation {
            fps: 10.0,
            start_frame: 0,
            end_frame: 2,
            looping: true,
            playing: true,
            ..Default::default()
        });
        let anim_id = world.spawn_from_data(anim_obj);

        let hit = world
            .raycast_2d([0.0, 0.0], [1.0, 0.0], 200.0, u32::MAX, None, false)
            .unwrap();
        assert_eq!(hit.entity_id, wall_id);
        assert!((hit.distance - 80.0).abs() < 0.01);
        assert_eq!(hit.normal, [-1.0, 0.0]);

        world.step_physics(0.11);
        assert_eq!(world.get_entity_data(anim_id).unwrap().sprite.unwrap().frame, 1);

        assert_eq!(world.pick_entity_2d([105.0, 10.0]), Some(wall_id));
        let wpos = world.screen_to_world_2d([400.0, 300.0], [800, 600], Some(([10.0, 20.0], 2.0)));
        assert!((wpos[0] - 10.0).abs() < 0.01);
        assert!((wpos[1] - 20.0).abs() < 0.01);
    }

    #[test]
    fn arena_3d_ron_backward_compatible() {
        let mut world = EngineWorld::new();
        let legacy_ron = r#"(
    name: "Arena3D",
    view_mode: Mode3D,
    ambient_color: (0.24, 0.26, 0.34),
    light_dir: (-0.5, -0.8, -0.4),
    entities: [
        (
            id: 1,
            name: "Camera3D",
            tag: "camera",
            active: true,
            transform: (
                position: (5.5, 4.2, 7.5),
                rotation_deg: (0.0, 0.0, 0.0),
                scale: (1.0, 1.0, 1.0),
            ),
            sprite: None,
            mesh: None,
            velocity: None,
            collider2d: None,
            camera: Some((
                mode: Perspective3D(fov_deg: 55.0, target: (0.0, 0.8, 0.0)),
                active: true,
                clear_color: (0.06, 0.08, 0.13, 1.0),
            )),
            script: None,
        ),
        (
            id: 2,
            name: "Floor3D",
            tag: "world",
            active: true,
            transform: (
                position: (0.0, 0.0, 0.0),
                rotation_deg: (0.0, 0.0, 0.0),
                scale: (12.0, 1.0, 12.0),
            ),
            sprite: None,
            mesh: Some((
                kind: Plane,
                color: (0.24, 0.28, 0.36, 1.0),
                unlit: false,
            )),
            velocity: None,
            collider2d: None,
            camera: None,
            script: None,
        ),
        (
            id: 3,
            name: "HeroCube",
            tag: "prop",
            active: true,
            transform: (
                position: (0.0, 1.0, 0.0),
                rotation_deg: (0.0, 25.0, 0.0),
                scale: (1.2, 1.2, 1.2),
            ),
            sprite: None,
            mesh: Some((
                kind: Cube,
                color: (0.96, 0.45, 0.22, 1.0),
                unlit: false,
            )),
            velocity: None,
            collider2d: None,
            camera: None,
            script: Some((
                path: "scripts/spinner.rhai",
            )),
        ),
        (
            id: 4,
            name: "Monolith",
            tag: "prop",
            active: true,
            transform: (
                position: (-2.5, 1.1, -1.5),
                rotation_deg: (0.0, 0.0, 0.0),
                scale: (1.4, 2.2, 1.4),
            ),
            sprite: None,
            mesh: Some((
                kind: Pyramid,
                color: (0.30, 0.78, 0.92, 1.0),
                unlit: false,
            )),
            velocity: None,
            collider2d: None,
            camera: None,
            script: None,
        ),
    ],
)"#;
        let path = std::env::temp_dir().join(format!("flopr_arena_3d_compat_{}.ron", std::process::id()));
        std::fs::write(&path, legacy_ron).unwrap();
        world.load_scene_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(world.scene_name, "Arena3D");
        assert_eq!(world.list_entities().len(), 4);
    }

    #[test]
    fn hierarchy_world_transform_cycle_and_recursive_despawn() {
        let mut world = EngineWorld::new();
        let mut parent = EntityData::new_empty(0, "Parent");
        parent.transform.position = [100.0, 50.0, 0.0];
        let pid = world.spawn_from_data(parent);

        let mut child = EntityData::new_empty(0, "Child");
        child.parent = Some(pid);
        child.transform.position = [25.0, -10.0, 0.0];
        let cid = world.spawn_from_data(child);

        let mut grand = EntityData::new_empty(0, "GrandChild");
        grand.parent = Some(cid);
        grand.transform.position = [5.0, 5.0, 0.0];
        let gid = world.spawn_from_data(grand);

        let wt = world.world_transform(gid);
        assert!((wt.position[0] - 130.0).abs() < 0.01);
        assert!((wt.position[1] - 45.0).abs() < 0.01);

        assert!(world.set_parent(pid, Some(gid)).is_err());
        assert!(world.set_parent(pid, Some(pid)).is_err());

        world.despawn(pid).unwrap();
        assert!(world.get_entity_data(pid).is_none());
        assert!(world.get_entity_data(cid).is_none());
        assert!(world.get_entity_data(gid).is_none());
    }

    #[test]
    fn tilemap_collisions_raycast_and_ui_buttons() {
        let mut world = EngineWorld::new();
        world.viewport_size = [800, 600];

        let mut tm = EntityData::new_empty(0, "GroundTiles");
        let mut tilemap = TileMap2D::default();
        tilemap.tile_size = [32.0, 32.0];
        tilemap.tiles.insert((0, -2), 0);
        tilemap.tiles.insert((1, -2), 0);
        tm.tilemap = Some(tilemap);
        let tm_id = world.spawn_from_data(tm);

        let mut player = EntityData::new_empty(0, "Player");
        player.transform.position = [16.0, 0.0, 0.0];
        player.collider2d = Some(Collider2D {
            half_extents: [12.0, 16.0],
            ..Default::default()
        });
        player.rigidbody2d = Some(RigidBody2D::default());
        let pid = world.spawn_from_data(player);

        let mut btn = EntityData::new_empty(0, "StartBtn");
        btn.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 20.0],
            size: [120.0, 40.0],
            kind: UiKind::Button {
                text: String::from("Start"),
                font_size: 16.0,
                color: [0.2, 0.2, 0.4, 1.0],
                hover_color: [0.3, 0.3, 0.6, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("start_game"),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(btn);

        let hit = world
            .raycast_2d([16.0, 10.0], [0.0, -1.0], 200.0, u32::MAX, Some(pid), false)
            .unwrap();
        assert_eq!(hit.entity_id, tm_id);
        assert!((hit.point[1] - (-32.0)).abs() < 0.01);

        world.input.mouse_pos = [50.0, 35.0];
        world.input.set_mouse_button("left", true);
        for _ in 0..20 {
            world.step_physics(1.0 / 60.0);
            world.input.begin_frame();
        }
        assert!(world.is_entity_grounded(pid));
        assert!(
            world
                .pending_events
                .contains(&(String::from("start_game"), String::from("StartBtn")))
        );
    }

    #[test]
    fn one_way_platform_and_ghost_edge_tilemap_work() {
        let mut world = EngineWorld::new();

        let mut plat = EntityData::new_empty(0, "OneWay");
        plat.transform.position = [0.0, 0.0, 0.0];
        plat.collider2d = Some(Collider2D {
            half_extents: [60.0, 8.0],
            is_static: true,
            is_one_way: true,
            ..Default::default()
        });
        world.spawn_from_data(plat);

        let mut jumper = EntityData::new_empty(0, "Jumper");
        jumper.transform.position = [0.0, -20.0, 0.0];
        jumper.velocity = Some(Velocity {
            linear: [0.0, 300.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        jumper.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        let jid = world.spawn_from_data(jumper);

        for _ in 0..8 {
            world.step_physics(1.0 / 60.0);
        }
        assert!(world.get_entity_data(jid).unwrap().transform.position[1] > 10.0);

        let mut d = world.get_entity_data(jid).unwrap();
        d.transform.position = [0.0, 20.0, 0.0];
        d.velocity = Some(Velocity {
            linear: [0.0, -120.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        d.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 1.0,
            ..Default::default()
        });
        world.update_entity_data(d).unwrap();

        for _ in 0..5 {
            world.step_physics(1.0 / 60.0);
        }
        let landed = world.get_entity_data(jid).unwrap();
        assert!((landed.transform.position[1] - 18.0).abs() < 0.05);
        assert!(world.is_entity_grounded(jid));

        let mut tm_world = EngineWorld::new();
        tm_world.gravity = [0.0, -300.0];
        let mut tm_ent = EntityData::new_empty(0, "FloorTiles");
        let mut tm = TileMap2D::default();
        tm.tile_size = [32.0, 32.0];
        for c in 0..5 {
            tm.tiles.insert((c, 0), 0);
        }
        tm_ent.tilemap = Some(tm);
        tm_world.spawn_from_data(tm_ent);

        let mut runner = EntityData::new_empty(0, "Runner");
        runner.transform.position = [10.0, 42.0, 0.0];
        runner.velocity = Some(Velocity {
            linear: [300.0, 0.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        runner.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        runner.rigidbody2d = Some(RigidBody2D::default());
        let rid = tm_world.spawn_from_data(runner);

        for _ in 0..24 {
            tm_world.step_physics(1.0 / 60.0);
        }
        let r_after = tm_world.get_entity_data(rid).unwrap();
        assert!(r_after.transform.position[0] > 110.0);
        assert!(tm_world.is_entity_grounded(rid));
    }

    #[test]
    fn enter_exit_events_camera_follow_rng_and_input_release() {
        let mut world = EngineWorld::new();

        let mut zone = EntityData::new_empty(0, "Zone");
        zone.transform.position = [0.0, 0.0, 0.0];
        zone.collider2d = Some(Collider2D {
            half_extents: [15.0, 15.0],
            is_static: true,
            is_trigger: true,
            ..Default::default()
        });
        world.spawn_from_data(zone);

        let mut mover = EntityData::new_empty(0, "Mover");
        mover.transform.position = [0.0, 0.0, 0.0];
        mover.collider2d = Some(Collider2D {
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        let mid = world.spawn_from_data(mover);

        let mut cam = EntityData::new_empty(0, "Cam");
        cam.transform.position = [0.0, 0.0, 0.0];
        cam.camera = Some(Camera {
            follow_target: Some(String::from("Mover")),
            follow_smooth: 0.0,
            bounds_min: Some([-50.0, -50.0]),
            bounds_max: Some([40.0, 50.0]),
            ..Default::default()
        });
        let cid = world.spawn_from_data(cam);

        world.step_physics(1.0 / 60.0);
        assert_eq!(world.trigger_enter_events.len(), 1);
        assert!(world.trigger_exit_events.is_empty());

        world.step_physics(1.0 / 60.0);
        assert!(world.trigger_enter_events.is_empty());
        assert_eq!(world.trigger_events.len(), 1);

        let mut mdata = world.get_entity_data(mid).unwrap();
        mdata.transform.position = [100.0, 0.0, 0.0];
        world.update_entity_data(mdata).unwrap();
        world.trigger_camera_shake(5.0, 0.2);

        world.step_physics(1.0 / 60.0);
        assert_eq!(world.trigger_exit_events.len(), 1);
        let cam_pos = world.get_entity_data(cid).unwrap().transform.position;
        assert!((cam_pos[0] - 40.0).abs() < 0.01);
        assert!(world.camera_shake_offset[0].abs() <= 5.0);

        world.input.set_key_down("space", true);
        world.input.begin_frame();
        world.input.set_key_down("space", false);
        assert!(world.input.is_key_just_released("space"));
        assert!(world.input.is_action_just_released("jump", &world.input_map));

        world.seed_rng(12345);
        let a = world.rand_int(1, 100);
        world.seed_rng(12345);
        let b = world.rand_int(1, 100);
        assert_eq!(a, b);
    }

    #[test]
    fn particles_timers_tweens_and_tile_tools_work() {
        let mut world = EngineWorld::new();
        let mut fx = EntityData::new_empty(0, "Fx");
        fx.particles = Some(ParticleEmitter2D {
            emitting: false,
            rate: 0.0,
            max_particles: 32,
            lifetime: [0.5, 0.5],
            ..Default::default()
        });
        let fx_id = world.spawn_from_data(fx);
        world.emit_particle_burst(fx_id, 6);
        world.step_physics(0.1);
        let live_count = world.get_entity_data(fx_id).unwrap().particles.unwrap().particles.len();
        assert_eq!(live_count, 6);
        world.step_physics(0.5);
        let after_count = world.get_entity_data(fx_id).unwrap().particles.unwrap().particles.len();
        assert_eq!(after_count, 0);

        world.start_timer(fx_id, String::from("cd"), 0.25, false, String::from("done"), String::from("1"));
        assert!(world.has_timer(fx_id, "cd"));
        world.step_physics(0.3);
        assert!(!world.has_timer(fx_id, "cd"));
        assert!(world.pending_events.contains(&(String::from("done"), String::from("1"))));

        world.start_tween(fx_id, TweenProperty::PosX, 100.0, 0.5, EasingKind::EaseOut);
        world.step_physics(0.25);
        let mid_x = world.get_entity_data(fx_id).unwrap().transform.position[0];
        assert!(mid_x > 50.0 && mid_x < 100.0);
        world.step_physics(0.3);
        let end_x = world.get_entity_data(fx_id).unwrap().transform.position[0];
        assert!((end_x - 100.0).abs() < 0.01);

        let mut tm = TileMap2D::default();
        assert_eq!(tm.fill_rect((0, 0), (3, 3), Some(1)), 16);
        assert_eq!(tm.fill_rect((1, 1), (2, 2), None), 4);
        assert_eq!(tm.flood_fill((1, 1), Some(2), 100), 4);
        assert_eq!(tm.tiles.get(&(2, 2)), Some(&2));
    }

    #[test]
    fn circle_colliders_ccd_and_raycast_work() {
        let mut world = EngineWorld::new();
        let mut wall = EntityData::new_empty(0, "ThinWall");
        wall.transform.position = [50.0, 0.0, 0.0];
        wall.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [4.0, 50.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(wall);

        let mut bullet = EntityData::new_empty(0, "Bullet");
        bullet.transform.position = [0.0, 0.0, 0.0];
        bullet.velocity = Some(Velocity {
            linear: [3000.0, 0.0, 0.0],
            angular_deg: [0.0, 0.0, 0.0],
        });
        bullet.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Circle { radius: 4.0 },
            ccd: true,
            ..Default::default()
        });
        let bid = world.spawn_from_data(bullet);

        world.step_physics(1.0 / 30.0);
        let bx = world.get_entity_data(bid).unwrap().transform.position[0];
        assert!(bx < 46.5);
        assert!(!world.collision_enter_events.is_empty());

        let mut target = EntityData::new_empty(0, "Orb");
        target.transform.position = [0.0, 100.0, 0.0];
        target.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Circle { radius: 10.0 },
            is_static: true,
            ..Default::default()
        });
        let tid = world.spawn_from_data(target);
        let hit = world
            .raycast_2d([-50.0, 100.0], [1.0, 0.0], 100.0, u32::MAX, None, false)
            .unwrap();
        assert_eq!(hit.entity_id, tid);
        assert!((hit.distance - 40.0).abs() < 0.01);
        assert_eq!(world.pick_entity_2d([4.0, 104.0]), Some(tid));
    }

    #[test]
    fn hierarchical_prefabs_ui_layout_and_asset_pack_work() {
        let dir = std::env::temp_dir().join("flopr_m4_core_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenes")).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let mut config = ProjectConfig::default();
        config.start_scene = String::from("scenes/main.ron");
        world.project_config = Some(config.clone());
        std::fs::write(
            dir.join("project.ron"),
            ron::ser::to_string_pretty(&config, Default::default()).unwrap(),
        )
        .unwrap();

        let mut root = EntityData::new_empty(0, "Ship");
        root.transform.position = [10.0, 20.0, 0.0];
        let rid = world.spawn_from_data(root);
        let mut turret = EntityData::new_empty(0, "Turret");
        turret.parent = Some(rid);
        turret.transform.position = [5.0, 0.0, 0.0];
        world.spawn_from_data(turret);

        world.save_prefab(rid, "prefabs/ship.ron").unwrap();
        let spawned_root = world
            .spawn_prefab("prefabs/ship.ron", Some([100.0, 50.0, 0.0]), None)
            .unwrap();
        let children = world.children_of(Some(spawned_root));
        assert_eq!(children.len(), 1);
        let child_wt = world.world_transform(children[0]);
        assert!((child_wt.position[0] - 105.0).abs() < 0.01);

        let mut row = EntityData::new_empty(0, "Row");
        row.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 10.0],
            size: [300.0, 60.0],
            kind: UiKind::HBox {
                spacing: 12.0,
                padding: [8.0, 6.0, 8.0, 6.0],
                bg_color: [0.1, 0.1, 0.1, 0.8],
                align: UiAlign::Start,
                justify: UiAlign::Start,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let row_id = world.spawn_from_data(row);

        let mut b1 = EntityData::new_empty(0, "BtnA");
        b1.parent = Some(row_id);
        b1.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [80.0, 30.0],
            kind: UiKind::Button {
                text: String::from("A"),
                font_size: 14.0,
                color: [0.3, 0.3, 0.5, 1.0],
                hover_color: [0.4, 0.4, 0.6, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("btn_a"),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(b1);

        let mut b2 = EntityData::new_empty(0, "BtnB");
        b2.parent = Some(row_id);
        b2.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [80.0, 30.0],
            kind: UiKind::Button {
                text: String::from("B"),
                font_size: 14.0,
                color: [0.3, 0.3, 0.5, 1.0],
                hover_color: [0.4, 0.4, 0.6, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("btn_b"),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(b2);

        world.viewport_size = [800, 600];
        world.input.mouse_pos = [125.0, 25.0];
        world.input.set_mouse_button("left", true);
        world.step_ui_buttons();
        assert!(world.clicked_ui_buttons.contains("BtnB"));

        world.save_scene_file(Some(&dir.join("scenes/main.ron"))).unwrap();
        let pack_path = dir.join("game.fpk");
        let (count, bytes) = AssetPack::pack_project_dir(&dir, &pack_path).unwrap();
        assert!(count >= 3 && bytes > 16);

        let mut packed_world = EngineWorld::new();
        packed_world.open_pack(&pack_path).unwrap();
        assert!(packed_world.find_id_by_name("BtnB").is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_hbox_vbox_align_and_justify_layout_rects() {
        let mut world = EngineWorld::new();
        world.viewport_size = [800, 600];

        let mut hbox = EntityData::new_empty(0, "CenteredRow");
        hbox.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [200.0, 80.0],
            kind: UiKind::HBox {
                spacing: 10.0,
                padding: [10.0, 10.0, 10.0, 10.0],
                bg_color: [0.0; 4],
                align: UiAlign::Center,
                justify: UiAlign::Center,
            },
            ..Default::default()
        });
        let hid = world.spawn_from_data(hbox);

        let mut c1 = EntityData::new_empty(0, "C1");
        c1.parent = Some(hid);
        c1.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [40.0, 20.0],
            kind: UiKind::Panel {
                color: [1.0; 4],
                border_color: [0.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0; 2],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let c1_id = world.spawn_from_data(c1);

        let mut c2 = EntityData::new_empty(0, "C2");
        c2.parent = Some(hid);
        c2.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [50.0, 20.0],
            kind: UiKind::Panel {
                color: [1.0; 4],
                border_color: [0.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0; 2],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let c2_id = world.spawn_from_data(c2);

        let mut vbox = EntityData::new_empty(0, "StretchCol");
        vbox.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 100.0],
            size: [120.0, 140.0],
            kind: UiKind::VBox {
                spacing: 10.0,
                padding: [10.0, 10.0, 10.0, 10.0],
                bg_color: [0.0; 4],
                align: UiAlign::Stretch,
                justify: UiAlign::End,
            },
            ..Default::default()
        });
        let vid = world.spawn_from_data(vbox);

        let mut vchild = EntityData::new_empty(0, "VChild");
        vchild.parent = Some(vid);
        vchild.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [30.0, 40.0],
            kind: UiKind::Panel {
                color: [1.0; 4],
                border_color: [0.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0; 2],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let vchild_id = world.spawn_from_data(vchild);

        let rects = world.resolve_all_ui_rects(800.0, 600.0);
        let (r1, _) = rects[&c1_id];
        let (r2, _) = rects[&c2_id];
        assert!((r1[0] - 50.0).abs() < 1e-3, "r1={r1:?}");
        assert!((r1[1] - 30.0).abs() < 1e-3, "r1={r1:?}");
        assert!((r2[0] - 100.0).abs() < 1e-3, "r2={r2:?}");

        let (rv, _) = rects[&vchild_id];
        assert!((rv[0] - 10.0).abs() < 1e-3, "rv={rv:?}");
        assert!((rv[2] - 100.0).abs() < 1e-3, "rv={rv:?}");
        assert!((rv[1] - 190.0).abs() < 1e-3, "rv={rv:?}");
    }

    #[test]
    fn named_anim_clips_ui_alpha_tween_and_ron_compat() {
        let legacy_label_ron = r#"Label(
            text: "Hello",
            font_size: 16.0,
            color: (1.0, 1.0, 1.0, 1.0),
            font: None,
        )"#;
        let decoded_label: UiKind = ron::from_str(legacy_label_ron).unwrap();
        assert!(matches!(
            decoded_label,
            UiKind::Label {
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                ..
            }
        ));

        let legacy_anim_ron = r#"(
            fps: 12.0,
            start_frame: 1,
            end_frame: 4,
            looping: true,
            playing: true,
        )"#;
        let decoded_anim: SpriteAnimation = ron::from_str(legacy_anim_ron).unwrap();
        assert!(decoded_anim.clips.is_empty());
        assert!(decoded_anim.current_clip.is_none());
        assert_eq!(decoded_anim.active_params(), (1, 4, 12.0, true));

        let mut world = EngineWorld::new();
        let mut clips = std::collections::BTreeMap::new();
        clips.insert(
            String::from("idle"),
            SpriteAnimClip {
                start_frame: 0,
                end_frame: 1,
                fps: 4.0,
                looping: true,
            },
        );
        clips.insert(
            String::from("run"),
            SpriteAnimClip {
                start_frame: 2,
                end_frame: 5,
                fps: 10.0,
                looping: true,
            },
        );

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.sprite = Some(Sprite2D {
            sheet_grid: [6, 1],
            frame: 0,
            ..Default::default()
        });
        hero.animation = Some(SpriteAnimation {
            clips,
            current_clip: Some(String::from("idle")),
            ..Default::default()
        });
        let hid = world.spawn_from_data(hero);

        {
            let mut hdata = world.get_entity_data(hid).unwrap();
            let anim = hdata.animation.as_mut().unwrap();
            assert!(anim.play_clip("run"));
            assert!(!anim.play_clip("missing"));
            world.update_entity_data(hdata).unwrap();
        }
        world.step_physics(0.11);
        let after_run = world.get_entity_data(hid).unwrap();
        assert_eq!(after_run.sprite.unwrap().frame, 3);
        let mut hdata2 = world.get_entity_data(hid).unwrap();
        hdata2.animation.as_mut().unwrap().timer = 0.05;
        assert!(hdata2.animation.as_mut().unwrap().play_clip("run"));
        assert!((hdata2.animation.as_ref().unwrap().timer - 0.05).abs() < 0.001);

        let mut panel = EntityData::new_empty(0, "FadePanel");
        panel.ui = Some(UiElement {
            kind: UiKind::Panel {
                color: [0.0, 0.0, 0.0, 1.0],
                border_color: [1.0, 1.0, 1.0, 1.0],
                border_width: 1.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let pid = world.spawn_from_data(panel);
        world.start_tween(pid, TweenProperty::Alpha, 0.0, 0.2, EasingKind::Linear);
        world.step_physics(0.1);
        let mid_alpha = world.get_entity_data(pid).unwrap().ui.unwrap().alpha();
        assert!((mid_alpha - 0.5).abs() < 0.05);
        world.step_physics(0.15);
        let end_alpha = world.get_entity_data(pid).unwrap().ui.unwrap().alpha();
        assert!(end_alpha < 0.01);

        let mut lbl = EntityData::new_empty(0, "FadeLabel");
        lbl.ui = Some(UiElement::default());
        let lid = world.spawn_from_data(lbl);
        world.start_tween(lid, TweenProperty::Alpha, 0.25, 0.1, EasingKind::Linear);
        world.step_physics(0.12);
        let lbl_alpha = world.get_entity_data(lid).unwrap().ui.unwrap().alpha();
        assert!((lbl_alpha - 0.25).abs() < 0.01);
    }

    #[test]
    fn input_modifier_variants_and_mouse_wheel() {
        let mut input = InputState::default();
        input.set_key_down("lshift", true);
        input.set_key_down("right_ctrl", true);
        input.set_key_down("lalt", true);
        input.mouse_wheel += 2.5;

        assert!(input.is_key_down("lshift"));
        assert!(input.is_key_down("shift"));
        assert!(input.is_key_just_pressed("shift"));
        assert!(input.is_key_down("rctrl"));
        assert!(input.is_key_down("ctrl"));
        assert!(input.is_key_down("alt"));
        assert!((input.mouse_wheel - 2.5).abs() < 0.001);

        input.begin_frame();
        assert!(!input.is_key_just_pressed("shift"));
        assert!((input.mouse_wheel - 0.0).abs() < 0.001);

        input.set_key_down("lshift", false);
        assert!(input.is_key_just_released("shift"));
        assert!(!input.is_key_down("shift"));
    }

    #[test]
    fn stress_test_500_entities_and_tilemap() {
        let mut world = EngineWorld::new();
        world.gravity = [0.0, 0.0];

        let mut tm = TileMap2D::default();
        for row in 0..100 {
            for col in 0..100 {
                let tid = if row == 0 || row == 99 || col == 0 || col == 99 {
                    1
                } else {
                    0
                };
                tm.tiles.insert((col, row), tid);
            }
        }
        tm.solid_tiles.insert(1);
        let mut map_ent = EntityData::new_empty(0, "BigMap");
        map_ent.tilemap = Some(tm);
        world.spawn_from_data(map_ent);

        let mut lbl_ent = EntityData::new_empty(0, "StressLabel");
        lbl_ent.ui = Some(UiElement::default());
        world.spawn_from_data(lbl_ent);

        let mut first_dyn_id = 0u64;
        for i in 0..500 {
            let mut ent = EntityData::new_empty(0, format!("Actor{i}"));
            ent.transform.position = [
                100.0 + (i % 25) as f32 * 80.0,
                100.0 + (i / 25) as f32 * 80.0,
                0.0,
            ];
            ent.sprite = Some(Sprite2D::default());
            ent.collider2d = Some(Collider2D {
                half_extents: [12.0, 12.0],
                ..Default::default()
            });
            ent.velocity = Some(Velocity {
                linear: [30.0, -20.0, 0.0],
                angular_deg: [0.0, 0.0, 0.0],
            });
            let id = world.spawn_from_data(ent);
            if i == 0 {
                first_dyn_id = id;
            }
        }

        for _ in 0..10 {
            world.step_physics(1.0 / 60.0);
        }

        assert!(world.set_entity_position_2d(first_dyn_id, [512.0, 512.0]));
        assert!(world.set_entity_velocity_2d(first_dyn_id, [120.0, -40.0]));
        assert!(world.set_entity_active(first_dyn_id, false));
        assert!(world.set_tile_by_name("BigMap", 50, 50, Some(1)));
        assert!(world.set_ui_text_by_name("StressLabel", String::from("OK")));
        assert!(world.set_ui_visible_chars_by_name("StressLabel", Some(1)));
        assert!(world.set_ui_alpha_by_name("StressLabel", 0.5));

        let actor = world.get_entity_data(first_dyn_id).unwrap();
        assert!(!actor.active);
        assert!((actor.transform.position[0] - 512.0).abs() < 0.01);
        assert!((actor.velocity.unwrap().linear[0] - 120.0).abs() < 0.01);
        let map_data = world
            .get_entity_data(world.find_id_by_name("BigMap").unwrap())
            .unwrap();
        assert_eq!(map_data.tilemap.unwrap().tiles.get(&(50, 50)), Some(&1));
        let ui_data = world
            .get_entity_data(world.find_id_by_name("StressLabel").unwrap())
            .unwrap()
            .ui
            .unwrap();
        assert!((ui_data.alpha() - 0.5).abs() < 0.01);
    }

    #[test]
    fn stage3_spatial_hash_overlap_persistent_additive_and_prefab_sync() {
        let dir = std::env::temp_dir().join("flopr_core_stage3_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        std::fs::create_dir_all(dir.join("prefabs")).unwrap();

        let mut enemy_tpl = EntityData::new_empty(0, "Enemy");
        enemy_tpl.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            color: [1.0, 0.2, 0.2, 1.0],
            ..Default::default()
        });
        enemy_tpl.collider2d = Some(Collider2D {
            half_extents: [12.0, 12.0],
            ..Default::default()
        });
        let mut tpl_params = std::collections::BTreeMap::new();
        tpl_params.insert(String::from("hp"), ScriptValue::Int(10));
        enemy_tpl.script = Some(Script {
            path: String::from("scripts/enemy.rhai"),
            params: tpl_params,
        });
        std::fs::write(
            dir.join("prefabs/enemy.ron"),
            ron::to_string(&enemy_tpl).unwrap(),
        )
        .unwrap();

        let mut next_hero = EntityData::new_empty(1, "ConflictObj");
        next_hero.transform.position = [300.0, 0.0, 0.0];
        let mut next_child = EntityData::new_empty(2, "ConflictChild");
        next_child.parent = Some(1);
        let scene2 = SceneData {
            name: String::from("Level2"),
            entities: vec![next_hero, next_child],
            ..Default::default()
        };
        std::fs::write(
            dir.join("scenes/level2.ron"),
            ron::to_string(&scene2).unwrap(),
        )
        .unwrap();

        let hud_scene = SceneData {
            name: String::from("HudOverlay"),
            entities: vec![
                EntityData::new_empty(1, "HudRoot"),
                {
                    let mut c = EntityData::new_empty(2, "HudChild");
                    c.parent = Some(1);
                    c
                },
            ],
            ..Default::default()
        };
        std::fs::write(
            dir.join("scenes/hud.ron"),
            ron::to_string(&hud_scene).unwrap(),
        )
        .unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut persist = EntityData::new_empty(1, "GameManager");
        persist.persistent = true;
        let pm_id = world.spawn_from_data(persist);
        let mut p_child = EntityData::new_empty(0, "ManagerChild");
        p_child.parent = Some(pm_id);
        world.spawn_from_data(p_child);

        let e1 = world
            .spawn_prefab_with_params(
                None,
                "prefabs/enemy.ron",
                Some([50.0, 0.0, 0.0]),
                Some(String::from("EnemyA")),
                Some(std::collections::BTreeMap::from([(
                    String::from("hp"),
                    ScriptValue::Int(99),
                )])),
            )
            .unwrap();
        let e2 = world
            .spawn_prefab("prefabs/enemy.ron", Some([250.0, 0.0, 0.0]), Some(String::from("EnemyB")))
            .unwrap();

        let near = world.overlap_circle_2d([40.0, 0.0], 25.0, u32::MAX, true);
        assert_eq!(near, vec![e1]);
        let box_hits = world.overlap_box_2d([250.0, 0.0], [15.0, 15.0], u32::MAX, true);
        assert_eq!(box_hits, vec![e2]);
        let pt_hits = world.point_query_2d([55.0, 5.0], u32::MAX, true);
        assert_eq!(pt_hits, vec![e1]);

        enemy_tpl.sprite.as_mut().unwrap().size = [48.0, 48.0];
        std::fs::write(
            dir.join("prefabs/enemy.ron"),
            ron::to_string(&enemy_tpl).unwrap(),
        )
        .unwrap();
        let synced = world.sync_prefab_instances("prefabs/enemy.ron").unwrap();
        assert_eq!(synced, 2);
        let e1_data = world.get_entity_data(e1).unwrap();
        assert!((e1_data.sprite.unwrap().size[0] - 48.0).abs() < 0.01);
        assert!((e1_data.transform.position[0] - 50.0).abs() < 0.01);
        assert_eq!(
            e1_data.script.unwrap().params.get("hp"),
            Some(&ScriptValue::Int(99))
        );

        world.load_scene("scenes/level2.ron").unwrap();
        assert_eq!(world.find_id_by_name("GameManager"), Some(pm_id));
        assert!(world.find_id_by_name("ManagerChild").is_some());
        let conflict_id = world.find_id_by_name("ConflictObj").unwrap();
        assert_ne!(conflict_id, pm_id);
        let child_data = world
            .get_entity_data(world.find_id_by_name("ConflictChild").unwrap())
            .unwrap();
        assert_eq!(child_data.parent, Some(conflict_id));

        let added = world.load_scene_additive("scenes/hud.ron").unwrap();
        assert_eq!(added.len(), 2);
        let hud_root = world.find_id_by_name("HudRoot").unwrap();
        let hud_child = world
            .get_entity_data(world.find_id_by_name("HudChild").unwrap())
            .unwrap();
        assert_eq!(hud_child.parent, Some(hud_root));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage5_ui_v2_focus_rich_text_anim_player_and_tilemap_tools() {
        let mut world = EngineWorld::new();
        world.viewport_size = [800, 600];

        let mut scroll = EntityData::new_empty(0, "ScrollBox");
        scroll.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 10.0],
            size: [200.0, 100.0],
            kind: UiKind::ScrollContainer {
                scroll_y: 20.0,
                content_height: 300.0,
                spacing: 4.0,
                padding: [6.0; 4],
                bg_color: [0.1, 0.1, 0.1, 0.8],
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let scroll_id = world.spawn_from_data(scroll);

        let mut grid = EntityData::new_empty(0, "Grid");
        grid.parent = Some(scroll_id);
        grid.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [180.0, 80.0],
            kind: UiKind::GridContainer {
                columns: 2,
                spacing: [6.0, 6.0],
                padding: [4.0; 4],
                bg_color: [0.15, 0.15, 0.2, 0.7],
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let grid_id = world.spawn_from_data(grid);

        for idx in 0..3 {
            let mut item = EntityData::new_empty(0, format!("Cell{idx}"));
            item.parent = Some(grid_id);
            item.ui = Some(UiElement {
                size: [40.0, 20.0],
                offset: [0.0, 0.0],
                ..Default::default()
            });
            world.spawn_from_data(item);
        }
        let rects = world.resolve_all_ui_rects(800.0, 600.0);
        let c0 = rects[&world.find_id_by_name("Cell0").unwrap()].0;
        let c2 = rects[&world.find_id_by_name("Cell2").unwrap()].0;
        assert!((c0[0] - c2[0]).abs() < 0.01);
        assert!(c2[1] > c0[1] + 20.0);

        let mut toggle = EntityData::new_empty(0, "MuteToggle");
        toggle.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [20.0, 140.0],
            size: [150.0, 28.0],
            kind: UiKind::Toggle {
                checked: false,
                label: String::from("Mute"),
                font_size: 16.0,
                box_color: [0.2, 0.2, 0.2, 1.0],
                check_color: [0.3, 0.9, 0.4, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("on_mute"),
                font: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(toggle);

        let mut slider = EntityData::new_empty(0, "VolSlider");
        slider.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [20.0, 180.0],
            size: [160.0, 24.0],
            kind: UiKind::Slider {
                value: 0.5,
                min: 0.0,
                max: 1.0,
                track_color: [0.2, 0.2, 0.2, 1.0],
                fill_color: [0.3, 0.6, 1.0, 1.0],
                knob_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("on_vol"),
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(slider);

        let mut input = EntityData::new_empty(0, "NameBox");
        input.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [20.0, 220.0],
            size: [180.0, 30.0],
            kind: UiKind::TextInput {
                text: String::new(),
                placeholder: String::from("Name"),
                font_size: 16.0,
                bg_color: [0.1, 0.1, 0.15, 1.0],
                border_color: [0.4, 0.6, 0.9, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("on_submit"),
                font: None,
                max_len: 12,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(input);

        world.input.set_key_down("tab", true);
        world.step_ui_buttons();
        world.input.begin_frame();
        world.input.set_key_down("tab", false);
        assert_eq!(world.focused_ui_name().as_deref(), Some("MuteToggle"));

        world.input.set_key_down("gamepad_south", true);
        world.step_ui_buttons();
        world.input.begin_frame();
        world.input.set_key_down("gamepad_south", false);
        assert_eq!(world.get_ui_value("MuteToggle"), Some(ScriptValue::Bool(true)));

        world.input.set_key_down("tab", true);
        world.step_ui_buttons();
        world.input.begin_frame();
        world.input.set_key_down("tab", false);
        assert_eq!(world.focused_ui_name().as_deref(), Some("VolSlider"));
        world.input.set_key_down("gamepad_dpad_right", true);
        world.step_ui_buttons();
        world.input.begin_frame();
        world.input.set_key_down("gamepad_dpad_right", false);
        let sv = world.get_ui_value("VolSlider").unwrap().as_f64().unwrap();
        assert!(sv > 0.54 && sv < 0.56);

        world.set_focused_ui_by_name(Some("NameBox"));
        world.input.push_typed_char('H');
        world.input.push_typed_char('i');
        world.input.set_key_down("enter", true);
        world.step_ui_buttons();
        assert_eq!(
            world.get_ui_value("NameBox"),
            Some(ScriptValue::String(String::from("Hi")))
        );
        assert!(
            world
                .pending_events
                .iter()
                .any(|(ev, data)| ev == "on_submit" && data == "Hi")
        );

        let spans = parse_rich_text("A [color=#ff0000]Red[/color] [color=gold]Gold[/color]", [1.0; 4]);
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[1].text, "Red");
        assert!((spans[1].color[0] - 1.0).abs() < 0.01 && spans[1].color[1] < 0.01);

        let mut actor = EntityData::new_empty(0, "Mover");
        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("slide"),
            AnimClip {
                duration: 1.0,
                looping: false,
                tracks: vec![AnimTrack {
                    target: AnimTrackTarget::Position,
                    keyframes: vec![
                        AnimKeyframe {
                            time: 0.0,
                            value: KeyframeValue::Vec3([0.0, 0.0, 0.0]),
                            easing: EasingKind::Linear,
                        },
                        AnimKeyframe {
                            time: 1.0,
                            value: KeyframeValue::Vec3([100.0, 0.0, 0.0]),
                            easing: EasingKind::Linear,
                        },
                    ],
                }],
                events: vec![AnimEvent {
                    time: 0.4,
                    name: String::from("halfway"),
                    payload: String::from("ok"),
                }],
            },
        );
        actor.anim_player = Some(AnimationPlayer {
            clips,
            current_clip: String::from("slide"),
            playing: true,
            speed: 1.0,
            time: 0.0,
            ..Default::default()
        });
        let actor_id = world.spawn_from_data(actor);
        world.step_physics(0.5);
        let moved = world.get_entity_data(actor_id).unwrap();
        assert!((moved.transform.position[0] - 50.0).abs() < 0.5);
        assert!(
            world
                .pending_events
                .iter()
                .any(|(n, p)| n == "halfway" && p == "ok")
        );

        let mut tm = TileMap2D::default();
        tm.solid_tiles.insert(1);
        tm.tiles.insert((0, 0), 0);
        tm.tiles.insert((1, 0), 0);
        tm.tiles.insert((1, 1), 1);
        tm.tiles.insert((1, 2), 1);
        let path = find_path_astar(&tm, (0, 1), (2, 1), false, 500).unwrap();
        assert_eq!(path.first().copied(), Some((0, 1)));
        assert_eq!(path.last().copied(), Some((2, 1)));
        assert!(!path.contains(&(1, 1)));

        let mut auto_tm = TileMap2D::default();
        auto_tm.tiles.insert((0, 0), 5);
        auto_tm.tiles.insert((1, 0), 5);
        let mask = autotile_bitmask(&auto_tm, 0, 0, &[5]);
        assert_eq!(mask, 2);
        let mut mapping = [10u32; 16];
        mapping[2] = 22;
        apply_autotile(&mut auto_tm, &mapping, &[5]);
        assert_eq!(auto_tm.tiles.get(&(0, 0)), Some(&22));

        let tiled = r#"{"tilewidth":16,"tileheight":16,"tilesets":[{"firstgid":1,"columns":2,"tilecount":4}],"layers":[{"type":"tilelayer","name":"Ground","width":2,"height":2,"data":[1,2,0,3]}]}"#;
        let t_layers = import_tiled_json(tiled).unwrap();
        assert_eq!(t_layers.len(), 1);
        assert_eq!(t_layers[0].1.tiles.get(&(0, 1)), Some(&0));
        assert_eq!(t_layers[0].1.tiles.get(&(1, 0)), Some(&2));

        let ldtk = r#"{"levels":[{"identifier":"L0","layerInstances":[{"__identifier":"Tiles","__gridSize":16,"__cHei":2,"gridTiles":[{"px":[0,16],"t":7}]}]}]}"#;
        let l_layers = import_ldtk_json(ldtk).unwrap();
        assert_eq!(l_layers.len(), 1);
        assert_eq!(l_layers[0].1.tiles.get(&(0, 0)), Some(&7));
    }

    #[test]
    fn ui_clip_rects_and_id_based_mutations_work() {
        let mut world = EngineWorld::new();
        let mut outer = EntityData::new_empty(0, "OuterScroll");
        outer.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [20.0, 20.0],
            size: [200.0, 160.0],
            kind: UiKind::ScrollContainer {
                scroll_y: 10.0,
                content_height: 400.0,
                spacing: 4.0,
                padding: [8.0; 4],
                bg_color: [0.1, 0.1, 0.15, 0.9],
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let outer_id = world.spawn_from_data(outer);

        let mut inner = EntityData::new_empty(0, "InnerScroll");
        inner.parent = Some(outer_id);
        inner.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [180.0, 220.0],
            kind: UiKind::ScrollContainer {
                scroll_y: 0.0,
                content_height: 300.0,
                spacing: 4.0,
                padding: [4.0; 4],
                bg_color: [0.15, 0.15, 0.2, 0.9],
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        let inner_id = world.spawn_from_data(inner);

        let mut lbl = EntityData::new_empty(0, "ChildLbl");
        lbl.parent = Some(inner_id);
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [140.0, 24.0],
            kind: UiKind::Label {
                text: String::from("Item"),
                font_size: 14.0,
                color: [1.0; 4],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 2,
            visible: true,
            ..Default::default()
        });
        let lbl_id = world.spawn_from_data(lbl);

        let resolved = world.resolve_all_ui_rects(800.0, 600.0);
        let clips = world.resolve_ui_clip_rects(&resolved);
        assert_eq!(clips.get(&outer_id), None);
        assert_eq!(clips.get(&inner_id), Some(&[20.0, 20.0, 200.0, 160.0]));
        let lbl_clip = clips.get(&lbl_id).copied().unwrap();
        assert!((lbl_clip[0] - 28.0).abs() < 0.01);
        assert!((lbl_clip[1] - 20.0).abs() < 0.01);
        assert!((lbl_clip[2] - 180.0).abs() < 0.01);
        assert!((lbl_clip[3] - 160.0).abs() < 0.01);

        assert!(world.set_ui_text_by_id(lbl_id, String::from("Updated")));
        assert_eq!(
            world.get_ui_value_by_id(lbl_id),
            Some(ScriptValue::String(String::from("Updated")))
        );
        assert!(world.set_ui_alpha_by_id(lbl_id, 0.4));
        assert!((world.get_entity_data(lbl_id).unwrap().ui.unwrap().alpha() - 0.4).abs() < 0.01);
        assert!(world.set_ui_visible_chars_by_id(lbl_id, Some(3)));
        assert!(world.set_ui_visible_by_id(lbl_id, false));
        assert!(!world.get_entity_data(lbl_id).unwrap().ui.unwrap().visible);

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.sprite = Some(Sprite2D::default());
        hero.light2d = Some(PointLight2D::default());
        hero.collider2d = Some(Collider2D::default());
        let hero_id = world.spawn_from_data(hero);

        assert!(world.set_entity_shader_params(hero_id, [1.0, 0.5, 0.25, 0.75]));
        assert!(world.set_entity_light(hero_id, [0.2, 0.6, 1.0], 2.5, 320.0));
        assert!(world.set_entity_light_enabled(hero_id, false));
        assert!(world.set_entity_collider_layer(hero_id, 4, 12));
        assert!(world.set_entity_collider_trigger(hero_id, true));

        let data = world.get_entity_data(hero_id).unwrap();
        assert_eq!(data.sprite.unwrap().shader_params, [1.0, 0.5, 0.25, 0.75]);
        let l = data.light2d.unwrap();
        assert_eq!(l.color, [0.2, 0.6, 1.0]);
        assert!((l.intensity - 2.5).abs() < 0.01);
        assert!((l.radius - 320.0).abs() < 0.01);
        assert!(!l.enabled);
        let c = data.collider2d.unwrap();
        assert_eq!(c.layer, 4);
        assert_eq!(c.mask, 12);
        assert!(c.is_trigger);
    }

    #[test]
    fn block2_obb_mass_friction_carry_crossfade_hierarchical_prefab_and_pack_bytes() {
        let mut world = EngineWorld::new();
        world.gravity = [0.0, 0.0];

        let mut ramp = EntityData::new_empty(0, "RotatedWall");
        ramp.transform.rotation_deg = [0.0, 0.0, 45.0];
        ramp.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [40.0, 10.0],
            is_static: true,
            ..Default::default()
        });
        let ramp_id = world.spawn_from_data(ramp);

        let obb_hit = world
            .raycast_2d([-80.0, 20.0], [1.0, 0.0], 200.0, u32::MAX, None, false)
            .unwrap();
        assert_eq!(obb_hit.entity_id, ramp_id);
        assert!(!world.overlap_circle_2d([22.0, 22.0], 6.0, u32::MAX, false).is_empty());

        let mut heavy = EntityData::new_empty(0, "Heavy");
        heavy.transform.position = [-30.0, -200.0, 0.0];
        heavy.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            restitution: 0.5,
            ..Default::default()
        });
        heavy.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            mass: 4.0,
            friction: 0.5,
            ..Default::default()
        });
        heavy.velocity = Some(Velocity {
            linear: [100.0, 0.0, 0.0],
            angular_deg: [0.0; 3],
        });
        let heavy_id = world.spawn_from_data(heavy);

        let mut light = EntityData::new_empty(0, "Light");
        light.transform.position = [-5.0, -200.0, 0.0];
        light.collider2d = Some(Collider2D {
            half_extents: [16.0, 16.0],
            restitution: 0.5,
            ..Default::default()
        });
        light.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            mass: 1.0,
            friction: 0.5,
            ..Default::default()
        });
        let light_id = world.spawn_from_data(light);

        world.step_physics(1.0 / 60.0);
        let hvx = world.get_entity_data(heavy_id).unwrap().velocity.unwrap().linear[0];
        let lvx = world.get_entity_data(light_id).unwrap().velocity.unwrap().linear[0];
        assert!(lvx > hvx && hvx > 55.0);

        let mut plat = EntityData::new_empty(0, "MovingPlat");
        plat.transform.position = [0.0, -400.0, 0.0];
        plat.collider2d = Some(Collider2D {
            half_extents: [64.0, 12.0],
            is_static: true,
            ..Default::default()
        });
        plat.velocity = Some(Velocity {
            linear: [120.0, 0.0, 0.0],
            angular_deg: [0.0; 3],
        });
        world.spawn_from_data(plat);

        let mut rider = EntityData::new_empty(0, "Rider");
        rider.transform.position = [0.0, -372.5, 0.0];
        rider.collider2d = Some(Collider2D {
            half_extents: [12.0, 16.0],
            ..Default::default()
        });
        rider.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        rider.velocity = Some(Velocity {
            linear: [0.0, -10.0, 0.0],
            angular_deg: [0.0; 3],
        });
        let rider_id = world.spawn_from_data(rider);
        world.step_physics(1.0 / 60.0);
        let rx = world.get_entity_data(rider_id).unwrap().transform.position[0];
        assert!(rx > 1.5);

        let mut kplat = EntityData::new_empty(0, "TransformLift");
        kplat.transform.position = [400.0, 0.0, 0.0];
        kplat.collider2d = Some(Collider2D {
            half_extents: [40.0, 8.0],
            is_kinematic: true,
            ..Default::default()
        });
        let kplat_id = world.spawn_from_data(kplat);

        let mut krider = EntityData::new_empty(0, "KRider");
        krider.transform.position = [400.0, 20.0, 0.0];
        krider.collider2d = Some(Collider2D {
            half_extents: [10.0, 12.0],
            ..Default::default()
        });
        krider.rigidbody2d = Some(RigidBody2D::default());
        let krider_id = world.spawn_from_data(krider);
        world.step_physics(1.0 / 60.0);
        let x0 = world.get_entity_data(krider_id).unwrap().transform.position[0];
        let y0 = world.get_entity_data(krider_id).unwrap().transform.position[1];

        world.set_entity_position_2d(kplat_id, [404.0, 2.0]);
        world.step_physics(1.0 / 60.0);
        let pos1 = world.get_entity_data(krider_id).unwrap().transform.position;
        assert!((pos1[0] - (x0 + 4.0)).abs() < 0.1, "pos1={pos1:?}");
        assert!(pos1[1] >= y0 + 1.5, "up carry failed: pos1={pos1:?}");

        world.set_entity_position_2d(kplat_id, [407.0, 0.0]);
        world.step_physics(1.0 / 60.0);
        let pos2 = world.get_entity_data(krider_id).unwrap().transform.position;
        assert!((pos2[0] - (pos1[0] + 3.0)).abs() < 0.1, "pos2={pos2:?}");
        assert!(pos2[1] < pos1[1], "down carry failed: pos2={pos2:?}");

        let mut clips = BTreeMap::new();
        clips.insert(
            String::from("a"),
            AnimClip {
                duration: 1.0,
                looping: true,
                tracks: vec![AnimTrack {
                    target: AnimTrackTarget::Position,
                    keyframes: vec![AnimKeyframe {
                        time: 0.0,
                        value: KeyframeValue::Vec3([0.0, 0.0, 0.0]),
                        easing: EasingKind::Linear,
                    }],
                }],
                events: Vec::new(),
            },
        );
        clips.insert(
            String::from("b"),
            AnimClip {
                duration: 1.0,
                looping: true,
                tracks: vec![AnimTrack {
                    target: AnimTrackTarget::Position,
                    keyframes: vec![AnimKeyframe {
                        time: 0.0,
                        value: KeyframeValue::Vec3([100.0, 0.0, 0.0]),
                        easing: EasingKind::Linear,
                    }],
                }],
                events: Vec::new(),
            },
        );
        let mut anim_ent = EntityData::new_empty(0, "AnimActor");
        let mut ap = AnimationPlayer {
            clips,
            current_clip: String::from("a"),
            playing: true,
            ..Default::default()
        };
        ap.crossfade("b", 0.5);
        anim_ent.anim_player = Some(ap);
        let anim_id = world.spawn_from_data(anim_ent);
        world.step_physics(0.25);
        let ax = world.get_entity_data(anim_id).unwrap().transform.position[0];
        assert!((ax - 50.0).abs() < 1.0);

        let dir = std::env::temp_dir().join("flopr_core_block2_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        std::fs::create_dir_all(dir.join("prefabs")).unwrap();
        let cfg = ProjectConfig::default();
        std::fs::write(dir.join("project.ron"), ron::to_string(&cfg).unwrap()).unwrap();
        std::fs::write(
            dir.join("scenes/main.ron"),
            ron::to_string(&SceneData::default()).unwrap(),
        )
        .unwrap();

        let mut root_tpl = EntityData::new_empty(1, "Turret");
        root_tpl.sprite = Some(Sprite2D::default());
        let mut barrel_tpl = EntityData::new_empty(2, "Barrel");
        barrel_tpl.parent = Some(1);
        barrel_tpl.sprite = Some(Sprite2D {
            size: [16.0, 8.0],
            ..Default::default()
        });
        let mut prefab = PrefabData {
            root: root_tpl.clone(),
            children: vec![barrel_tpl.clone()],
        };
        std::fs::write(
            dir.join("prefabs/turret.ron"),
            ron::to_string(&prefab).unwrap(),
        )
        .unwrap();

        let mut w2 = EngineWorld::new();
        w2.open_project(&dir).unwrap();
        let t_id = w2
            .spawn_prefab("prefabs/turret.ron", Some([100.0, 50.0, 0.0]), None)
            .unwrap();
        assert_eq!(w2.children_of(Some(t_id)).len(), 1);

        prefab.children[0].sprite.as_mut().unwrap().size = [32.0, 12.0];
        let mut muzzle_tpl = EntityData::new_empty(3, "Muzzle");
        muzzle_tpl.parent = Some(2);
        prefab.children.push(muzzle_tpl);
        std::fs::write(
            dir.join("prefabs/turret.ron"),
            ron::to_string(&prefab).unwrap(),
        )
        .unwrap();

        assert_eq!(w2.sync_prefab_instances("prefabs/turret.ron").unwrap(), 1);
        let barrel_id = w2.children_of(Some(t_id))[0];
        let barrel_data = w2.get_entity_data(barrel_id).unwrap();
        assert!((barrel_data.sprite.unwrap().size[0] - 32.0).abs() < 0.01);
        assert_eq!(w2.children_of(Some(barrel_id)).len(), 1);

        let pack_path = dir.join("game.fpk");
        AssetPack::pack_project_dir(&dir, &pack_path).unwrap();
        let pack_bytes = std::fs::read(&pack_path).unwrap();
        let mut w_mem = EngineWorld::new();
        w_mem.open_pack_bytes(&pack_bytes).unwrap();
        assert_eq!(w_mem.scene_name, "Main");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn block3_core_physics_input_lifecycle_and_pathfinding() {
        let mut tm = TileMap2D::default();
        tm.tile_size = [32.0, 32.0];
        tm.solid = true;
        tm.tiles.insert((1, 0), 1);
        tm.tiles.insert((1, 1), 1);
        tm.tiles.insert((1, 2), 1);
        let path = tilemap_tools::find_path_astar(&tm, (0, 1), (2, 1), false, 1024).unwrap();
        assert!(!path.contains(&(1, 1)));
        assert_eq!(path.last().copied(), Some((2, 1)));

        let hit = physics::raycast_tilemap_dda(
            [16.0, 16.0],
            [1.0, 0.0],
            200.0,
            [0.0, 0.0],
            [32.0, 32.0],
            &tm.tiles,
            true,
            &tm.solid_tiles,
        )
        .expect("expected DDA tilemap hit");
        assert!((hit.0 - 16.0).abs() < 0.05);
        assert_eq!(hit.1, [-1.0, 0.0]);

        let mut world = EngineWorld::new();
        let mut p_ent = EntityData::new_empty(0, "Persist");
        p_ent.persistent = true;
        let pid = world.spawn_from_data(p_ent);

        let mut t_ent = EntityData::new_empty(0, "TempUi");
        t_ent.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [80.0, 24.0],
            kind: UiKind::Button {
                text: String::from("B"),
                font_size: 14.0,
                color: [1.0; 4],
                hover_color: [1.0; 4],
                text_color: [1.0; 4],
                event: String::from("go"),
                font: None,
                texture: None,
                pixel_art: false,
                nine_slice: None,
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let tid = world.spawn_from_data(t_ent);
        world.focused_ui_id = Some(tid);
        world.start_timer(pid, String::from("keep"), 2.0, false, String::new(), String::new());
        world.start_timer(tid, String::from("drop"), 2.0, false, String::new(), String::new());
        world.start_tween(pid, TweenProperty::PosX, 50.0, 1.0, EasingKind::Linear);
        world.start_tween(tid, TweenProperty::PosX, 50.0, 1.0, EasingKind::Linear);
        world.time_scale = 0.5;
        let gen0 = world.scene_generation;

        world.despawn(tid).unwrap();
        assert_eq!(world.focused_ui_id, None);
        assert!(!world.has_timer(tid, "drop"));
        assert!(world.has_timer(pid, "keep"));
        assert_eq!(world.tweens.len(), 1);

        world.load_scene_data_preserving_persistent(&SceneData::default());
        assert_eq!(world.scene_generation, gen0 + 1);
        assert!(world.has_timer(pid, "keep"));
        assert_eq!(world.tweens.len(), 1);
        assert!((world.time_scale - 0.5).abs() < 1e-5);

        let mut w_bounce = EngineWorld::new();
        w_bounce.gravity = [0.0, 0.0];
        let mut floor = EntityData::new_empty(0, "BounceFloor");
        floor.transform.position = [0.0, 0.0, 0.0];
        floor.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [100.0, 10.0],
            is_static: true,
            restitution: 1.0,
            ..Default::default()
        });
        w_bounce.spawn_from_data(floor);

        let mut ball = EntityData::new_empty(0, "Ball");
        ball.transform.position = [0.0, 19.0, 0.0];
        ball.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        ball.velocity = Some(Velocity {
            linear: [0.0, -200.0, 0.0],
            angular_deg: [0.0; 3],
        });
        ball.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Circle { radius: 8.0 },
            restitution: 0.0,
            ..Default::default()
        });
        let bid = w_bounce.spawn_from_data(ball);
        w_bounce.step_physics(1.0 / 60.0);
        let b_after = w_bounce.get_entity_data(bid).unwrap();
        assert!(b_after.velocity.unwrap().linear[1] > 100.0);

        let mut w_ccd = EngineWorld::new();
        w_ccd.gravity = [0.0, 0.0];
        let mut thin_wall = EntityData::new_empty(0, "ThinFloor");
        thin_wall.transform.position = [0.0, 0.0, 0.0];
        thin_wall.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [200.0, 5.0],
            is_static: true,
            ..Default::default()
        });
        w_ccd.spawn_from_data(thin_wall);

        let mut bullet = EntityData::new_empty(0, "FastBullet");
        bullet.transform.position = [0.0, 40.0, 0.0];
        bullet.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        bullet.velocity = Some(Velocity {
            linear: [0.0, -5000.0, 0.0],
            angular_deg: [0.0; 3],
        });
        bullet.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Circle { radius: 4.0 },
            ccd: true,
            ..Default::default()
        });
        let bul_id = w_ccd.spawn_from_data(bullet);

        let mut slow = EntityData::new_empty(0, "SlowBox");
        slow.transform.position = [40.0, 30.0, 0.0];
        slow.transform.rotation_deg = [0.0, 0.0, 45.0];
        slow.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        slow.velocity = Some(Velocity {
            linear: [60.0, 0.0, 0.0],
            angular_deg: [0.0; 3],
        });
        slow.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        let sid = w_ccd.spawn_from_data(slow);

        w_ccd.step_physics(1.0 / 60.0);
        let bul_after = w_ccd.get_entity_data(bul_id).unwrap();
        assert!(bul_after.transform.position[1] >= 5.0);
        let slow_after = w_ccd.get_entity_data(sid).unwrap();
        assert!((slow_after.transform.position[0] - 41.0).abs() < 0.05);

        let mut w_tm = EngineWorld::new();
        w_tm.gravity = [0.0, 0.0];
        let mut tm_ent = EntityData::new_empty(0, "WallMap");
        let mut wall_tm = TileMap2D::default();
        wall_tm.tile_size = [32.0, 32.0];
        wall_tm.solid = true;
        wall_tm.tiles.insert((0, 0), 1);
        tm_ent.tilemap = Some(wall_tm);
        w_tm.spawn_from_data(tm_ent);

        let mut rot_box = EntityData::new_empty(0, "RotBox");
        rot_box.transform.position = [16.0, 48.0, 0.0];
        rot_box.transform.rotation_deg = [0.0, 0.0, 45.0];
        rot_box.rigidbody2d = Some(RigidBody2D {
            gravity_scale: 0.0,
            ..Default::default()
        });
        rot_box.velocity = Some(Velocity {
            linear: [0.0, -300.0, 0.0],
            angular_deg: [0.0; 3],
        });
        rot_box.collider2d = Some(Collider2D {
            shape: ColliderShape2D::Box,
            half_extents: [10.0, 10.0],
            ..Default::default()
        });
        let rbid = w_tm.spawn_from_data(rot_box);
        w_tm.step_physics(1.0 / 60.0);
        assert!(w_tm.is_entity_grounded(rbid));

        let mut input = InputState::default();
        input.begin_frame();
        input.set_key_down("lshift", true);
        input.set_key_down("rshift", true);
        assert!(input.is_key_down("shift"));

        input.begin_frame();
        input.set_key_down("lshift", false);
        assert!(input.is_key_down("shift"));
        assert!(!input.is_key_just_released("shift"));

        input.begin_frame();
        input.set_key_down("rshift", false);
        assert!(!input.is_key_down("shift"));
        assert!(input.is_key_just_released("shift"));

        input.begin_frame();
        input.set_gamepad_button_for(1, "south", true);
        input.set_gamepad_axis_for(1, "left_x", 0.75);
        assert!(!input.is_gamepad_button_down(0, "south"));
        assert!(input.is_gamepad_button_down(1, "south"));
        assert!(input.is_gamepad_button_just_pressed(1, "south"));
        assert!((input.gamepad_axis_for(1, "left_x") - 0.75).abs() < 1e-5);
        assert_eq!(input.connected_gamepads(), vec![1]);
    }

    #[test]
    fn block4_android_touch_input_and_project_config_compat() {
        let mut input = InputState::default();
        input.begin_frame();
        input.on_touch_start(1, [100.0, 200.0], [10.0, 20.0]);
        input.on_touch_start(2, [300.0, 400.0], [30.0, 40.0]);
        assert_eq!(input.touch_count(), 2);
        assert_eq!(input.just_started_touches.len(), 2);

        input.begin_frame();
        assert!(input.just_started_touches.is_empty());
        input.on_touch_move(1, [120.0, 210.0], [12.0, 21.0]);
        let t1 = input.touch_by_id(1).unwrap();
        assert_eq!(t1.start_pos, [100.0, 200.0]);
        assert_eq!(t1.delta, [20.0, 10.0]);

        input.begin_frame();
        assert_eq!(input.touch_by_id(1).unwrap().delta, [0.0, 0.0]);
        input.on_touch_end(2, [305.0, 405.0], [31.0, 41.0]);
        assert_eq!(input.touch_count(), 1);
        assert_eq!(input.just_ended_touches.len(), 1);
        assert_eq!(input.just_ended_touches[0].id, 2);

        input.clear_touches();
        assert_eq!(input.touch_count(), 0);

        let legacy_ron = r#"(
            name: "LegacyGame",
            start_scene: "scenes/main.ron",
            default_view: Mode2D,
            fixed_dt: 0.016666668,
        )"#;
        let legacy_cfg: ProjectConfig = ron::from_str(legacy_ron).unwrap();
        assert_eq!(legacy_cfg.icon_path, None);
        assert_eq!(legacy_cfg.android.package_id, "com.flopr.game");
        assert_eq!(legacy_cfg.android.orientation, "landscape");
        assert!(legacy_cfg.startup.enabled);
        assert_eq!(legacy_cfg.startup.logo_mode, StartupLogoMode::EngineLogo);
        assert_eq!(legacy_cfg.startup.min_duration, 0.0);

        let mut custom_cfg = ProjectConfig::default();
        custom_cfg.icon_path = Some(String::from("assets/textures/icon.png"));
        custom_cfg.android.package_id = String::from("com.studio.pixelquest");
        custom_cfg.android.orientation = String::from("portrait");
        custom_cfg.android.min_sdk = 28;
        custom_cfg.startup.enabled = false;
        custom_cfg.startup.logo_mode = StartupLogoMode::CustomImage;
        custom_cfg.startup.custom_logo_path = Some(String::from("assets/logo.png"));
        custom_cfg.startup.min_duration = 0.5;
        let encoded = ron::to_string(&custom_cfg).unwrap();
        let decoded: ProjectConfig = ron::from_str(&encoded).unwrap();
        assert_eq!(decoded.icon_path.as_deref(), Some("assets/textures/icon.png"));
        assert_eq!(decoded.android.package_id, "com.studio.pixelquest");
        assert_eq!(decoded.android.orientation, "portrait");
        assert_eq!(decoded.android.min_sdk, 28);
        assert!(!decoded.startup.enabled);
        assert_eq!(decoded.startup.logo_mode, StartupLogoMode::CustomImage);
        assert_eq!(
            decoded.startup.custom_logo_path.as_deref(),
            Some("assets/logo.png")
        );
        assert_eq!(decoded.startup.min_duration, 0.5);
    }

    #[test]
    fn startup_animation_style_ron_compat() {
        let legacy_ron = r#"(
            enabled: true,
            logo_mode: EngineLogo,
            show_progress_bar: true,
            show_title: true,
        )"#;
        let decoded: StartupConfig = ron::from_str(legacy_ron).unwrap();
        assert_eq!(
            decoded.animation_style,
            StartupAnimationStyle::MorphingEmblem
        );

        for style in [
            StartupAnimationStyle::MorphingEmblem,
            StartupAnimationStyle::MinimalSweep,
            StartupAnimationStyle::CinematicFade,
            StartupAnimationStyle::None,
        ] {
            let mut cfg = StartupConfig::default();
            cfg.animation_style = style;
            let ron_str = ron::to_string(&cfg).unwrap();
            let roundtrip: StartupConfig = ron::from_str(&ron_str).unwrap();
            assert_eq!(roundtrip.animation_style, style);
        }
    }

    #[test]
    fn pivot_picking_fit_camera_hover_and_ron_compat() {
        let mut world = EngineWorld::new();
        world.viewport_size = [2520, 1080];

        let mut prop = EntityData::new_empty(0, "Standee");
        prop.transform.position = [0.0, 0.0, 0.0];
        prop.sprite = Some(Sprite2D {
            size: [32.0, 48.0],
            pivot: [0.5, 0.0],
            y_sort: true,
            y_sort_offset: -2.0,
            ..Default::default()
        });
        let prop_id = world.spawn_from_data(prop);
        assert_eq!(world.pick_entity_2d([0.0, 20.0]), Some(prop_id));
        assert_eq!(world.pick_entity_2d([0.0, -5.0]), None);

        let mut cam = EntityData::new_empty(0, "FitCam");
        cam.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_width: Some(1280.0),
            virtual_height: Some(720.0),
            aspect_mode: CameraAspectMode::Fit,
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let vp_wide = world.compute_camera_viewport_rect(2520.0, 1080.0);
        assert!((vp_wide[0] - 300.0).abs() < 0.5);
        assert!(vp_wide[1].abs() < 0.5);
        assert!((vp_wide[2] - 1920.0).abs() < 0.5);
        assert!((vp_wide[3] - 1080.0).abs() < 0.5);

        let vp_tall = world.compute_camera_viewport_rect(800.0, 600.0);
        assert!(vp_tall[0].abs() < 0.5);
        assert!((vp_tall[1] - 75.0).abs() < 0.5);
        assert!((vp_tall[2] - 800.0).abs() < 0.5);
        assert!((vp_tall[3] - 450.0).abs() < 0.5);

        let wcenter = world.screen_to_world_2d([1260.0, 540.0], [2520, 1080], None);
        assert!(wcenter[0].abs() < 0.5 && wcenter[1].abs() < 0.5);

        let mut btn = EntityData::new_empty(0, "HoverBtn");
        btn.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [200.0, 40.0],
            kind: UiKind::Button {
                text: String::from("Play"),
                font_size: 16.0,
                color: [0.2, 0.2, 0.3, 1.0],
                hover_color: [0.4, 0.4, 0.5, 1.0],
                text_color: [1.0; 4],
                event: String::from("play"),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 6.0,
                border_color: [1.0; 4],
                border_width: 1.0,
                pressed_color: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        let btn_id = world.spawn_from_data(btn);

        let rects = world.resolve_all_ui_rects(2520.0, 1080.0);
        assert!((rects[&btn_id].0[0] - 300.0).abs() < 0.5);

        world.input.mouse_pos = [350.0, 20.0];
        world.step_physics(0.016);
        assert!(world.hovered_ui_elements.contains("HoverBtn"));
        assert!(world.hovered_ui_ids.contains(&btn_id));
        assert!(world.clicked_ui_buttons.is_empty());

        world.set_ui_color_by_name("HoverBtn", [0.9, 0.1, 0.2, 0.8]);
        world.set_ui_offset_by_name("HoverBtn", [12.0, 24.0]);
        world.set_ui_size_by_name("HoverBtn", [240.0, 60.0]);
        let updated = world.get_entity_data(btn_id).unwrap().ui.unwrap();
        assert_eq!(updated.offset, [12.0, 24.0]);
        assert_eq!(updated.size, [240.0, 60.0]);
        assert!(matches!(updated.kind, UiKind::Button { color, .. } if (color[0] - 0.9).abs() < 1e-5));

        let legacy_sp: Sprite2D =
            ron::from_str("(size: (32.0, 32.0), color: (1.0, 1.0, 1.0, 1.0), layer: 0)").unwrap();
        assert_eq!(legacy_sp.pivot, [0.5, 0.5]);
        assert_eq!(legacy_sp.y_sort_offset, 0.0);

        let legacy_cam: Camera = ron::from_str(
            "(mode: Ortho2D(zoom: 1.0), active: true, clear_color: (0.0, 0.0, 0.0, 1.0))",
        )
        .unwrap();
        assert_eq!(legacy_cam.virtual_width, None);
        assert_eq!(legacy_cam.aspect_mode, CameraAspectMode::Expand);

        let legacy_ui: UiElement = ron::from_str(
            r#"(anchor: TopLeft, offset: (0.0, 0.0), size: (100.0, 30.0), kind: Panel(color: (0.1, 0.1, 0.1, 1.0), border_color: (1.0, 1.0, 1.0, 1.0), border_width: 1.0), layer: 0, visible: true)"#,
        )
        .unwrap();
        assert!(legacy_ui.show_focus_ring);
        assert!(legacy_ui.focus_color.is_none());
    }

    #[test]
    fn particle_auto_despawn_ui_tweens_and_group_visibility() {
        let legacy_em: ParticleEmitter2D = ron::from_str(
            "(emitting: false, one_shot: true, rate: 0.0, max_particles: 16)",
        )
        .unwrap();
        assert!(!legacy_em.auto_despawn);

        let mut world = EngineWorld::new();
        let mut burst = EntityData::new_empty(0, "Burst");
        burst.particles = Some(ParticleEmitter2D {
            emitting: false,
            one_shot: true,
            auto_despawn: true,
            rate: 0.0,
            max_particles: 8,
            lifetime: [0.1, 0.1],
            burst_queue: 4,
            ..Default::default()
        });
        let burst_id = world.spawn_from_data(burst);
        world.step_physics(0.05);
        assert!(world.get_entity_data(burst_id).is_some());
        world.step_physics(0.1);
        assert!(world.get_entity_data(burst_id).is_none());

        let mut root_ui = EntityData::new_empty(0, "MenuGroup");
        root_ui.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [200.0, 100.0],
            visible: true,
            kind: UiKind::Panel {
                color: [0.2, 0.3, 0.4, 1.0],
                border_color: [1.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        let root_id = world.spawn_from_data(root_ui);

        let mut child_ui = EntityData::new_empty(0, "MenuChild");
        child_ui.parent = Some(root_id);
        child_ui.ui = Some(UiElement::default());
        let child_id = world.spawn_from_data(child_ui);

        assert!(world.set_ui_group_visible_by_name("MenuGroup", false));
        assert!(!world.get_entity_data(root_id).unwrap().ui.unwrap().visible);
        assert!(!world.get_entity_data(child_id).unwrap().ui.unwrap().visible);
        assert!(world.set_ui_group_visible_by_name("MenuGroup", true));
        assert!(world.get_entity_data(child_id).unwrap().ui.unwrap().visible);

        world.start_tween(root_id, TweenProperty::UiOffsetX, 100.0, 0.5, EasingKind::Linear);
        world.start_tween(root_id, TweenProperty::UiOffsetY, 50.0, 0.5, EasingKind::Linear);
        world.start_tween(root_id, TweenProperty::UiWidth, 300.0, 0.5, EasingKind::Linear);
        world.start_tween(root_id, TweenProperty::UiHeight, 150.0, 0.5, EasingKind::Linear);
        world.start_tween(root_id, TweenProperty::ColorR, 0.8, 0.5, EasingKind::Linear);
        world.step_physics(0.5);
        let ui_after = world.get_entity_data(root_id).unwrap().ui.unwrap();
        assert!((ui_after.offset[0] - 100.0).abs() < 1e-3);
        assert!((ui_after.offset[1] - 50.0).abs() < 1e-3);
        assert!((ui_after.size[0] - 300.0).abs() < 1e-3);
        assert!((ui_after.size[1] - 150.0).abs() < 1e-3);
        assert!((ui_after.color_rgba()[0] - 0.8).abs() < 1e-3);
    }

    #[test]
    fn stage_a_and_c_unload_transition_and_ron_compat() {
        let dir = std::env::temp_dir().join("flopr_core_stage_ac_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenes")).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());
        let hero = EntityData::new_empty(0, "Hero");
        world.spawn_from_data(hero);

        let popup = EntityData::new_empty(1, "PopupPanel");
        let overlay_scene = SceneData {
            name: String::from("overlay"),
            entities: vec![popup],
            ..Default::default()
        };
        std::fs::write(
            dir.join("scenes/overlay.ron"),
            ron::ser::to_string_pretty(&overlay_scene, Default::default()).unwrap(),
        )
        .unwrap();
        world.load_scene_additive("scenes/overlay.ron").unwrap();
        assert!(world.find_id_by_name("PopupPanel").is_some());
        assert!(world.find_id_by_name("Hero").is_some());

        let removed = world.unload_scene("scenes/overlay.ron");
        assert_eq!(removed, 1);
        assert!(world.find_id_by_name("PopupPanel").is_none());
        assert!(world.find_id_by_name("Hero").is_some());
        assert_eq!(world.unload_scene("scenes/overlay.ron"), 0);

        world.start_scene_transition(
            String::from("scenes/next.ron"),
            0.4,
            [0.1, 0.2, 0.3, 1.0],
        );
        assert!(world.step_scene_transition(0.1).is_none());
        let (col_mid_out, a_mid_out) = world.scene_transition_overlay().unwrap();
        assert!((col_mid_out[0] - 0.1).abs() < 1e-4);
        assert!((a_mid_out - 0.5).abs() < 1e-3);

        let triggered = world.step_scene_transition(0.1);
        assert_eq!(triggered.as_deref(), Some("scenes/next.ron"));

        assert!(world.step_scene_transition(0.1).is_none());
        let (_, a_mid_in) = world.scene_transition_overlay().unwrap();
        assert!((a_mid_in - 0.5).abs() < 1e-3);

        assert!(world.step_scene_transition(0.15).is_none());
        assert!(world.scene_transition.is_none());
        assert!(world.scene_transition_overlay().is_none());

        let legacy_light: PointLight2D =
            ron::from_str("(color: (1.0, 0.5, 0.2), intensity: 2.0, radius: 120.0, enabled: true)")
                .unwrap();
        assert!(legacy_light.cone_angle_deg.abs() < 1e-4);
        assert!((legacy_light.direction_deg - 0.0).abs() < 1e-4);
        assert!((legacy_light.cone_softness - 0.25).abs() < 1e-4);

        let legacy_lbl: UiKind =
            ron::from_str("Label(text: \"Hi\", font_size: 14.0, color: (1.0, 1.0, 1.0, 1.0))")
                .unwrap();
        assert!(matches!(
            legacy_lbl,
            UiKind::Label {
                outline_color: None,
                outline_width,
                ..
            } if outline_width == 0.0
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scene3d_primitives_gltf_and_picking_work() {
        for kind in [
            MeshKind::Cube,
            MeshKind::Plane,
            MeshKind::Pyramid,
            MeshKind::Sphere,
            MeshKind::Capsule,
            MeshKind::Cylinder,
            MeshKind::Cone,
            MeshKind::Torus,
        ] {
            let mesh = build_primitive(kind);
            assert!(!mesh.vertices.is_empty());
            assert!(!mesh.indices.is_empty());
            assert_eq!(mesh.indices.len() % 3, 0);
            for v in &mesh.vertices {
                let nlen = glam::Vec3::from_array(v.normal).length();
                assert!((nlen - 1.0).abs() < 0.05);
            }
        }

        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        let mut sphere = EntityData::new_empty(0, "TargetSphere");
        sphere.transform.position = [0.0, 0.0, -5.0];
        sphere.mesh = Some(Mesh3D {
            kind: MeshKind::Sphere,
            ..Default::default()
        });
        sphere.material3d = Some(Material3D::default());
        sphere.light3d = Some(Light3D::default());
        let sid = world.spawn_from_data(sphere);

        let ray = Ray3D {
            origin: [0.0, 0.0, 0.0],
            dir: [0.0, 0.0, -1.0],
        };
        let hit = pick_entity_3d(&world, ray, 100.0).unwrap();
        assert_eq!(hit.entity_id, sid);
        assert!((hit.distance - 4.5).abs() < 0.1);

        let scene = world.to_scene_data();
        let ron_str = ron::to_string(&scene).unwrap();
        let decoded: SceneData = ron::from_str(&ron_str).unwrap();
        assert_eq!(decoded.entities.len(), 1);
        assert!(decoded.entities[0].material3d.is_some());
        assert!(decoded.entities[0].light3d.is_some());

        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mut bin = Vec::new();
        for f in positions {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],"meshes":[{{"name":"Tri","primitives":[{{"attributes":{{"POSITION":0}}}}]}}]}}"#,
            bin.len(),
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while json_bytes.len() % 4 != 0 {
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

        let asset = parse_gltf_bytes(&glb, None).unwrap();
        assert_eq!(asset.meshes.len(), 1);
        assert_eq!(asset.meshes[0].primitives[0].mesh.vertices.len(), 3);
        assert_eq!(asset.meshes[0].primitives[0].mesh.indices, vec![0, 1, 2]);
    }

    #[test]
    fn world_3d_physics_and_character_work() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut floor = EntityData::new_empty(0, "Floor3D");
        floor.transform.position = [0.0, -0.5, 0.0];
        floor.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut ball = EntityData::new_empty(0, "Ball");
        ball.transform.position = [0.0, 2.0, 0.0];
        ball.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Sphere { radius: 0.5 },
            ..Default::default()
        });
        ball.rigidbody3d = Some(RigidBody3D::default());
        ball.velocity = Some(Velocity::default());
        let bid = world.spawn_from_data(ball);

        for _ in 0..90 {
            world.step_physics(1.0 / 60.0);
        }
        assert!(world.is_entity_grounded_3d(bid));
        let b_pos = world.get_entity_data(bid).unwrap().transform.position;
        assert!(b_pos[1] >= 0.45 && b_pos[1] < 0.7);
    }

    #[test]
    fn legacy_material3d_ron_without_stylize_fields_deserializes() {
        let legacy_ron = r#"(
            base_color: (0.8, 0.4, 0.2, 1.0),
            metallic: 0.1,
            roughness: 0.7,
            toon_steps: 3,
        )"#;
        let mat: Material3D = ron::from_str(legacy_ron).unwrap();
        assert_eq!(mat.toon_steps, 3);
        assert!(mat.shadow_color.is_none());
        assert_eq!(mat.outline_width, 0.0);
        assert!((mat.outline_color[0] - 0.12).abs() < 1e-4);
        assert_eq!(mat.clearcoat, 0.0);
        assert!((mat.clearcoat_roughness - 0.15).abs() < 1e-4);
        assert_eq!(mat.subsurface, 0.0);
        assert_eq!(mat.sheen, 0.0);
    }

    #[test]
    fn environment3d_presets_and_tonemap_modes_work() {
        let studio = Environment3D::from_preset("studio").unwrap();
        assert_eq!(studio.tonemap, TonemapMode3D::AgX);
        assert_eq!(studio.sky_mode, SkyMode3D::Gradient);
        assert!(Environment3D::from_preset("daylight").is_some());
        let stylized = Environment3D::from_preset("stylized").unwrap();
        assert_eq!(stylized.tonemap, TonemapMode3D::Neutral);
        assert!(Environment3D::from_preset("sci-fi").is_some());
        assert!(Environment3D::from_preset("unknown").is_none());
    }

    #[test]
    fn input_mouse_delta_window_focus_and_character_resize_work() {
        let mut input = InputState::default();
        assert!(input.window_focused);
        input.add_mouse_delta(12.5, -4.0);
        input.add_mouse_delta(2.5, 1.0);
        input.add_mouse_delta(f32::NAN, f32::INFINITY);
        assert_eq!(input.mouse_delta, [15.0, -3.0]);

        input.set_window_focused(false);
        assert!(!input.window_focused);
        assert!(input.focus_just_lost);
        assert!(!input.focus_just_gained);

        input.begin_frame();
        assert_eq!(input.mouse_delta, [0.0, 0.0]);
        assert!(!input.focus_just_lost);
        assert!(!input.window_focused);

        input.set_window_focused(true);
        assert!(input.window_focused);
        assert!(input.focus_just_gained);

        let mut world = EngineWorld::new();
        let mut player = EntityData::new_empty(0, "Player");
        player.transform.position = [0.0, 0.9, 0.0];
        player.character3d = Some(CharacterController3D {
            radius: 0.3,
            half_height: 0.6,
            ..Default::default()
        });
        let pid = world.spawn_from_data(player);

        let mut ceiling = EntityData::new_empty(0, "LowCeiling");
        ceiling.transform.position = [0.0, 1.65, 0.0];
        ceiling.collider3d = Some(Collider3D {
            shape: ColliderShape3D::Box {
                half_extents: [2.0, 0.25, 2.0],
            },
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(ceiling);

        // Shrink capsule (bottom stays at y = 0.0).
        assert!(world.set_character_size_3d(pid, Some(0.3), None));
        let pos_crouch = world.get_entity_data(pid).unwrap().transform.position[1];
        assert!((pos_crouch - 0.6).abs() < 1e-4, "pos_crouch={pos_crouch}");
        // Standing back up to half_height=0.6 (top reaches y=1.8) hits ceiling at y=1.4.
        assert!(!world.can_character_resize_3d(pid, 0.6, 0.3));
        assert!(world.can_character_resize_3d(pid, 0.4, 0.3));
    }

    #[test]
    fn ortho3d_ron_world_to_screen_and_billboard3d_compat_work() {
        let cam = Camera {
            mode: CameraMode::Ortho3D {
                ortho_height: 8.0,
                target: [1.0, 2.0, -3.0],
            },
            ..Default::default()
        };
        let encoded = ron::to_string(&cam).unwrap();
        let decoded: Camera = ron::from_str(&encoded).unwrap();
        assert_eq!(decoded, cam);

        let mut world = EngineWorld::new();
        let mut cam_ent = EntityData::new_empty(0, "OrthoCam");
        cam_ent.transform.position = [0.0, 0.0, 10.0];
        cam_ent.camera = Some(Camera {
            mode: CameraMode::Ortho3D {
                ortho_height: 10.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam_ent);

        let (p_near, vis_near) = world.world_to_screen_3d([2.0, 1.0, 5.0], [800, 600]);
        let (p_far, vis_far) = world.world_to_screen_3d([2.0, 1.0, -25.0], [800, 600]);
        assert!(vis_near && vis_far);
        assert!((p_near[0] - p_far[0]).abs() < 1e-3, "near={p_near:?} far={p_far:?}");
        assert!((p_near[1] - p_far[1]).abs() < 1e-3, "near={p_near:?} far={p_far:?}");
        assert!(p_near[0] > 400.0 && p_near[1] < 300.0);

        let legacy_bb_ron = r#"(
            size: (2.0, 3.0),
            color: (1.0, 0.9, 0.8, 1.0),
            texture: Some("hero.png"),
            pixel_art: true,
            cylindrical: true,
            unlit: true,
        )"#;
        let legacy_bb: Billboard3D = ron::from_str(legacy_bb_ron).unwrap();
        assert_eq!(legacy_bb.resolved_facing(), BillboardFacing3D::Cylindrical);
        assert_eq!(legacy_bb.pivot, [0.5, 0.5]);
        assert_eq!(legacy_bb.sheet_grid, [1, 1]);
        assert!((legacy_bb.alpha_cutoff - 0.5).abs() < 1e-5);
        assert!(!legacy_bb.cast_shadows);
        assert!(legacy_bb.receive_shadows);

        let mut actor = EntityData::new_empty(0, "BillboardActor");
        actor.billboard3d = Some(Billboard3D {
            sheet_grid: [4, 1],
            frame: 0,
            ..Default::default()
        });
        actor.animation = Some(SpriteAnimation {
            start_frame: 0,
            end_frame: 3,
            fps: 10.0,
            looping: true,
            playing: true,
            ..Default::default()
        });
        let aid = world.spawn_from_data(actor);
        world.step_physics(0.11);
        let updated = world.get_entity_data(aid).unwrap();
        assert_eq!(updated.billboard3d.unwrap().frame, 1);
    }

    #[test]
    fn block2b_material_shader_and_camera_render_target_ron_compat() {
        let legacy_mat: Material3D = ron::from_str("(base_color: (1.0, 0.5, 0.25, 1.0))").unwrap();
        assert!(legacy_mat.shader.is_none());
        assert_eq!(legacy_mat.shader_params, [0.0; 4]);

        let legacy_cam: Camera =
            ron::from_str("(mode: Perspective3D(fov_deg: 60.0, target: (0.0, 0.0, 0.0)), active: true, clear_color: (0.0, 0.0, 0.0, 1.0))").unwrap();
        assert!(legacy_cam.render_target.is_none());
        assert_eq!(legacy_cam.render_target_size, [256, 256]);
        assert!(legacy_cam.normalized_render_target().is_none());

        let mut rt_cam_a = Camera {
            render_target: Some(String::from("cam_main")),
            ..Default::default()
        };
        assert_eq!(rt_cam_a.normalized_render_target().as_deref(), Some("rt:cam_main"));
        rt_cam_a.render_target = Some(String::from("  rt:security "));
        assert_eq!(rt_cam_a.normalized_render_target().as_deref(), Some("rt:security"));

        let mut world = EngineWorld::new();
        let mut rtt1 = EntityData::new_empty(0, "SecCam1");
        rtt1.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            render_target: Some(String::from("sec1")),
            ..Default::default()
        });
        let id1 = world.spawn_from_data(rtt1);

        let mut main = EntityData::new_empty(0, "MainCam");
        main.transform.position = [0.0, 2.0, 5.0];
        main.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        let _main_id = world.spawn_from_data(main);

        let mut rtt2 = EntityData::new_empty(0, "SecCam2");
        rtt2.camera = Some(Camera {
            mode: CameraMode::Ortho3D {
                ortho_height: 4.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            render_target: Some(String::from("rt:sec2")),
            render_target_size: [128, 128],
            ..Default::default()
        });
        let id2 = world.spawn_from_data(rtt2);

        let (_tr, active_main) = world.active_camera().unwrap();
        assert!(active_main.normalized_render_target().is_none());

        let rtts = world.active_render_target_cameras();
        assert_eq!(rtts.len(), 2);
        assert_eq!(rtts[0].0, id1);
        assert_eq!(rtts[0].3, "rt:sec1");
        assert_eq!(rtts[1].0, id2);
        assert_eq!(rtts[1].3, "rt:sec2");
    }

    #[test]
    fn proc_mesh_registry_versions_normalizes_and_clears_on_scene_load() {
        let mut world = EngineWorld::new();
        let data = MeshData3D {
            vertices: vec![
                MeshVertex3D {
                    position: [-1.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 0.0],
                    ..Default::default()
                },
                MeshVertex3D {
                    position: [1.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 0.0],
                    ..Default::default()
                },
                MeshVertex3D {
                    position: [0.0, 1.0, 0.0],
                    normal: [0.0, 0.0, 0.0],
                    ..Default::default()
                },
            ],
            indices: vec![0, 1, 2, 0, 1, 99, 2],
            ..Default::default()
        };
        let path = world.register_proc_mesh_3d("proc:tri", data);
        assert_eq!(path, "proc:tri");
        let v1 = world.proc_mesh_version_for("tri").unwrap();
        let stored = world.get_proc_mesh_3d("proc:tri").unwrap();
        assert_eq!(stored.indices, vec![0, 1, 2]);
        assert!(stored.vertices.iter().all(|v| v.normal[2] > 0.99));

        assert_eq!(build_primitive_mesh_key("box"), Some("cube"));
        assert_eq!(build_primitive_mesh_key("QUAD"), Some("plane"));
        assert_eq!(build_primitive_mesh_key("cone"), Some("cone"));
        assert_eq!(build_primitive_mesh_key("unknown"), None);

        let updated = build_primitive(MeshKind::Cube);
        world.register_proc_mesh_3d("tri", updated);
        let v2 = world.proc_mesh_version_for("tri").unwrap();
        assert!(v2 > v1);

        world.load_scene_data(&SceneData::default());
        assert!(world.get_proc_mesh_3d("tri").is_none());
        assert!(world.proc_mesh_version_for("tri").is_none());
    }
}
