pub(crate) mod gizmo3d;
pub(crate) mod inspector3d;
pub(crate) mod picking3d;
pub(crate) mod templates3d;
pub(crate) mod viewport3d;

use flopr_core::{Ray3D, screen_to_ray_3d};
use flopr_render::EditorCameraOverride;
use glam::{
    Mat4, Vec3, Vec4,
    camera::rh::{proj::directx::perspective, view::look_at_mat4},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gizmo3DAxis {
    X,
    Y,
    Z,
    PlaneXY,
    PlaneXZ,
    PlaneYZ,
    Uniform,
}

pub(crate) enum Gizmo3DDrag {
    MoveAxis {
        axis: Gizmo3DAxis,
        origin_world: Vec3,
        dir_world: Vec3,
        plane_normal: Vec3,
        start_hit: Vec3,
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
    RotateAxis {
        axis: Gizmo3DAxis,
        axis_world: Vec3,
        center: Vec3,
        start_vec: Vec3,
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
    ScaleAxis {
        axis: Gizmo3DAxis,
        origin_world: Vec3,
        dir_world: Vec3,
        start_t: f32,
        start_screen_x: f32,
        entries: Vec<(u64, [f32; 3])>,
        pushed_undo: bool,
    },
}

pub(crate) struct Editor3DState {
    pub fly_mode: bool,
    pub fly_pos: [f32; 3],
    pub fly_speed: f32,
    pub local_space: bool,
    pub snap_enabled: bool,
    pub snap_move: f32,
    pub snap_rotate_deg: f32,
    pub snap_scale: f32,
    pub gizmo_drag: Option<Gizmo3DDrag>,
}

impl Default for Editor3DState {
    fn default() -> Self {
        Self {
            fly_mode: false,
            fly_pos: [6.0, 5.0, 8.0],
            fly_speed: 8.0,
            local_space: false,
            snap_enabled: false,
            snap_move: 0.5,
            snap_rotate_deg: 15.0,
            snap_scale: 0.1,
            gizmo_drag: None,
        }
    }
}

impl Editor3DState {
    pub fn camera_override(
        &self,
        target: [f32; 3],
        yaw: f32,
        pitch: f32,
        distance: f32,
    ) -> EditorCameraOverride {
        if self.fly_mode {
            EditorCameraOverride::Fly3D {
                position: self.fly_pos,
                yaw,
                pitch,
            }
        } else {
            EditorCameraOverride::Orbit3D {
                target,
                yaw,
                pitch,
                distance,
            }
        }
    }

    pub fn eye_and_basis(
        &self,
        target: [f32; 3],
        yaw: f32,
        pitch: f32,
        distance: f32,
    ) -> (Vec3, Vec3, Vec3, Vec3) {
        if self.fly_mode {
            let eye = Vec3::from_array(self.fly_pos);
            let fwd = Vec3::new(
                -pitch.cos() * yaw.sin(),
                -pitch.sin(),
                -pitch.cos() * yaw.cos(),
            )
            .normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let up = right.cross(fwd).normalize_or_zero();
            (eye, fwd, right, up)
        } else {
            let tgt = Vec3::from_array(target);
            let d = distance.max(0.5);
            let eye = tgt
                + Vec3::new(
                    d * pitch.cos() * yaw.sin(),
                    d * pitch.sin(),
                    d * pitch.cos() * yaw.cos(),
                );
            let fwd = (tgt - eye).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let up = right.cross(fwd).normalize_or_zero();
            (eye, fwd, right, up)
        }
    }

    pub fn view_proj(
        &self,
        aspect: f32,
        target: [f32; 3],
        yaw: f32,
        pitch: f32,
        distance: f32,
    ) -> Mat4 {
        let (eye, fwd, _, _) = self.eye_and_basis(target, yaw, pitch, distance);
        let fov = if self.fly_mode { 60.0 } else { 55.0_f32 }.to_radians();
        let view = look_at_mat4(eye, eye + fwd, Vec3::Y);
        let proj = perspective(fov, aspect.max(0.01), 0.1, 500.0);
        proj * view
    }
}

pub(crate) fn screen_pos_to_ray_3d(
    rect: egui::Rect,
    pos: egui::Pos2,
    viewport_size: [u32; 2],
    inv_view_proj: Mat4,
) -> Ray3D {
    let local = pos - rect.min;
    let px = [
        local.x * viewport_size[0] as f32 / rect.width().max(1.0),
        local.y * viewport_size[1] as f32 / rect.height().max(1.0),
    ];
    screen_to_ray_3d(px, viewport_size, inv_view_proj)
}

pub(crate) fn world_to_screen_3d(
    rect: egui::Rect,
    world_pos: Vec3,
    view_proj: Mat4,
) -> Option<egui::Pos2> {
    let clip = view_proj * Vec4::new(world_pos.x, world_pos.y, world_pos.z, 1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < 0.0 || ndc.z > 1.2 {
        return None;
    }
    let sx = (ndc.x * 0.5 + 0.5) * rect.width();
    let sy = (0.5 - ndc.y * 0.5) * rect.height();
    Some(egui::pos2(rect.min.x + sx, rect.min.y + sy))
}
