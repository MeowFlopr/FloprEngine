use glam::{Mat4, Vec3, Vec4};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Frustum3D {
    pub planes: [Vec4; 6],
}

impl Frustum3D {
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);

        let raw = [
            r3 + r0,
            r3 - r0,
            r3 + r1,
            r3 - r1,
            r2,
            r3 - r2,
        ];
        let planes = raw.map(|p| {
            let n = p.truncate().length();
            if n > 1e-6 { p / n } else { p }
        });
        Self { planes }
    }

    pub fn intersects_aabb(&self, model: Mat4, local_min: [f32; 3], local_max: [f32; 3]) -> bool {
        let min_v = Vec3::from_array(local_min);
        let max_v = Vec3::from_array(local_max);
        let center = (min_v + max_v) * 0.5;
        let half = (max_v - min_v) * 0.5;

        let world_center = model.transform_point3(center);
        let abs_x = model.x_axis.truncate().abs();
        let abs_y = model.y_axis.truncate().abs();
        let abs_z = model.z_axis.truncate().abs();
        let world_half = abs_x * half.x + abs_y * half.y + abs_z * half.z;

        for p in &self.planes {
            let n = p.truncate();
            let dist = n.dot(world_center) + p.w;
            let radius = n.x.abs() * world_half.x + n.y.abs() * world_half.y + n.z.abs() * world_half.z;
            if dist + radius < 0.0 {
                return false;
            }
        }
        true
    }

    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        let r = radius.max(0.0);
        for p in &self.planes {
            let n = p.truncate();
            let dist = n.dot(center) + p.w;
            if dist + r < 0.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Frustum3D;
    use glam::{
        Vec3,
        camera::rh::{proj::directx::perspective, view::look_at_mat4},
    };

    #[test]
    fn frustum_intersects_sphere_culls_behind_and_far() {
        let view = look_at_mat4(Vec3::new(0.0, 2.0, 5.0), Vec3::ZERO, Vec3::Y);
        let proj = perspective(60.0_f32.to_radians(), 1.33, 0.1, 30.0);
        let f = Frustum3D::from_view_proj(proj * view);
        assert!(f.intersects_sphere(Vec3::ZERO, 0.5));
        assert!(!f.intersects_sphere(Vec3::new(0.0, 2.0, 15.0), 1.0));
        assert!(!f.intersects_sphere(Vec3::new(50.0, 0.0, 0.0), 2.0));
    }
}
