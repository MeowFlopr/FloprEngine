use super::*;
use crate::EntityData;

/// Run with cargo test -p flopr_core --release profile_static_scene -- --ignored --nocapture
#[test]
#[ignore = "manual CPU measurement; timings depend on the machine"]
fn profile_static_scene() {
    use std::time::Instant;

    let mut world = EngineWorld::new();
    for i in 0..1024 {
        let mut tile = EntityData::new_empty(0, "Tile");
        tile.transform.position = [(i % 32) as f32 * 4.0, (i / 32) as f32 * 4.0, 0.0];
        tile.collider2d = Some(Collider2D {
            half_extents: [2.0, 2.0],
            is_static: true,
            ..Default::default()
        });
        world.spawn_from_data(tile);
    }
    let mut sensor = EntityData::new_empty(0, "Sensor");
    sensor.transform.position = [62.0, 62.0, 0.0];
    sensor.collider2d = Some(Collider2D {
        half_extents: [7.0, 7.0],
        is_trigger: true,
        ..Default::default()
    });
    world.spawn_from_data(sensor);
    world.step_physics(1.0 / 60.0);
    assert_eq!(world.trigger_events.len(), 16);
    let mut samples = [0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..30 {
            world.step_physics(1.0 / 60.0);
        }
        *sample = start.elapsed().as_micros() / 30;
        assert_eq!(world.trigger_events.len(), 16);
    }
    samples.sort_unstable();
    println!(
        "1024 tiles + 1 sensor: {samples:?} us/tick, median = {}",
        samples[3]
    );
}

#[test]
fn negative_ray_hits_return_outward_normals_in_world_space() {
    let mut world = EngineWorld::new();
    let mut wall = EntityData::new_empty(0, "Wall");
    wall.collider2d = Some(Collider2D {
        is_static: true,
        half_extents: [10.0, 5.0],
        ..Default::default()
    });
    let id = world.spawn_from_data(wall);
    for (from, dir, normal, distance) in [
        ([20.0, 0.0], [-1.0, 0.0], [1.0, 0.0], 10.0),
        ([0.0, 20.0], [0.0, -1.0], [0.0, 1.0], 15.0),
    ] {
        let hit = world.raycast_2d(from, dir, 20.0, 1, None, false).unwrap();
        assert_eq!(hit.entity_id, id);
        assert_eq!(hit.normal, normal);
        assert_eq!(hit.distance, distance);
    }
    let rotated = intersect_ray_obb_2d(
        [0.0, 20.0],
        [0.0, -1.0],
        [0.0; 2],
        [10.0, 5.0],
        0.0,
        1.0,
        20.0,
    );
    assert_eq!(rotated, Some((10.0, [0.0, 1.0])));
    assert!(
        world
            .raycast_2d([20.0, 0.0], [f32::NAN, 1.0], 100.0, 1, None, false)
            .is_none()
    );
}

#[test]
fn diagonal_and_long_tile_rays_respect_distance_instead_of_cell_count() {
    let tiles = BTreeMap::from([((80, 80), 1), ((20_000, 0), 1)]);
    let cast = |dir: [f32; 2], limit| {
        raycast_tilemap_dda(
            [0.5, 0.5],
            dir,
            limit,
            [0.0, 0.0],
            [1.0, 1.0],
            &tiles,
            true,
            &BTreeSet::new(),
        )
    };
    assert!(cast([1.0; 2], 112.0).is_none());
    let (t, _) = cast([1.0; 2], 113.0).unwrap();
    assert!((t - 79.5 * 2.0f32.sqrt()).abs() < 0.001);
    assert_eq!(
        cast([1.0, 0.0], f32::INFINITY),
        Some((19_999.5, [-1.0, 0.0]))
    );
    assert!(cast([1.0, 0.0], 19_999.0).is_none());
}

#[test]
fn ccd_appends_contacts_across_substeps_and_fires_each_enter_once() {
    let mut world = EngineWorld::new();
    let mut area = EntityData::new_empty(0, "Area");
    area.collider2d = Some(Collider2D {
        is_trigger: true,
        is_static: true,
        half_extents: [100.0; 2],
        ..Default::default()
    });
    let area_id = world.spawn_from_data(area);
    let mut body = EntityData::new_empty(0, "Runner");
    body.collider2d = Some(Collider2D {
        ccd: true,
        half_extents: [1.0; 2],
        ..Default::default()
    });
    body.velocity = Some(Velocity {
        linear: [300.0, 0.0, 0.0],
        ..Default::default()
    });
    let runner_id = world.spawn_from_data(body);
    let mut prop = EntityData::new_empty(0, "Prop");
    prop.transform.position = [0.0, 20.0, 0.0];
    prop.collider2d = Some(Collider2D {
        is_static: true,
        half_extents: [3.0; 2],
        ..Default::default()
    });
    let prop_id = world.spawn_from_data(prop);
    world.step_physics(1.0 / 60.0);
    let pairs: Vec<_> = world
        .trigger_enter_events
        .iter()
        .map(|ev| (ev.entity_a, ev.entity_b))
        .collect();
    assert_eq!(pairs, [(area_id, prop_id), (area_id, runner_id)]);
    assert!(world.trigger_events.len() > 2);
    world.step_physics(1.0 / 60.0);
    assert!(world.trigger_enter_events.is_empty());
    assert!(world.trigger_exit_events.is_empty());
}

#[test]
fn lift_carries_a_rider_once_without_hopping_or_sinking() {
    let mut world = EngineWorld::new();
    world.gravity = [0.0, -980.0];
    let mut lift = EntityData::new_empty(0, "Lift");
    lift.collider2d = Some(Collider2D {
        half_extents: [36.0, 8.0],
        is_kinematic: true,
        ..Default::default()
    });
    let lift_id = world.spawn_from_data(lift);
    let mut rider = EntityData::new_empty(0, "Rider");
    rider.transform.position = [0.0, 20.0, 0.0];
    rider.collider2d = Some(Collider2D {
        half_extents: [10.0, 12.0],
        ..Default::default()
    });
    rider.rigidbody2d = Some(RigidBody2D::default());
    let rider_id = world.spawn_from_data(rider);
    world.step_physics(1.0 / 60.0);
    for [x, y] in [[3.0, 2.0], [5.0, 1.9], [8.0, 0.0], [9.0, -3.0]] {
        world.set_entity_position_2d(lift_id, [x, y]);
        world.step_physics(1.0 / 60.0);
        let after = world.get_entity_data(rider_id).unwrap();
        let pos = after.transform.position;
        assert!(
            (pos[0] - x).abs() < 0.001 && (pos[1] - y - 20.0).abs() < 0.001,
            "{pos:?}"
        );
        assert!(world.is_entity_grounded(rider_id));
        assert_eq!(after.velocity.unwrap().linear[1], 0.0);
    }
}
