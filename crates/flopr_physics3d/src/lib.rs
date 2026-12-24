//! Pure-Rust + `glam` 3D rigidbody, character controller, BVH, and GJK/EPA physics engine.
//!
//! Implements OBB/Sphere/Capsule/Cylinder/TriMesh collisions, PGS/XPBD contact solving, CCD substeps, and spatial queries.

pub mod broadphase;
pub mod bvh;
pub mod character;
pub mod convex_hull;
pub mod gjk_epa;
pub mod joints;
pub mod narrowphase;
pub mod queries;
pub mod shapes;
pub mod solver;

pub use broadphase::{BroadphaseScratch, broadphase_pairs, broadphase_pairs_for_dynamic, broadphase_pairs_with_scratch};
pub use bvh::TriMeshBvh;
pub use character::{move_and_slide_3d, move_and_slide_3d_with_pushes};
pub use convex_hull::{ConvexHullData, build_convex_hull, compute_local_inv_inertia, world_inv_inertia_tensor};
pub use joints::{Joint3D, JointConstraint3D, JointKind3D};
pub use queries::{
    box_cast_3d, capsule_cast_3d, overlap_sphere_3d, overlap_sphere_with_meshes_3d, raycast_3d,
    raycast_all_3d, sphere_cast_3d,
};
pub use shapes::{
    Aabb3D, BodyState3D, BodyType3D, CharacterController3D, CharacterPush3D, Collider3D,
    ColliderShape3D, CollisionEvent3D, Contact3D, MAX_COMPOUND_DEPTH, RaycastHit3D, RigidBody3D,
    SubCollider3D, TriggerEvent3D,
};
pub use solver::{
    ContactManifold, ManifoldPoint, Physics3DSolverScratch, StepResult3D, step_physics_3d,
    step_physics_3d_with_joints, step_physics_3d_with_scratch,
};

#[cfg(test)]
mod tests_phase4b;

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec3};
    use std::sync::Arc;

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
            inv_inertia_world: glam::Mat3::ZERO,
            gravity_scale: 1.0,
            damping: 0.0,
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
    fn sphere_inside_a_room_only_hits_its_mesh_near_the_walls() {
        let mesh = Arc::new(TriMeshBvh::build(vec![
            [Vec3::new(-1.0, -1.0, -1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::new(-1.0, 0.0, 1.0)],
            [Vec3::new(1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, -1.0), Vec3::new(1.0, 0.0, 1.0)],
        ]));
        let mut room = make_body(7, Vec3::new(5.0, 1.0, 1.0), ColliderShape3D::TriMesh, false);
        room.rot = Quat::from_rotation_y(0.7);
        room.scale = Vec3::new(4.0, 2.5, 3.0);
        room.trimesh_idx = Some(0);
        room.recompute_aabb(Some(mesh.bounds));
        let probe = |x| {
            overlap_sphere_with_meshes_3d(
                std::slice::from_ref(&room),
                std::slice::from_ref(&mesh),
                room.pos + room.rot * Vec3::new(x, 0.0, 0.0),
                0.2,
                u32::MAX,
                false,
            )
        };
        assert!(probe(0.0).is_empty());
        assert!(probe(3.5).is_empty());
        assert_eq!(probe(3.9), [7]);
        assert_eq!(probe(-3.9), [7]);
    }

    #[test]
    fn gravity_floor_landing_and_stacking() {
        let mut bodies = vec![
            make_body(
                1,
                Vec3::new(0.0, -0.5, 0.0),
                ColliderShape3D::Box {
                    half_extents: [10.0, 0.5, 10.0],
                },
                false,
            ),
            make_body(2, Vec3::new(0.0, 2.0, 0.0), ColliderShape3D::Sphere { radius: 0.5 }, true),
            make_body(
                3,
                Vec3::new(0.0, 4.0, 0.0),
                ColliderShape3D::Box {
                    half_extents: [0.5, 0.5, 0.5],
                },
                true,
            ),
        ];

        let gravity = Vec3::new(0.0, -9.81, 0.0);
        for _ in 0..120 {
            step_physics_3d(&mut bodies, &[], gravity, 1.0 / 60.0);
        }
        assert!(bodies[1].pos.y >= 0.48 && bodies[1].pos.y < 0.65);
        assert!(bodies[1].is_grounded);
        assert!(bodies[2].pos.y >= 1.40);
    }

    #[test]
    fn rotated_obb_trimesh_and_ccd_work() {
        let floor_mesh = Arc::new(TriMeshBvh::build(vec![
            [
                Vec3::new(-5.0, 0.0, 5.0),
                Vec3::new(5.0, 0.0, 5.0),
                Vec3::new(5.0, 0.0, -5.0),
            ],
            [
                Vec3::new(-5.0, 0.0, 5.0),
                Vec3::new(5.0, 0.0, -5.0),
                Vec3::new(-5.0, 0.0, -5.0),
            ],
        ]));
        let mut floor_body = make_body(1, Vec3::ZERO, ColliderShape3D::TriMesh, false);
        floor_body.trimesh_idx = Some(0);
        floor_body.recompute_aabb(Some(floor_mesh.bounds));

        let mut obb = make_body(
            2,
            Vec3::new(0.0, 1.2, 0.0),
            ColliderShape3D::Box {
                half_extents: [0.5, 0.5, 0.5],
            },
            true,
        );
        obb.rot = Quat::from_rotation_z(0.4);
        obb.recompute_aabb(None);

        let mut bodies = vec![floor_body, obb];
        for _ in 0..60 {
            step_physics_3d(&mut bodies, &[Arc::clone(&floor_mesh)], Vec3::new(0.0, -9.81, 0.0), 1.0 / 60.0);
        }
        assert!(bodies[1].pos.y > 0.35 && bodies[1].pos.y < 1.0);
        assert!(bodies[1].is_grounded);

        let wall = make_body(
            10,
            Vec3::new(2.0, 0.0, 0.0),
            ColliderShape3D::Box {
                half_extents: [0.1, 2.0, 2.0],
            },
            false,
        );
        let mut bullet = make_body(11, Vec3::ZERO, ColliderShape3D::Sphere { radius: 0.15 }, true);
        bullet.collider.ccd = true;
        bullet.vel = Vec3::new(180.0, 0.0, 0.0);
        let mut ccd_bodies = vec![wall, bullet];
        let res = step_physics_3d(&mut ccd_bodies, &[], Vec3::ZERO, 1.0 / 30.0);
        assert!(!res.collisions.is_empty());
        assert!(ccd_bodies[1].pos.x <= 1.95);
    }

    #[test]
    fn character_controller_move_step_up_and_raycast() {
        let floor = make_body(
            1,
            Vec3::new(0.0, -0.5, 0.0),
            ColliderShape3D::Box {
                half_extents: [10.0, 0.5, 10.0],
            },
            false,
        );
        let step_block = make_body(
            2,
            Vec3::new(2.0, 0.125, 0.0),
            ColliderShape3D::Box {
                half_extents: [0.8, 0.125, 1.0],
            },
            false,
        );
        let bodies = vec![floor, step_block];

        let mut ctrl = CharacterController3D::default();
        let mut pos = Vec3::new(0.0, 0.93, 0.0);
        let mut vel = Vec3::new(4.0, -1.0, 0.0);
        for _ in 0..45 {
            (pos, vel) = move_and_slide_3d(pos, vel, &mut ctrl, 99, 1, u32::MAX, &bodies, &[], 1.0 / 60.0);
            vel.x = 4.0;
            vel.y = -2.0;
        }
        assert!(ctrl.is_grounded);
        assert!(pos.x > 1.3, "pos={pos:?}");
        assert!(pos.y > 1.05, "step up failed pos={pos:?}");

        let hit = raycast_3d(
            &bodies,
            &[],
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::NEG_Y,
            10.0,
            u32::MAX,
            None,
            false,
        )
        .unwrap();
        assert_eq!(hit.entity_id, 1);
        assert!((hit.distance - 2.0).abs() < 0.05);
        assert!(!overlap_sphere_3d(&bodies, Vec3::ZERO, 1.0, u32::MAX, false).is_empty());
    }

    #[test]
    fn character_does_not_tunnel_through_zero_thickness_trimesh_plane() {
        let plane_mesh = Arc::new(TriMeshBvh::build(vec![
            [
                Vec3::new(-0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, -0.5),
            ],
            [
                Vec3::new(-0.5, 0.0, 0.5),
                Vec3::new(0.5, 0.0, -0.5),
                Vec3::new(-0.5, 0.0, -0.5),
            ],
        ]));
        let mut floor = make_body(1, Vec3::ZERO, ColliderShape3D::TriMesh, false);
        floor.scale = Vec3::new(44.0, 1.0, 44.0);
        floor.trimesh_idx = Some(0);
        floor.recompute_aabb(Some(plane_mesh.bounds));
        let bodies = vec![floor];
        let trimeshes = vec![plane_mesh];

        let mut ctrl = CharacterController3D {
            radius: 0.34,
            half_height: 0.26,
            skin_width: 0.03,
            ..Default::default()
        };
        let mut pos = Vec3::new(0.0, 0.9, 0.0);
        let mut vel = Vec3::new(0.0, -25.0, 0.0);
        for _ in 0..10 {
            (pos, vel) = move_and_slide_3d(
                pos,
                vel,
                &mut ctrl,
                99,
                1,
                u32::MAX,
                &bodies,
                &trimeshes,
                1.0 / 30.0,
            );
            vel.y = -2.0;
        }
        assert!(pos.y >= 0.58, "tunneled below floor: pos={pos:?}");
        assert!(ctrl.is_grounded);
    }

    #[test]
    fn embedded_capsule_on_plane_pushes_upward() {
        let plane_mesh = Arc::new(TriMeshBvh::build(vec![
            [
                Vec3::new(-10.0, 0.0, 10.0),
                Vec3::new(10.0, 0.0, 10.0),
                Vec3::new(10.0, 0.0, -10.0),
            ],
            [
                Vec3::new(-10.0, 0.0, 10.0),
                Vec3::new(10.0, 0.0, -10.0),
                Vec3::new(-10.0, 0.0, -10.0),
            ],
        ]));
        let mut floor = make_body(1, Vec3::ZERO, ColliderShape3D::TriMesh, false);
        floor.trimesh_idx = Some(0);
        floor.recompute_aabb(Some(plane_mesh.bounds));
        let bodies = vec![floor];
        let trimeshes = vec![plane_mesh];

        let mut ctrl = CharacterController3D {
            radius: 0.34,
            half_height: 0.26,
            skin_width: 0.03,
            ..Default::default()
        };
        let (pos, vel) = move_and_slide_3d(
            Vec3::new(0.0, 0.22, 0.0),
            Vec3::new(0.0, -2.0, 0.0),
            &mut ctrl,
            99,
            1,
            u32::MAX,
            &bodies,
            &trimeshes,
            1.0 / 60.0,
        );
        assert!(pos.y >= 0.58, "pushed downward instead of up: pos={pos:?}");
        assert!(vel.y >= -1e-3);
        assert!(ctrl.is_grounded);
    }

    #[test]
    fn jump_from_ground_clears_grounded_on_takeoff() {
        let mut floor = make_body(1, Vec3::new(0.0, -0.5, 0.0), ColliderShape3D::Box {
            half_extents: [10.0, 0.5, 10.0],
        }, false);
        floor.recompute_aabb(None);
        let bodies = vec![floor];

        let mut ctrl = CharacterController3D {
            radius: 0.34,
            half_height: 0.26,
            skin_width: 0.03,
            ground_snap: 0.15,
            is_grounded: true,
            ..Default::default()
        };
        let (pos, _) = move_and_slide_3d(
            Vec3::new(0.0, 0.63, 0.0),
            Vec3::new(0.0, 9.2, 0.0),
            &mut ctrl,
            99,
            1,
            u32::MAX,
            &bodies,
            &[],
            1.0 / 60.0,
        );
        assert!(pos.y > 0.75, "expected takeoff upward, got pos={pos:?}");
        assert!(!ctrl.is_grounded, "is_grounded stayed true on jump takeoff");
    }

    #[test]
    fn capsule_vs_upright_cylinder_side_hit_has_horizontal_normal() {
        for cyl_hh in [1.5_f32, 0.35_f32] {
            let contact = narrowphase::collide_convex_pair(
                &ColliderShape3D::Capsule {
                    radius: 0.34,
                    half_height: 0.58,
                },
                Vec3::new(0.55, 0.92, 0.0),
                Quat::IDENTITY,
                &ColliderShape3D::Cylinder {
                    radius: 0.30,
                    half_height: cyl_hh,
                },
                Vec3::new(0.0, cyl_hh, 0.0),
                Quat::IDENTITY,
            )
            .expect("expected capsule-cylinder contact");
            assert!(
                contact.normal.y.abs() < 1e-4,
                "expected horizontal normal for cyl_hh={cyl_hh}, got {:?}",
                contact.normal
            );
            assert!(
                contact.normal.x < -0.99,
                "expected normal pointing toward cylinder (-X), got {:?}",
                contact.normal
            );
        }
    }

    #[test]
    fn capsule_standing_on_cylinder_top_is_grounded() {
        let contact = narrowphase::collide_convex_pair(
            &ColliderShape3D::Capsule {
                radius: 0.34,
                half_height: 0.58,
            },
            Vec3::new(0.0, 1.90, 0.0),
            Quat::IDENTITY,
            &ColliderShape3D::Cylinder {
                radius: 0.6,
                half_height: 0.5,
            },
            Vec3::new(0.0, 0.5, 0.0),
            Quat::IDENTITY,
        )
        .expect("expected top-cap contact");
        assert!(
            contact.normal.y < -0.99,
            "expected downward contact normal (-Y), got {:?}",
            contact.normal
        );
    }

    #[test]
    fn move_and_slide_against_static_cylinder_does_not_launch_upward() {
        let mut floor = make_body(
            1,
            Vec3::new(0.0, -0.5, 0.0),
            ColliderShape3D::Box {
                half_extents: [15.0, 0.5, 15.0],
            },
            false,
        );
        floor.recompute_aabb(None);
        let mut trunk = make_body(
            2,
            Vec3::new(0.0, 1.5, -1.6),
            ColliderShape3D::Cylinder {
                radius: 0.35,
                half_height: 1.5,
            },
            false,
        );
        trunk.recompute_aabb(None);
        let bodies = vec![floor, trunk];

        let mut ctrl = CharacterController3D {
            radius: 0.31,
            half_height: 0.58,
            skin_width: 0.03,
            step_height: 0.24,
            is_grounded: true,
            ..Default::default()
        };
        let start_y = 0.92;
        let mut pos = Vec3::new(0.0, start_y, 0.0);
        for _ in 0..40 {
            let vel;
            (pos, vel) = move_and_slide_3d(
                pos,
                Vec3::new(0.0, -0.65, -4.5),
                &mut ctrl,
                99,
                1,
                u32::MAX,
                &bodies,
                &[],
                1.0 / 60.0,
            );
            assert!(
                (pos.y - start_y).abs() <= 0.02,
                "character launched vertically against cylinder: pos={pos:?}, vel={vel:?}"
            );
        }
        let min_sep = 0.35 + 0.31;
        let dist_xz = Vec3::new(pos.x, 0.0, pos.z + 1.6).length();
        assert!(
            dist_xz >= min_sep - 0.01,
            "character penetrated cylinder trunk: dist_xz={dist_xz}, min_sep={min_sep}"
        );
    }
}
