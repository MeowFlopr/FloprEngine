use crate::components::{EntityMeta, Mesh3D, MeshKind};
use crate::scene3d::mesh_data::{MeshData3D, ray_aabb_intersect, ray_mesh_intersect};
use crate::scene3d::primitives3d::build_primitive;
use crate::world::EngineWorld;
use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray3D {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickHit3D {
    pub entity_id: u64,
    pub distance: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

/// Shared by rendering, projection and picking. A vertical view (e.g. a ceiling
/// camera) or a zero-length target must not collapse the camera basis.
pub fn camera_view_3d(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let forward = (target - eye).try_normalize().unwrap_or(Vec3::NEG_Z);
    let mut up = up.try_normalize().unwrap_or(Vec3::Y);
    if forward.cross(up).length_squared() < 1e-8 {
        up = if forward.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y };
    }
    let right = forward.cross(up).normalize();
    let up = right.cross(forward);
    Mat4::from_cols(
        Vec4::new(right.x, up.x, -forward.x, 0.0),
        Vec4::new(right.y, up.y, -forward.y, 0.0),
        Vec4::new(right.z, up.z, -forward.z, 0.0),
        Vec4::new(-right.dot(eye), -up.dot(eye), forward.dot(eye), 1.0),
    )
}

pub fn screen_to_ray_3d(pixel: [f32; 2], viewport_size: [u32; 2], inv_view_proj: Mat4) -> Ray3D {
    let w = viewport_size[0].max(1) as f32;
    let h = viewport_size[1].max(1) as f32;
    let ndc_x = (pixel[0] / w) * 2.0 - 1.0;
    let ndc_y = 1.0 - (pixel[1] / h) * 2.0;

    let near_clip = inv_view_proj * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far_clip = inv_view_proj * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    let near_world = if near_clip.w.abs() > 1e-6 {
        near_clip.truncate() / near_clip.w
    } else {
        near_clip.truncate()
    };
    let far_world = if far_clip.w.abs() > 1e-6 {
        far_clip.truncate() / far_clip.w
    } else {
        far_clip.truncate()
    };
    let dir = (far_world - near_world).normalize_or_zero();
    Ray3D {
        origin: near_world.to_array(),
        dir: dir.to_array(),
    }
}

pub fn pick_entity_3d_with<F>(
    world: &EngineWorld,
    ray: Ray3D,
    max_dist: f32,
    mut resolve_asset_mesh: F,
) -> Option<PickHit3D>
where
    F: FnMut(&str, u32) -> Option<MeshData3D>,
{
    let origin = Vec3::from_array(ray.origin);
    let dir = Vec3::from_array(ray.dir).normalize_or_zero();
    if dir.length_squared() < 1e-6 {
        return None;
    }

    let mut best: Option<PickHit3D> = None;
    let mut best_t = max_dist.max(0.01);

    for (meta, mesh) in world.ecs.query::<(&EntityMeta, &Mesh3D)>().iter() {
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let model = world.world_matrix(meta.id);
        let inv_model = model.inverse();
        let local_origin = inv_model.transform_point3(origin);
        let local_dir_raw = inv_model.transform_vector3(dir);
        let scale_len = local_dir_raw.length();
        if scale_len < 1e-7 {
            continue;
        }
        let local_dir = local_dir_raw / scale_len;
        let max_local_t = best_t * scale_len;

        let mesh_data = if mesh.kind == MeshKind::Asset {
            mesh.asset_path
                .as_deref()
                .and_then(|p| resolve_asset_mesh(p, mesh.submesh))
        } else {
            Some(build_primitive(mesh.kind))
        };

        if let Some(md) = mesh_data {
            if let Some((local_t, local_n)) = ray_mesh_intersect(local_origin, local_dir, &md, max_local_t) {
                let world_t = local_t / scale_len;
                if world_t < best_t {
                    best_t = world_t;
                    let hit_point = origin + dir * world_t;
                    let world_n = (inv_model.transpose().transform_vector3(Vec3::from_array(local_n)))
                        .normalize_or_zero()
                        .to_array();
                    best = Some(PickHit3D {
                        entity_id: meta.id,
                        distance: world_t,
                        point: hit_point.to_array(),
                        normal: world_n,
                    });
                }
            }
        } else if let Some(local_t) = ray_aabb_intersect(
            local_origin,
            local_dir,
            Vec3::splat(-0.5),
            Vec3::splat(0.5),
            max_local_t,
        ) {
            let world_t = local_t / scale_len;
            if world_t < best_t {
                best_t = world_t;
                best = Some(PickHit3D {
                    entity_id: meta.id,
                    distance: world_t,
                    point: (origin + dir * world_t).to_array(),
                    normal: [0.0, 1.0, 0.0],
                });
            }
        }
    }

    best
}

pub fn pick_entity_3d(world: &EngineWorld, ray: Ray3D, max_dist: f32) -> Option<PickHit3D> {
    pick_entity_3d_with(world, ray, max_dist, |path, submesh| {
        let bytes = world.read_project_bytes(path).ok()?;
        let asset = crate::scene3d::gltf_io::parse_gltf_bytes(&bytes, None).ok()?;
        let entry = asset.meshes.get(submesh as usize).or_else(|| asset.meshes.first())?;
        entry.primitives.first().map(|p| p.mesh.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_view_3d_handles_vertical_and_collapsed_targets_without_changing_normal_views() {
        let eye = Vec3::new(1.0, 4.0, 7.0);
        let conventional = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        assert!(camera_view_3d(eye, Vec3::ZERO, Vec3::Y).abs_diff_eq(conventional, 1e-5));
        for (target, dir) in [(eye - Vec3::Y, Vec3::NEG_Y), (eye + Vec3::Y, Vec3::Y), (eye, Vec3::NEG_Z)] {
            let view = camera_view_3d(eye, target, Vec3::Y);
            assert!(view.is_finite());
            assert!(view.transform_point3(eye).length() < 1e-5);
            assert!(view.transform_vector3(dir).abs_diff_eq(Vec3::NEG_Z, 1e-5));
            assert!((view.determinant() - 1.0).abs() < 1e-5);
        }
    }
}
