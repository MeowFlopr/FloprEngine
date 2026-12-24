use super::*;
use glam::{Mat3, Quat, Vec3};

fn make_body(id: u64, pos: Vec3, shape: ColliderShape3D, is_dynamic: bool) -> BodyState3D {
    let mut b = BodyState3D {
        id,
        pos,
        rot: Quat::IDENTITY,
        scale: Vec3::ONE,
        vel: Vec3::ZERO,
        ang_vel: Vec3::ZERO,
        collider: Collider3D {
            shape,
            is_static: !is_dynamic,
            ..Default::default()
        },
        inv_mass: if is_dynamic { 1.0 } else { 0.0 },
        inv_inertia_local: Vec3::ZERO,
        inv_inertia_world: Mat3::ZERO,
        gravity_scale: 1.0,
        damping: 0.05,
        angular_damping: 0.1,
        max_speed: 0.0,
        lock_rotation: [false; 3],
        allow_sleep: true,
        is_sleeping: false,
        sleep_timer: 0.0,
        is_dynamic,
        is_kinematic: false,
        is_grounded: false,
        trimesh_idx: None,
        aabb: Aabb3D::from_center_half(pos, Vec3::ONE),
    };
    b.refresh_inertia();
    b.recompute_aabb(None);
    b
}

#[test]
fn off_center_box_drop_acquires_angular_velocity_and_tumbles() {
    let ledge = make_body(
        1,
        Vec3::new(-1.0, -0.5, 0.0),
        ColliderShape3D::Box {
            half_extents: [1.0, 0.5, 2.0],
        },
        false,
    );
    let mut box_b = make_body(
        2,
        Vec3::new(0.45, 1.2, 0.0),
        ColliderShape3D::Box {
            half_extents: [0.5, 0.5, 0.5],
        },
        true,
    );
    box_b.collider.friction = 0.6;
    let mut bodies = vec![ledge, box_b];
    let mut scratch = Physics3DSolverScratch::default();
    let (mut cols, mut trigs) = (Vec::new(), Vec::new());

    let mut max_ang_vel = 0.0_f32;
    let mut max_tilt = 0.0_f32;
    for _ in 0..90 {
        step_physics_3d_with_scratch(
            &mut bodies,
            &[],
            Vec3::new(0.0, -9.81, 0.0),
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
        max_ang_vel = max_ang_vel.max(bodies[1].ang_vel.length());
        let up = bodies[1].rot * Vec3::Y;
        max_tilt = max_tilt.max(1.0 - up.y.clamp(-1.0, 1.0));
    }
    assert!(max_ang_vel > 0.5, "expected real spin, got max_ang_vel={max_ang_vel}");
    assert!(max_tilt > 0.15, "expected tumbling tilt, got max_tilt={max_tilt}");
}

#[test]
fn five_box_stack_rests_sleeps_and_wakes_on_ball_impact() {
    let mut bodies = vec![make_body(
        1,
        Vec3::new(0.0, -0.5, 0.0),
        ColliderShape3D::Box {
            half_extents: [12.0, 0.5, 12.0],
        },
        false,
    )];
    for i in 0..5 {
        let mut b = make_body(
            10 + i as u64,
            Vec3::new(0.0, 0.5 + i as f32 * 1.0, 0.0),
            ColliderShape3D::Box {
                half_extents: [0.5, 0.5, 0.5],
            },
            true,
        );
        b.collider.friction = 0.7;
        b.damping = 0.2;
        b.angular_damping = 0.4;
        bodies.push(b);
    }

    let mut scratch = Physics3DSolverScratch::default();
    let (mut cols, mut trigs) = (Vec::new(), Vec::new());
    let gravity = Vec3::new(0.0, -9.81, 0.0);

    for _ in 0..300 {
        step_physics_3d_with_scratch(
            &mut bodies,
            &[],
            gravity,
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
    }

    for i in 0..5 {
        let b = &bodies[1 + i];
        let expected_y = 0.5 + i as f32;
        assert!(
            (b.pos.y - expected_y).abs() < 0.12,
            "box {i} drifted: y={} expected={expected_y}",
            b.pos.y
        );
        assert!(b.is_sleeping, "box {i} failed to sleep: vel={:?} ang={:?} t={}", b.vel, b.ang_vel, b.sleep_timer);
    }

    let mut ball = make_body(99, Vec3::new(-3.0, 0.7, 0.0), ColliderShape3D::Sphere { radius: 0.4 }, true);
    ball.vel = Vec3::new(14.0, 0.0, 0.0);
    ball.inv_mass = 0.5;
    ball.refresh_inertia();
    bodies.push(ball);

    for _ in 0..30 {
        step_physics_3d_with_scratch(
            &mut bodies,
            &[],
            gravity,
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
    }
    assert!(
        bodies[1..6].iter().any(|b| !b.is_sleeping),
        "stack remained asleep after fast ball impact"
    );
}

#[test]
fn hinge_joint_swings_and_clamps_within_limits() {
    let post = make_body(
        1,
        Vec3::ZERO,
        ColliderShape3D::Box {
            half_extents: [0.1, 1.0, 0.1],
        },
        false,
    );
    let mut door = make_body(
        2,
        Vec3::new(0.6, 0.0, 0.0),
        ColliderShape3D::Box {
            half_extents: [0.5, 0.9, 0.05],
        },
        true,
    );
    door.gravity_scale = 0.0;
    door.damping = 0.1;
    door.angular_damping = 0.1;
    let mut bodies = vec![post, door];

    let hinge = JointConstraint3D::new(
        0,
        1,
        Vec3::new(0.1, 0.0, 0.0),
        Vec3::new(-0.5, 0.0, 0.0),
        JointKind3D::Hinge {
            axis: Vec3::Y,
            min_deg: -10.0,
            max_deg: 60.0,
            motor_vel: 5.0,
            max_torque: 12.0,
        },
        false,
        &bodies,
    );

    let mut scratch = Physics3DSolverScratch::default();
    let (mut cols, mut trigs) = (Vec::new(), Vec::new());
    for _ in 0..120 {
        step_physics_3d_with_joints(
            &mut bodies,
            &[],
            &[hinge],
            Vec3::ZERO,
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
    }

    let q_rel = (bodies[0].rot.conjugate() * bodies[1].rot).normalize();
    let angle_deg = (2.0 * q_rel.y.atan2(q_rel.w)).to_degrees();
    assert!(angle_deg > 40.0, "door barely swung: angle_deg={angle_deg}");
    assert!(angle_deg <= 68.0, "door violated max limit: angle_deg={angle_deg}");
    let anchor_a = bodies[0].pos + bodies[0].rot * hinge.anchor_a;
    let anchor_b = bodies[1].pos + bodies[1].rot * hinge.anchor_b;
    assert!((anchor_a - anchor_b).length() < 0.06, "hinge anchor separated");
}

#[test]
fn fixed_and_spring_distance_joints_converge() {
    let anchor = make_body(1, Vec3::ZERO, ColliderShape3D::Sphere { radius: 0.2 }, false);
    let mut attached = make_body(2, Vec3::new(1.0, 0.2, 0.0), ColliderShape3D::Box { half_extents: [0.3; 3] }, true);
    let mut bodies_fixed = vec![anchor.clone(), attached.clone()];
    let fixed_j = JointConstraint3D::new(
        0,
        1,
        Vec3::new(0.5, 0.0, 0.0),
        Vec3::new(-0.5, 0.0, 0.0),
        JointKind3D::Fixed,
        false,
        &bodies_fixed,
    );
    let mut scratch = Physics3DSolverScratch::default();
    let (mut cols, mut trigs) = (Vec::new(), Vec::new());
    for _ in 0..90 {
        step_physics_3d_with_joints(
            &mut bodies_fixed,
            &[],
            &[fixed_j],
            Vec3::new(0.0, -9.81, 0.0),
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
    }
    let pa = bodies_fixed[0].pos + bodies_fixed[0].rot * fixed_j.anchor_a;
    let pb = bodies_fixed[1].pos + bodies_fixed[1].rot * fixed_j.anchor_b;
    assert!((pa - pb).length() < 0.08, "fixed joint drifted: {}", (pa - pb).length());
    assert!(bodies_fixed[1].rot.angle_between(Quat::IDENTITY).to_degrees() < 8.0);

    attached.pos = Vec3::new(0.0, -3.5, 0.0);
    attached.gravity_scale = 0.0;
    let mut bodies_spring = vec![anchor, attached];
    let spring_j = JointConstraint3D::new(
        0,
        1,
        Vec3::ZERO,
        Vec3::ZERO,
        JointKind3D::SpringDistance {
            rest_len: 1.5,
            stiffness: 60.0,
            damping: 10.0,
        },
        false,
        &bodies_spring,
    );
    scratch.reset_cache();
    for _ in 0..180 {
        step_physics_3d_with_joints(
            &mut bodies_spring,
            &[],
            &[spring_j],
            Vec3::ZERO,
            1.0 / 60.0,
            &mut scratch,
            &mut cols,
            &mut trigs,
        );
    }
    let dist = (bodies_spring[1].pos - bodies_spring[0].pos).length();
    assert!((dist - 1.5).abs() < 0.15, "spring did not converge to rest_len 1.5: dist={dist}");
}

#[test]
fn convex_hull_and_compound_l_shape_collide_accurately() {
    let noisy_cube_pts = vec![
        Vec3::new(-0.5, -0.5, -0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(0.5, 0.5, -0.5),
        Vec3::new(-0.5, 0.5, -0.5),
        Vec3::new(-0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(-0.5, 0.5, 0.5),
        Vec3::new(0.05, 0.1, -0.02),
    ];
    let hull_data = build_convex_hull(&noisy_cube_pts);
    assert_eq!(hull_data.vertices.len(), 8);

    let floor = make_body(
        1,
        Vec3::new(0.0, -0.5, 0.0),
        ColliderShape3D::Box {
            half_extents: [10.0, 0.5, 10.0],
        },
        false,
    );
    let hull_body = make_body(
        2,
        Vec3::new(0.0, 2.0, 0.0),
        ColliderShape3D::ConvexHull(hull_data.vertices.clone()),
        true,
    );
    let mut bodies = vec![floor, hull_body];
    for _ in 0..90 {
        step_physics_3d(&mut bodies, &[], Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
    }
    assert!(bodies[1].pos.y >= 0.4 && bodies[1].pos.y < 0.75, "hull y={}", bodies[1].pos.y);

    let l_shape = ColliderShape3D::Compound(vec![
        SubCollider3D {
            local_pos: Vec3::new(0.0, 0.0, 0.0),
            local_rot: Quat::IDENTITY,
            shape: ColliderShape3D::Box {
                half_extents: [1.0, 0.25, 0.25],
            },
        },
        SubCollider3D {
            local_pos: Vec3::new(0.75, 0.75, 0.0),
            local_rot: Quat::IDENTITY,
            shape: ColliderShape3D::Box {
                half_extents: [0.25, 0.5, 0.25],
            },
        },
    ]);
    let l_body = make_body(10, Vec3::ZERO, l_shape, false);
    // Inside empty upper-left quadrant of the L-shape AABB -> must NOT overlap.
    assert!(overlap_sphere_3d(&[l_body.clone()], Vec3::new(-0.6, 0.9, 0.0), 0.2, u32::MAX, false).is_empty());
    // Touching vertical arm -> MUST overlap.
    assert_eq!(overlap_sphere_3d(&[l_body], Vec3::new(0.75, 0.9, 0.0), 0.2, u32::MAX, false), [10]);
}

#[test]
fn ray_cylinder_exact_caps_and_overlap_sphere_rejects_aabb_corners() {
    let cyl = make_body(
        5,
        Vec3::ZERO,
        ColliderShape3D::Cylinder {
            radius: 0.5,
            half_height: 1.0,
        },
        false,
    );
    let cap = make_body(
        6,
        Vec3::ZERO,
        ColliderShape3D::Capsule {
            radius: 0.5,
            half_height: 1.0,
        },
        false,
    );

    // Hit flat top cap edge of cylinder.
    let top_hit = raycast_3d(
        std::slice::from_ref(&cyl),
        &[],
        Vec3::new(0.45, 3.0, 0.0),
        Vec3::NEG_Y,
        10.0,
        u32::MAX,
        None,
        false,
    )
    .expect("expected cylinder top cap hit");
    assert!((top_hit.distance - 2.0).abs() < 1e-3);
    assert!(top_hit.normal[1] > 0.99);

    // Horizontal ray at y = 1.25 misses cylinder (ends flat at 1.0) but hits capsule hemisphere.
    assert!(raycast_3d(
        std::slice::from_ref(&cyl),
        &[],
        Vec3::new(-2.0, 1.25, 0.0),
        Vec3::X,
        5.0,
        u32::MAX,
        None,
        false,
    )
    .is_none());
    assert!(raycast_3d(
        std::slice::from_ref(&cap),
        &[],
        Vec3::new(-2.0, 1.25, 0.0),
        Vec3::X,
        5.0,
        u32::MAX,
        None,
        false,
    )
    .is_some());

    // Sphere tucked inside corner of cylinder/capsule AABB outside true radial surface must be rejected.
    let corner = Vec3::new(0.48, 0.0, 0.48); // radial dist ~0.679 > 0.5 + 0.1
    assert!(overlap_sphere_3d(std::slice::from_ref(&cyl), corner, 0.1, u32::MAX, false).is_empty());
    assert!(overlap_sphere_3d(std::slice::from_ref(&cap), corner, 0.1, u32::MAX, false).is_empty());
    assert_eq!(overlap_sphere_3d(&[cyl], Vec3::new(0.55, 0.0, 0.0), 0.1, u32::MAX, false), [5]);
}

#[test]
fn raycast_all_and_swept_casts_work_accurately() {
    let b1 = make_body(1, Vec3::new(0.0, 0.0, 2.0), ColliderShape3D::Sphere { radius: 0.5 }, false);
    let b2 = make_body(2, Vec3::new(0.0, 0.0, 5.0), ColliderShape3D::Box { half_extents: [0.5; 3] }, false);
    let bodies = vec![b2, b1];

    let all = raycast_all_3d(&bodies, &[], Vec3::ZERO, Vec3::Z, 10.0, u32::MAX, None, false);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].entity_id, 1);
    assert_eq!(all[1].entity_id, 2);

    let sh = sphere_cast_3d(&bodies, &[], Vec3::new(0.0, 0.65, 0.0), Vec3::Z, 0.25, 10.0, u32::MAX, None)
        .expect("sphere cast should graze top of sphere 1");
    assert_eq!(sh.entity_id, 1);
    assert!(sh.distance < 2.1);

    let ch = capsule_cast_3d(&bodies, &[], Vec3::new(0.0, 0.7, 0.0), Quat::IDENTITY, 0.2, 0.3, Vec3::Z, 10.0, u32::MAX, None)
        .expect("capsule cast should hit sphere 1");
    assert_eq!(ch.entity_id, 1);

    let bh = box_cast_3d(&bodies, &[], Vec3::new(0.0, 0.6, 0.0), Quat::IDENTITY, Vec3::splat(0.25), Vec3::Z, 10.0, u32::MAX, None)
        .expect("box cast should hit sphere 1");
    assert_eq!(bh.entity_id, 1);
}

#[test]
fn character_controller_rides_kinematic_platform_and_pushes_crate() {
    let mut platform = make_body(
        1,
        Vec3::new(0.0, -0.5, 0.0),
        ColliderShape3D::Box {
            half_extents: [4.0, 0.5, 4.0],
        },
        false,
    );
    platform.is_kinematic = true;
    platform.vel = Vec3::new(2.0, 0.0, 0.0);

    let crate_b = make_body(
        2,
        Vec3::new(1.0, 0.5, 0.0),
        ColliderShape3D::Box {
            half_extents: [0.4, 0.5, 0.4],
        },
        true,
    );
    let bodies = vec![platform, crate_b];

    let mut ctrl = CharacterController3D {
        radius: 0.3,
        half_height: 0.5,
        push_force: 6.0,
        is_grounded: true,
        ground_entity_id: Some(1),
        ..Default::default()
    };

    let mut pushes = Vec::new();
    let (ride_pos, _) = move_and_slide_3d_with_pushes(
        Vec3::new(0.0, 0.85, 0.0),
        Vec3::new(0.0, -0.5, 0.0),
        &mut ctrl,
        99,
        1,
        u32::MAX,
        &bodies,
        &[],
        0.1,
        &mut pushes,
    );
    assert!(
        (ride_pos.x - 0.2).abs() < 0.02,
        "expected platform carry displacement ~0.2, got x={}",
        ride_pos.x
    );
    assert!((ctrl.platform_velocity[0] - 2.0).abs() < 1e-4);

    let (_, _) = move_and_slide_3d_with_pushes(
        ride_pos,
        Vec3::new(3.0, -0.5, 0.0),
        &mut ctrl,
        99,
        1,
        u32::MAX,
        &bodies,
        &[],
        0.1,
        &mut pushes,
    );
    assert!(
        pushes.iter().any(|p| p.entity_id == 2 && p.impulse.x > 0.0),
        "expected push impulse on dynamic crate, got {pushes:?}"
    );
}
